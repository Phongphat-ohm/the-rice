use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use rand_core::OsRng;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::security::rbac::resolve_user_access;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionUser {
    pub id: i64,
    pub username: String,
    pub full_name: String,
    pub role: String, // legacy compat: "admin" | "operator"
    pub role_id: i64,
    pub role_code: String,
    pub role_name: String,
    pub is_super_admin: bool,
    pub permissions: Vec<String>,
    pub must_change_password: bool,
}

pub fn hash_password(plain: &str) -> AppResult<String> {
    if plain.len() < 4 {
        return Err(AppError::Validation(
            "รหัสผ่านต้องมีอย่างน้อย 4 ตัวอักษร".into(),
        ));
    }
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    argon2
        .hash_password(plain.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::Internal(format!("ไม่สามารถเข้ารหัสรหัสผ่านได้: {e}")))
}

pub fn verify_password(plain: &str, hash: &str) -> bool {
    let parsed = match PasswordHash::new(hash) {
        Ok(p) => p,
        Err(_) => return false,
    };
    Argon2::default()
        .verify_password(plain.as_bytes(), &parsed)
        .is_ok()
}

pub fn require_auth(session: &Option<SessionUser>) -> AppResult<SessionUser> {
    session.clone().ok_or(AppError::Unauthorized)
}

pub fn build_session_user(conn: &Connection, user_id: i64) -> AppResult<SessionUser> {
    let (id, username, full_name, must_change_password): (i64, String, String, i64) = conn
        .query_row(
            "SELECT id, username, full_name, must_change_password FROM users WHERE id = ?1",
            params![user_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|_| AppError::Unauthorized)?;

    let access = resolve_user_access(conn, user_id)?;
    if !access.is_active {
        return Err(AppError::Validation("บัญชีผู้ใช้นี้ถูกระงับการใช้งาน".into()));
    }

    Ok(SessionUser {
        id,
        username,
        full_name,
        role: if access.is_super_admin {
            "admin".to_string()
        } else {
            "operator".to_string()
        },
        role_id: access.role_id,
        role_code: access.role_code,
        role_name: access.role_name,
        is_super_admin: access.is_super_admin,
        permissions: access.effective_permissions,
        must_change_password: must_change_password != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_argon2_hash_and_verify() {
        let hash = hash_password("secret1234").unwrap();
        assert!(verify_password("secret1234", &hash));
        assert!(!verify_password("wrong", &hash));
    }

    #[test]
    fn test_require_auth() {
        assert!(require_auth(&None).is_err());
        let user = Some(SessionUser {
            id: 1,
            username: "admin".into(),
            full_name: "ผู้ดูแลระบบ".into(),
            role: "admin".into(),
            role_id: 1,
            role_code: "super_admin".into(),
            role_name: "ผู้ดูแลระบบสูงสุด".into(),
            is_super_admin: true,
            permissions: vec![],
            must_change_password: false,
        });
        assert!(require_auth(&user).is_ok());
    }
}
