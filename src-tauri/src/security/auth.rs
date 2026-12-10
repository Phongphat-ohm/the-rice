use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use rand_core::OsRng;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionUser {
    pub id: i64,
    pub username: String,
    pub full_name: String,
    pub role: String, // "admin" | "operator"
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

pub fn require_admin(session: &Option<SessionUser>) -> AppResult<SessionUser> {
    let user = require_auth(session)?;
    if user.role != "admin" {
        return Err(AppError::Forbidden);
    }
    Ok(user)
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
    fn test_rbac_guards() {
        assert!(require_auth(&None).is_err());
        let op = Some(SessionUser {
            id: 2,
            username: "op1".into(),
            full_name: "พนักงานชั่ง".into(),
            role: "operator".into(),
            must_change_password: false,
        });
        assert!(require_auth(&op).is_ok());
        assert!(require_admin(&op).is_err());

        let admin = Some(SessionUser {
            id: 1,
            username: "admin".into(),
            full_name: "ผู้ดูแลระบบ".into(),
            role: "admin".into(),
            must_change_password: false,
        });
        assert!(require_admin(&admin).is_ok());
    }
}
