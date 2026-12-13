use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use the_rice_core::auth::{
    all_permission_keys, default_operator_permissions, hash_password, verify_password,
};
use uuid::Uuid;

use crate::error::{ServerError, ServerResult};
use crate::middleware::auth::{
    resolve_effective_permissions, AuthContext, AuthContextAllowPasswordChange,
};
use crate::security::jwt::{encode_access_token, generate_refresh_token, hash_refresh_token};
use crate::state::AppState;

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct BootstrapRequest {
    pub mill_name: String,
    #[serde(default)]
    pub mill_address: String,
    #[serde(default)]
    pub mill_phone: String,
    #[serde(default)]
    pub mill_tax_id: String,
    pub admin_username: String,
    pub admin_full_name: String,
    pub admin_password: String,
}

#[derive(Debug, Serialize)]
pub struct BootstrapResponse {
    pub mill_id: Uuid,
    pub admin_user_id: Uuid,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: i64,
    pub user: CloudUserProfile,
}

#[derive(Debug, Deserialize)]
pub struct CloudLoginRequest {
    pub mill_id: Option<Uuid>,
    pub username: String,
    pub password: String,
    pub device_id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudUserProfile {
    pub id: Uuid,
    pub mill_id: Uuid,
    pub username: String,
    pub full_name: String,
    pub role: String,
    pub role_id: Option<Uuid>,
    pub role_code: String,
    pub role_name: String,
    pub is_super_admin: bool,
    pub must_change_password: bool,
    pub permissions: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: i64,
    pub user: CloudUserProfile,
}

#[derive(Debug, Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}

#[derive(Debug, Deserialize)]
pub struct LogoutRequest {
    pub refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Deserialize)]
