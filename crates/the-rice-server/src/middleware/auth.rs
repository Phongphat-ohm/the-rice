use std::collections::HashSet;

use axum::{
    extract::{FromRequestParts, Query},
    http::{header::AUTHORIZATION, request::Parts},
};
use serde::Deserialize;
use sqlx::{PgPool, Row};
use the_rice_core::auth::{
    all_permission_keys, default_operator_permissions, permission_label,
};
use uuid::Uuid;

use crate::error::{ServerError, ServerResult};
use crate::security::jwt::{decode_access_token, Claims};
use crate::state::AppState;

#[derive(Debug, Clone)]
pub struct AuthContext {
    pub user_id: Uuid,
    pub mill_id: Uuid,
    pub username: String,
    pub full_name: String,
    pub role: String,
    pub role_id: Option<Uuid>,
    pub role_code: String,
    pub role_name: String,
    pub is_super_admin: bool,
    pub must_change_password: bool,
    pub device_id: Option<String>,
    pub permissions: Vec<String>,
}

impl AuthContext {
    pub fn has_permission(&self, perm: &str) -> bool {
        if self.is_super_admin {
            return true;
        }
        self.permissions.iter().any(|p| p == perm)
    }

    pub fn has_any_permission(&self, perms: &[&str]) -> bool {
        if self.is_super_admin {
            return true;
        }
        perms
            .iter()
            .any(|p| self.permissions.iter().any(|ep| ep == p))
    }

    pub fn require_permission(&self, perm: &str) -> ServerResult<()> {
        if self.has_permission(perm) {
            Ok(())
        } else {
            Err(ServerError::Forbidden(format!(
                "ไม่มีสิทธิ์เข้าถึงฟังก์ชันนี้ ({})",
                permission_label(perm)
            )))
        }
    }

    pub fn ensure_web_write_allowed(&self, web_write_enabled: bool) -> ServerResult<()> {
        if !web_write_enabled && self.device_id.is_none() {
            return Err(ServerError::Forbidden(
                "ระบบ Web View อยู่ในโหมดดูอย่างเดียว (Read-Only Mode)".into(),
            ));
        }
        Ok(())
    }

    pub fn require_any_permission(&self, perms: &[&str]) -> ServerResult<()> {
        if self.has_any_permission(perms) {
            Ok(())
        } else {
            let labels: Vec<&str> = perms.iter().map(|p| permission_label(p)).collect();
            Err(ServerError::Forbidden(format!(
                "ไม่มีสิทธิ์เข้าถึงฟังก์ชันนี้ ({})",
                labels.join(" หรือ ")
            )))
        }
    }
}

/// Extractor that allows authenticated users even if `must_change_password = true`.
#[derive(Debug, Clone)]
pub struct AuthContextAllowPasswordChange(pub AuthContext);

/// Extractor for SSE endpoints: accepts `Authorization: Bearer` header or `?access_token=`.
#[derive(Debug, Clone)]
pub struct SseAuthContext(pub AuthContext);

#[derive(Deserialize)]
struct TokenQuery {
    access_token: Option<String>,
}

