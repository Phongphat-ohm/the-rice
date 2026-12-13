use std::net::SocketAddr;

use crate::error::{ServerError, ServerResult};

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub database_url: String,
    pub jwt_secret: String,
    pub bind_addr: SocketAddr,
    pub cors_origins: Vec<String>,
    pub access_token_ttl_secs: i64,
    pub refresh_token_ttl_days: i64,
    pub db_max_connections: u32,
    pub run_migrations: bool,
    pub bootstrap_token: Option<String>,
    pub auth_rate_limit_max: u32,
    pub auth_rate_limit_window_secs: u64,
}

impl ServerConfig {
    pub fn from_env() -> ServerResult<Self> {
        let database_url = std::env::var("DATABASE_URL")
            .map_err(|_| ServerError::Config("Missing required environment variable DATABASE_URL".into()))?;
        if database_url.trim().is_empty() {
            return Err(ServerError::Config("DATABASE_URL must not be empty".into()));
        }

        let jwt_secret = std::env::var("JWT_SECRET")
            .map_err(|_| ServerError::Config("Missing required environment variable JWT_SECRET".into()))?;
        if jwt_secret.len() < 32 {
            return Err(ServerError::Config(
                "JWT_SECRET must be at least 32 characters long".into(),
            ));
        }

        let bind_raw = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string());
        let bind_addr: SocketAddr = bind_raw
            .parse()
            .map_err(|e| ServerError::Config(format!("Invalid BIND_ADDR '{bind_raw}': {e}")))?;

        let cors_origins = std::env::var("CORS_ORIGINS")
            .ok()
            .map(|raw| {
                raw.split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let access_token_ttl_secs = std::env::var("ACCESS_TOKEN_TTL_SECS")
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|&v| v >= 60)
            .unwrap_or(900);

        let refresh_token_ttl_days = std::env::var("REFRESH_TOKEN_TTL_DAYS")
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|&v| v >= 1)
            .unwrap_or(30);

        let db_max_connections = std::env::var("DB_MAX_CONNECTIONS")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|&v| v >= 1)
            .unwrap_or(16);

        let run_migrations = std::env::var("RUN_MIGRATIONS")
            .ok()
            .map(|v| !matches!(v.to_ascii_lowercase().as_str(), "0" | "false" | "no"))
            .unwrap_or(true);

        let bootstrap_token = std::env::var("BOOTSTRAP_TOKEN")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let auth_rate_limit_max = std::env::var("AUTH_RATE_LIMIT_MAX")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|&v| v >= 1)
            .unwrap_or(30);

        let auth_rate_limit_window_secs = std::env::var("AUTH_RATE_LIMIT_WINDOW_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|&v| v >= 1)
            .unwrap_or(60);

        Ok(Self {
            database_url,
            jwt_secret,
            bind_addr,
            cors_origins,
            access_token_ttl_secs,
            refresh_token_ttl_days,
            db_max_connections,
            run_migrations,
            bootstrap_token,
            auth_rate_limit_max,
            auth_rate_limit_window_secs,
        })
    }

    pub fn for_tests(database_url: String) -> Self {
        Self {
            database_url,
            jwt_secret: "test-jwt-secret-key-with-at-least-32-characters!!".to_string(),
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            cors_origins: vec![],
            access_token_ttl_secs: 900,
            refresh_token_ttl_days: 30,
            db_max_connections: 8,
            run_migrations: true,
            bootstrap_token: None,
            auth_rate_limit_max: 200,
            auth_rate_limit_window_secs: 60,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_for_tests_has_valid_defaults() {
        let cfg = ServerConfig::for_tests("postgres://localhost/test".into());
        assert!(cfg.jwt_secret.len() >= 32);
        assert_eq!(cfg.access_token_ttl_secs, 900);
        assert_eq!(cfg.refresh_token_ttl_days, 30);
    }
}
