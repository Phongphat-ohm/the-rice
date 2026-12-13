use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::Utc;
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::{ServerError, ServerResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    pub mill_id: Uuid,
    pub username: String,
    pub role: String,
    pub device_id: Option<String>,
    pub jti: Uuid,
    pub iat: usize,
    pub exp: usize,
}

pub fn encode_access_token(
    user_id: Uuid,
    mill_id: Uuid,
    username: &str,
    role: &str,
    device_id: Option<String>,
    ttl_secs: i64,
    secret: &str,
) -> ServerResult<String> {
    let now = Utc::now().timestamp();
    let claims = Claims {
        sub: user_id,
        mill_id,
        username: username.to_string(),
        role: role.to_string(),
        device_id,
        jti: Uuid::now_v7(),
        iat: now as usize,
        exp: (now + ttl_secs) as usize,
    };
    encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| ServerError::Internal(format!("JWT encode failed: {e}")))
}

pub fn decode_access_token(token: &str, secret: &str) -> ServerResult<Claims> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.validate_exp = true;
    decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &validation,
    )
    .map(|data| data.claims)
    .map_err(|_| ServerError::Unauthorized("โทเค็นไม่ถูกต้องหรือหมดอายุแล้ว".into()))
}

/// Generate a 32-byte cryptographically random refresh token and its SHA-256 hex digest.
pub fn generate_refresh_token() -> (String, String) {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let raw = URL_SAFE_NO_PAD.encode(bytes);
    let hash = hash_refresh_token(&raw);
    (raw, hash)
}

pub fn hash_refresh_token(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_jwt_roundtrip_and_wrong_secret() {
        let secret = "super-secret-key-for-unit-tests-at-least-32-chars!";
        let user_id = Uuid::now_v7();
        let mill_id = Uuid::now_v7();
        let token = encode_access_token(
            user_id,
            mill_id,
            "admin",
            "admin",
            Some("dev-1".into()),
            900,
            secret,
        )
        .unwrap();

        let claims = decode_access_token(&token, secret).unwrap();
        assert_eq!(claims.sub, user_id);
        assert_eq!(claims.mill_id, mill_id);
        assert_eq!(claims.username, "admin");
        assert_eq!(claims.device_id.as_deref(), Some("dev-1"));

        assert!(decode_access_token(&token, "wrong-secret-key-at-least-32-chars!!").is_err());
    }

    #[test]
    fn test_refresh_token_hashing_is_deterministic() {
        let (raw, hash1) = generate_refresh_token();
        assert!(raw.len() >= 40);
        assert_eq!(hash1.len(), 64);
        assert_eq!(hash1, hash_refresh_token(&raw));
        assert_ne!(hash1, hash_refresh_token("different-token"));
    }
}