pub struct RegisterDeviceRequest {
    pub device_id: String,
    pub station_code: String,
    #[serde(default)]
    pub device_name: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: Uuid,
    pub mill_id: Uuid,
    pub device_id: String,
    pub station_code: String,
    pub device_name: String,
    pub is_active: bool,
    pub last_pulled_cursor: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// One-Shot Cloud Bootstrap (0 mills -> seed initial mill, roles, super_admin)
// ---------------------------------------------------------------------------

pub async fn bootstrap(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<BootstrapRequest>,
) -> ServerResult<(StatusCode, Json<BootstrapResponse>)> {
    if let Some(expected) = &state.config.bootstrap_token {
        let provided = headers
            .get("x-bootstrap-token")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if provided != expected {
            return Err(ServerError::Forbidden(
                "X-Bootstrap-Token ไม่ถูกต้อง".into(),
            ));
        }
    }

    let mill_name = req.mill_name.trim();
    let username = req.admin_username.trim().to_lowercase();
    let full_name = req.admin_full_name.trim();
    if mill_name.is_empty() || username.is_empty() || full_name.is_empty() {
        return Err(ServerError::BadRequest(
            "กรุณากรอกชื่อโรงสี ชื่อผู้ใช้ และชื่อ-นามสกุลผู้ดูแลระบบให้ครบถ้วน".into(),
        ));
    }

    let password_hash = hash_password(&req.admin_password)?;

    let mut tx = state.pool.begin().await?;
    let existing_mills: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mills")
        .fetch_one(&mut *tx)
        .await?;
    if existing_mills > 0 {
        return Err(ServerError::Conflict(
            "ระบบได้รับการตั้งค่าเริ่มต้นแล้ว ไม่สามารถเรียก bootstrap ซ้ำได้".into(),
        ));
    }

    let mill_id = Uuid::now_v7();
    let super_admin_role_id = Uuid::now_v7();
    let operator_role_id = Uuid::now_v7();
    let admin_user_id = Uuid::now_v7();
    let settings_id = Uuid::now_v7();

    sqlx::query(
        "INSERT INTO mills (id, name, address, phone, tax_id)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(mill_id)
    .bind(mill_name)
    .bind(req.mill_address.trim())
    .bind(req.mill_phone.trim())
    .bind(req.mill_tax_id.trim())
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO app_settings (id, mill_id, mill_name, mill_address, mill_phone, mill_tax_id)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(settings_id)
    .bind(mill_id)
    .bind(mill_name)
    .bind(req.mill_address.trim())
    .bind(req.mill_phone.trim())
    .bind(req.mill_tax_id.trim())
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO roles (id, mill_id, code, name, description, is_system, is_super_admin)
         VALUES ($1, $2, 'super_admin', 'ผู้ดูแลระบบสูงสุด', 'มีสิทธิ์เข้าถึงทุกฟังก์ชันในระบบ', TRUE, TRUE),
                ($3, $2, 'operator', 'พนักงานชั่ง', 'สิทธิ์พื้นฐานสำหรับชั่งน้ำหนัก รับซื้อ-ขายออก และคลังสินค้า', TRUE, FALSE)",
    )
    .bind(super_admin_role_id)
    .bind(mill_id)
    .bind(operator_role_id)
    .execute(&mut *tx)
    .await?;

    for perm in all_permission_keys() {
        sqlx::query(
            "INSERT INTO role_permissions (role_id, permission_key) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(super_admin_role_id)
        .bind(&perm)
        .execute(&mut *tx)
        .await?;
    }

    for perm in default_operator_permissions() {
        sqlx::query(
            "INSERT INTO role_permissions (role_id, permission_key) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(operator_role_id)
        .bind(perm)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "INSERT INTO users (id, mill_id, username, password_hash, full_name, role, role_id, is_active, must_change_password)
         VALUES ($1, $2, $3, $4, $5, 'admin', $6, TRUE, FALSE)",
    )
    .bind(admin_user_id)
    .bind(mill_id)
    .bind(&username)
    .bind(&password_hash)
    .bind(full_name)
    .bind(super_admin_role_id)
    .execute(&mut *tx)
    .await?;

    let (raw_refresh, refresh_hash) = generate_refresh_token();
    let family_id = Uuid::now_v7();
    let expires_at = Utc::now() + Duration::days(state.config.refresh_token_ttl_days);

    sqlx::query(
        "INSERT INTO refresh_tokens (id, user_id, token_hash, device_id, expires_at, family_id)
         VALUES ($1, $2, $3, NULL, $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(admin_user_id)
    .bind(&refresh_hash)
    .bind(expires_at)
    .bind(family_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    let access_token = encode_access_token(
        admin_user_id,
        mill_id,
        &username,
        "admin",
        None,
        state.config.access_token_ttl_secs,
        &state.config.jwt_secret,
    )?;

    let user = CloudUserProfile {
        id: admin_user_id,
        mill_id,
        username,
        full_name: full_name.to_string(),
        role: "admin".to_string(),
        role_id: Some(super_admin_role_id),
        role_code: "super_admin".to_string(),
        role_name: "ผู้ดูแลระบบสูงสุด".to_string(),
        is_super_admin: true,
        must_change_password: false,
        permissions: all_permission_keys(),
    };

    Ok((
        StatusCode::CREATED,
        Json(BootstrapResponse {
            mill_id,
            admin_user_id,
            access_token,
            refresh_token: raw_refresh,
            expires_in: state.config.access_token_ttl_secs,
            user,
        }),
    ))
}

// ---------------------------------------------------------------------------
// Login / Refresh / Logout / Me / Change Password
// ---------------------------------------------------------------------------

pub async fn login(
    State(state): State<AppState>,
    Json(req): Json<CloudLoginRequest>,
) -> ServerResult<Json<TokenResponse>> {
    let username = req.username.trim().to_lowercase();
    if username.is_empty() || req.password.is_empty() {
        return Err(ServerError::BadRequest(
            "กรุณากรอกชื่อผู้ใช้และรหัสผ่าน".into(),
        ));
    }

    if !state.auth_limiter.check(&format!("login:{username}")) {
        return Err(ServerError::RateLimited);
    }

    let mill_id = match req.mill_id {
        Some(id) => id,
        None => {
            let mills: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM mills LIMIT 2")
                .fetch_all(&state.pool)
                .await?;
            match mills.as_slice() {
                [only] => *only,
                [] => {
                    return Err(ServerError::NotFound(
                        "ยังไม่มีข้อมูลโรงสีในระบบ กรุณาตั้งค่าเริ่มต้นก่อน".into(),
                    ))
                }
                _ => {
                    return Err(ServerError::BadRequest(
                        "มีหลายโรงสีในระบบ กรุณาระบุ mill_id".into(),
                    ))
                }
            }
        }
    };

    let row = sqlx::query(
        "SELECT u.id, u.mill_id, u.username, u.password_hash, u.full_name, u.role, u.role_id,
                u.is_active, u.must_change_password,
                COALESCE(r.code, CASE WHEN u.role = 'admin' THEN 'super_admin' ELSE 'operator' END) AS role_code,
                COALESCE(r.name, CASE WHEN u.role = 'admin' THEN 'ผู้ดูแลระบบสูงสุด' ELSE 'พนักงานชั่ง' END) AS role_name,
                COALESCE(r.is_super_admin, (u.role = 'admin')) AS is_super_admin
         FROM users u
         LEFT JOIN roles r ON r.id = u.role_id AND r.deleted_at IS NULL
         WHERE u.mill_id = $1 AND u.username = $2 AND u.deleted_at IS NULL",
    )
    .bind(mill_id)
    .bind(&username)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ServerError::Unauthorized("ชื่อผู้ใช้หรือรหัสผ่านไม่ถูกต้อง".into()))?;

    let is_active: bool = row.get("is_active");
    if !is_active {
        return Err(ServerError::Unauthorized("บัญชีผู้ใช้นี้ถูกระงับการใช้งาน".into()));
    }

    let password_hash: String = row.get("password_hash");
    if !verify_password(&req.password, &password_hash) {
        return Err(ServerError::Unauthorized("ชื่อผู้ใช้หรือรหัสผ่านไม่ถูกต้อง".into()));
    }

    let user_id: Uuid = row.get("id");
    let role: String = row.get("role");
    let role_id: Option<Uuid> = row.get("role_id");
    let is_super_admin: bool = row.get("is_super_admin");
    let must_change_password: bool = row.get("must_change_password");

    // Optionally link to registered device row if device_id string matches
    let device_row_id: Option<Uuid> = if let Some(ref dev_str) = req.device_id {
        let trimmed = dev_str.trim();
        if trimmed.is_empty() {
            None
        } else {
            sqlx::query_scalar(
                "SELECT id FROM devices WHERE mill_id = $1 AND device_id = $2 AND is_active = TRUE",
            )
            .bind(mill_id)
            .bind(trimmed)
            .fetch_optional(&state.pool)
            .await?
        }
    } else {
        None
    };

    let (raw_refresh, refresh_hash) = generate_refresh_token();
    let family_id = Uuid::now_v7();
    let expires_at = Utc::now() + Duration::days(state.config.refresh_token_ttl_days);

    sqlx::query(
        "INSERT INTO refresh_tokens (id, user_id, token_hash, device_id, expires_at, family_id)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(&refresh_hash)
    .bind(device_row_id)
    .bind(expires_at)
    .bind(family_id)
    .execute(&state.pool)
    .await?;

    let _ = sqlx::query(
        "INSERT INTO audit_logs (id, mill_id, user_id, username, action, entity_type, entity_id, origin_device_id)
         VALUES ($1, $2, $3, $4, 'LOGIN', 'user', $5, $6)",
    )
    .bind(Uuid::now_v7())
    .bind(mill_id)
    .bind(user_id)
    .bind(&username)
    .bind(user_id.to_string())
    .bind(req.device_id.as_deref().unwrap_or("cloud"))
    .execute(&state.pool)
    .await;

    let permissions =
        resolve_effective_permissions(&state.pool, user_id, &role, role_id, is_super_admin).await?;

    let access_token = encode_access_token(
        user_id,
        mill_id,
        &username,
        &role,
        req.device_id.clone(),
        state.config.access_token_ttl_secs,
        &state.config.jwt_secret,
    )?;

    Ok(Json(TokenResponse {
        access_token,
        refresh_token: raw_refresh,
        expires_in: state.config.access_token_ttl_secs,
        user: CloudUserProfile {
            id: user_id,
            mill_id,
            username,
            full_name: row.get("full_name"),
            role,
            role_id,
            role_code: row.get("role_code"),
            role_name: row.get("role_name"),
            is_super_admin,
            must_change_password,
            permissions,
        },
    }))
}

pub async fn refresh(
    State(state): State<AppState>,
    Json(req): Json<RefreshRequest>,
) -> ServerResult<Json<TokenResponse>> {
    let token_hash = hash_refresh_token(req.refresh_token.trim());
    if !state.auth_limiter.check(&format!("refresh:{}", &token_hash[..16])) {
        return Err(ServerError::RateLimited);
    }

    let mut tx = state.pool.begin().await?;

    let token_row = sqlx::query(
        "SELECT rt.id, rt.user_id, rt.device_id, rt.expires_at, rt.revoked_at, rt.family_id,
                d.device_id AS device_code
         FROM refresh_tokens rt
         LEFT JOIN devices d ON d.id = rt.device_id
         WHERE rt.token_hash = $1
         FOR UPDATE OF rt",
    )
    .bind(&token_hash)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ServerError::Unauthorized("Refresh token ไม่ถูกต้อง".into()))?;

    let token_id: Uuid = token_row.get("id");
    let user_id: Uuid = token_row.get("user_id");
    let device_uuid: Option<Uuid> = token_row.get("device_id");
    let device_code: Option<String> = token_row.get("device_code");
    let expires_at: DateTime<Utc> = token_row.get("expires_at");
    let revoked_at: Option<DateTime<Utc>> = token_row.get("revoked_at");
    let family_id: Uuid = token_row.get("family_id");

    // Reuse detection: if an already-revoked refresh token is presented, revoke the whole family!
    if revoked_at.is_some() {
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = now()
             WHERE family_id = $1 AND revoked_at IS NULL",
        )
        .bind(family_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        tracing::warn!(user_id = %user_id, family_id = %family_id, "Refresh token reuse detected; revoked entire family");
        return Err(ServerError::Unauthorized(
            "ตรวจพบการใช้ Refresh token ซ้ำ เซสชันถูกยกเลิกเพื่อความปลอดภัย".into(),
        ));
    }

    if expires_at <= Utc::now() {
        sqlx::query("UPDATE refresh_tokens SET revoked_at = now() WHERE id = $1")
            .bind(token_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Err(ServerError::Unauthorized("Refresh token หมดอายุแล้ว".into()));
    }

    // Revoke current token and issue rotated replacement in the same family
    sqlx::query("UPDATE refresh_tokens SET revoked_at = now() WHERE id = $1")
        .bind(token_id)
        .execute(&mut *tx)
        .await?;

    let user_row = sqlx::query(
        "SELECT u.id, u.mill_id, u.username, u.full_name, u.role, u.role_id,
                u.is_active, u.must_change_password,
                COALESCE(r.code, CASE WHEN u.role = 'admin' THEN 'super_admin' ELSE 'operator' END) AS role_code,
                COALESCE(r.name, CASE WHEN u.role = 'admin' THEN 'ผู้ดูแลระบบสูงสุด' ELSE 'พนักงานชั่ง' END) AS role_name,
                COALESCE(r.is_super_admin, (u.role = 'admin')) AS is_super_admin
         FROM users u
         LEFT JOIN roles r ON r.id = u.role_id AND r.deleted_at IS NULL
         WHERE u.id = $1 AND u.deleted_at IS NULL",
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ServerError::Unauthorized("ไม่พบบัญชีผู้ใช้".into()))?;

    let is_active: bool = user_row.get("is_active");
    if !is_active {
        tx.commit().await?;
        return Err(ServerError::Unauthorized("บัญชีผู้ใช้นี้ถูกระงับการใช้งาน".into()));
    }

    let (new_raw_refresh, new_refresh_hash) = generate_refresh_token();
    let new_expires_at = Utc::now() + Duration::days(state.config.refresh_token_ttl_days);

    sqlx::query(
        "INSERT INTO refresh_tokens (id, user_id, token_hash, device_id, expires_at, family_id)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(Uuid::now_v7())
    .bind(user_id)
    .bind(&new_refresh_hash)
    .bind(device_uuid)
    .bind(new_expires_at)
    .bind(family_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    let mill_id: Uuid = user_row.get("mill_id");
    let username: String = user_row.get("username");
    let role: String = user_row.get("role");
    let role_id: Option<Uuid> = user_row.get("role_id");
    let is_super_admin: bool = user_row.get("is_super_admin");
    let must_change_password: bool = user_row.get("must_change_password");

    let permissions =
        resolve_effective_permissions(&state.pool, user_id, &role, role_id, is_super_admin).await?;

    let access_token = encode_access_token(
        user_id,
        mill_id,
        &username,
        &role,
        device_code,
        state.config.access_token_ttl_secs,
        &state.config.jwt_secret,
    )?;

    Ok(Json(TokenResponse {
        access_token,
        refresh_token: new_raw_refresh,
        expires_in: state.config.access_token_ttl_secs,
        user: CloudUserProfile {
            id: user_id,
            mill_id,
            username,
            full_name: user_row.get("full_name"),
            role,
            role_id,
            role_code: user_row.get("role_code"),
            role_name: user_row.get("role_name"),
            is_super_admin,
            must_change_password,
            permissions,
        },
    }))
}

pub async fn logout(
    State(state): State<AppState>,
    AuthContextAllowPasswordChange(auth): AuthContextAllowPasswordChange,
    Json(req): Json<LogoutRequest>,
) -> ServerResult<StatusCode> {
    if let Some(raw) = req.refresh_token.filter(|s| !s.trim().is_empty()) {
        let hash = hash_refresh_token(raw.trim());
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = now()
             WHERE user_id = $1 AND token_hash = $2 AND revoked_at IS NULL",
        )
        .bind(auth.user_id)
        .bind(hash)
        .execute(&state.pool)
        .await?;
    } else {
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = now()
             WHERE user_id = $1 AND revoked_at IS NULL",
        )
        .bind(auth.user_id)
        .execute(&state.pool)
        .await?;
    }

    let _ = sqlx::query(
        "INSERT INTO audit_logs (id, mill_id, user_id, username, action, entity_type, entity_id, origin_device_id)
         VALUES ($1, $2, $3, $4, 'LOGOUT', 'user', $5, $6)",
    )
    .bind(Uuid::now_v7())
    .bind(auth.mill_id)
    .bind(auth.user_id)
    .bind(&auth.username)
    .bind(auth.user_id.to_string())
    .bind(auth.device_id.as_deref().unwrap_or("cloud"))
    .execute(&state.pool)
    .await;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn me(
    AuthContextAllowPasswordChange(auth): AuthContextAllowPasswordChange,
) -> Json<CloudUserProfile> {
    Json(CloudUserProfile {
        id: auth.user_id,
        mill_id: auth.mill_id,
        username: auth.username,
        full_name: auth.full_name,
        role: auth.role,
        role_id: auth.role_id,
        role_code: auth.role_code,
        role_name: auth.role_name,
        is_super_admin: auth.is_super_admin,
        must_change_password: auth.must_change_password,
        permissions: auth.permissions,
    })
}

pub async fn change_password(
    State(state): State<AppState>,
    AuthContextAllowPasswordChange(auth): AuthContextAllowPasswordChange,
    Json(req): Json<ChangePasswordRequest>,
) -> ServerResult<StatusCode> {
    let current_hash: String =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1 AND mill_id = $2")
            .bind(auth.user_id)
            .bind(auth.mill_id)
            .fetch_one(&state.pool)
            .await?;

    if !verify_password(&req.current_password, &current_hash) {
        return Err(ServerError::Unauthorized("รหัสผ่านเดิมไม่ถูกต้อง".into()));
    }

    let new_hash = hash_password(&req.new_password)?;
    let mut tx = state.pool.begin().await?;
    sqlx::query(
        "UPDATE users
         SET password_hash = $1, must_change_password = FALSE, version = version + 1, updated_at = now()
         WHERE id = $2 AND mill_id = $3",
    )
    .bind(&new_hash)
    .bind(auth.user_id)
    .bind(auth.mill_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = now()
         WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(auth.user_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------
// Device Registration (/api/v1/devices/register & /api/v1/devices)
// ---------------------------------------------------------------------------

fn validate_station_code(raw: &str) -> ServerResult<String> {
    let upper = raw.trim().to_uppercase();
    if upper.is_empty()
        || upper.len() > 8
        || !upper.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return Err(ServerError::BadRequest(
            "station_code ต้องเป็นตัวอักษรภาษาอังกฤษหรือตัวเลขความยาว 1–8 ตัวอักษร (เช่น S1, S2)".into(),
        ));
    }
    Ok(upper)
}

pub async fn register_device(
    State(state): State<AppState>,
    auth: AuthContext,
    Json(req): Json<RegisterDeviceRequest>,
) -> ServerResult<(StatusCode, Json<DeviceInfo>)> {
    auth.require_permission("settings.general")?;

    let device_id = req.device_id.trim();
    if device_id.is_empty() || device_id.len() > 128 {
        return Err(ServerError::BadRequest(
            "device_id ต้องมีความยาว 1–128 ตัวอักษร".into(),
        ));
    }
    let station_code = validate_station_code(&req.station_code)?;
    let device_name = req.device_name.trim();

    let mut tx = state.pool.begin().await?;

    // Check if station_code is already assigned to a different device in the same mill
    let existing_station_owner: Option<String> = sqlx::query_scalar(
        "SELECT device_id FROM devices WHERE mill_id = $1 AND station_code = $2",
    )
    .bind(auth.mill_id)
    .bind(&station_code)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some(owner) = existing_station_owner {
        if owner != device_id {
            return Err(ServerError::Conflict(format!(
                "station_code '{station_code}' ถูกใช้งานแล้วโดยเครื่องอื่นในโรงสีนี้"
            )));
        }
    }

    let row = sqlx::query(
        "INSERT INTO devices (id, mill_id, device_id, station_code, device_name, is_active)
         VALUES ($1, $2, $3, $4, $5, TRUE)
         ON CONFLICT (mill_id, device_id) DO UPDATE
         SET station_code = EXCLUDED.station_code,
             device_name = EXCLUDED.device_name,
             is_active = TRUE,
             updated_at = now()
         RETURNING id, mill_id, device_id, station_code, device_name, is_active, last_pulled_cursor, created_at, updated_at",
    )
    .bind(Uuid::now_v7())
    .bind(auth.mill_id)
    .bind(device_id)
    .bind(&station_code)
    .bind(device_name)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(DeviceInfo {
            id: row.get("id"),
            mill_id: row.get("mill_id"),
            device_id: row.get("device_id"),
            station_code: row.get("station_code"),
            device_name: row.get("device_name"),
            is_active: row.get("is_active"),
            last_pulled_cursor: row.get("last_pulled_cursor"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        }),
    ))
}

pub async fn list_devices(
    State(state): State<AppState>,
    auth: AuthContext,
) -> ServerResult<Json<Vec<DeviceInfo>>> {
    auth.require_permission("settings.general")?;

    let rows = sqlx::query(
        "SELECT id, mill_id, device_id, station_code, device_name, is_active, last_pulled_cursor, created_at, updated_at
         FROM devices
         WHERE mill_id = $1
         ORDER BY station_code ASC",
    )
    .bind(auth.mill_id)
    .fetch_all(&state.pool)
    .await?;

    let list = rows
        .into_iter()
        .map(|row| DeviceInfo {
            id: row.get("id"),
            mill_id: row.get("mill_id"),
            device_id: row.get("device_id"),
            station_code: row.get("station_code"),
            device_name: row.get("device_name"),
            is_active: row.get("is_active"),
            last_pulled_cursor: row.get("last_pulled_cursor"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        })
        .collect();

    Ok(Json(list))
}