fn extract_bearer_header(parts: &Parts) -> Option<String> {
    let header = parts.headers.get(AUTHORIZATION)?.to_str().ok()?;
    let trimmed = header.trim();
    trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub async fn resolve_auth_from_claims(pool: &PgPool, claims: Claims) -> ServerResult<AuthContext> {
    let row = sqlx::query(
        "SELECT u.id, u.mill_id, u.username, u.full_name, u.role, u.role_id,
                u.is_active, u.must_change_password,
                COALESCE(r.code, CASE WHEN u.role = 'admin' THEN 'super_admin' ELSE 'operator' END) AS role_code,
                COALESCE(r.name, CASE WHEN u.role = 'admin' THEN 'ผู้ดูแลระบบสูงสุด' ELSE 'พนักงานชั่ง' END) AS role_name,
                CASE
                    WHEN u.role_id IS NULL THEN (u.role = 'admin')
                    ELSE COALESCE(r.is_super_admin, FALSE)
                END AS is_super_admin
         FROM users u
         LEFT JOIN roles r ON r.id = u.role_id AND r.deleted_at IS NULL
         WHERE u.id = $1 AND u.mill_id = $2 AND u.deleted_at IS NULL",
    )
    .bind(claims.sub)
    .bind(claims.mill_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| ServerError::Unauthorized("ไม่พบบัญชีผู้ใช้หรือบัญชีถูกลบแล้ว".into()))?;

    let is_active: bool = row.get("is_active");
    if !is_active {
        return Err(ServerError::Unauthorized("บัญชีผู้ใช้นี้ถูกระงับการใช้งาน".into()));
    }

    let role: String = row.get("role");
    let role_id: Option<Uuid> = row.get("role_id");
    let is_super_admin: bool = row.get("is_super_admin");
    let must_change_password: bool = row.get("must_change_password");

    let permissions = resolve_effective_permissions(pool, claims.sub, &role, role_id, is_super_admin).await?;

    Ok(AuthContext {
        user_id: row.get("id"),
        mill_id: row.get("mill_id"),
        username: row.get("username"),
        full_name: row.get("full_name"),
        role,
        role_id,
        role_code: row.get("role_code"),
        role_name: row.get("role_name"),
        is_super_admin,
        must_change_password,
        device_id: claims.device_id,
        permissions,
    })
}

pub async fn resolve_effective_permissions(
    pool: &PgPool,
    user_id: Uuid,
    legacy_role: &str,
    role_id: Option<Uuid>,
    is_super_admin: bool,
) -> ServerResult<Vec<String>> {
    if is_super_admin {
        return Ok(all_permission_keys());
    }

    let mut set: HashSet<String> = HashSet::new();
    if let Some(rid) = role_id {
        let perms: Vec<String> = sqlx::query_scalar(
            "SELECT permission_key FROM role_permissions WHERE role_id = $1",
        )
        .bind(rid)
        .fetch_all(pool)
        .await?;
        set.extend(perms);
    } else if legacy_role == "admin" {
        set.extend(all_permission_keys());
    } else {
        set.extend(default_operator_permissions().into_iter().map(String::from));
    }

    let overrides = sqlx::query(
        "SELECT permission_key, effect FROM user_permission_overrides WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    for ov in overrides {
        let key: String = ov.get("permission_key");
        let effect: String = ov.get("effect");
        match effect.as_str() {
            "grant" => {
                set.insert(key);
            }
            "deny" => {
                set.remove(&key);
            }
            _ => {}
        }
    }

    let mut list: Vec<String> = set.into_iter().collect();
    list.sort();
    Ok(list)
}

impl FromRequestParts<AppState> for AuthContextAllowPasswordChange {
    type Rejection = ServerError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = extract_bearer_header(parts)
            .ok_or_else(|| ServerError::Unauthorized("กรุณาส่ง Authorization: Bearer token".into()))?;
        let claims = decode_access_token(&token, &state.config.jwt_secret)?;
        let ctx = resolve_auth_from_claims(&state.pool, claims).await?;
        Ok(Self(ctx))
    }
}

impl FromRequestParts<AppState> for AuthContext {
    type Rejection = ServerError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let AuthContextAllowPasswordChange(ctx) =
            AuthContextAllowPasswordChange::from_request_parts(parts, state).await?;
        if ctx.must_change_password {
            return Err(ServerError::PasswordChangeRequired);
        }
        Ok(ctx)
    }
}

impl FromRequestParts<AppState> for SseAuthContext {
    type Rejection = ServerError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = if let Some(h) = extract_bearer_header(parts) {
            h
        } else {
            let Query(q) = Query::<TokenQuery>::from_request_parts(parts, state)
                .await
                .map_err(|_| ServerError::Unauthorized("ไม่พบ access_token".into()))?;
            q.access_token
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| ServerError::Unauthorized("กรุณาส่ง Authorization token หรือ access_token".into()))?
        };
        let claims = decode_access_token(&token, &state.config.jwt_secret)?;
        let ctx = resolve_auth_from_claims(&state.pool, claims).await?;
        if ctx.must_change_password {
            return Err(ServerError::PasswordChangeRequired);
        }
        Ok(Self(ctx))
    }
}
