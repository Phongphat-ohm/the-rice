use axum::{extract::State, Json};
use serde::Serialize;

use crate::error::{ServerError, ServerResult};
use crate::state::AppState;
use crate::SERVER_VERSION;

#[derive(Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub version: &'static str,
    pub db: &'static str,
}

#[derive(Debug, Serialize)]
pub struct WebFeatureCapabilities {
    pub weigh: bool,
    pub payments: bool,
    pub master: bool,
    pub warehouses: bool,
    pub stock_adjust: bool,
    pub milling: bool,
    pub custom_milling: bool,
    pub settings: bool,
    pub users: bool,
    pub exports: bool,
}

#[derive(Debug, Serialize)]
pub struct WebConfigResponse {
    pub is_initialized: bool,
    pub mill_name: String,
    pub read_only_mode: bool,
    pub version: &'static str,
    pub capabilities: WebFeatureCapabilities,
}

impl WebFeatureCapabilities {
    pub fn from_write_flag(web_write_enabled: bool) -> Self {
        Self {
            weigh: false,
            payments: web_write_enabled,
            master: web_write_enabled,
            warehouses: web_write_enabled,
            stock_adjust: false,
            milling: false,
            custom_milling: web_write_enabled,
            settings: web_write_enabled,
            users: false,
            exports: true,
        }
    }
}

pub async fn health(State(state): State<AppState>) -> ServerResult<Json<HealthResponse>> {
    let ping: Result<i32, sqlx::Error> = sqlx::query_scalar("SELECT 1")
        .fetch_one(&state.pool)
        .await;

    match ping {
        Ok(1) => Ok(Json(HealthResponse {
            status: "ok",
            version: SERVER_VERSION,
            db: "ok",
        })),
        Ok(_) => Err(ServerError::ServiceUnavailable(
            "Unexpected database health response".into(),
        )),
        Err(e) => {
            tracing::error!(error = %e, "Health check DB ping failed");
            Err(ServerError::ServiceUnavailable(
                "Database connection failed".into(),
            ))
        }
    }
}

/// Public unauthenticated boot endpoint for Web View (Phase 6).
/// Exposes ONLY non-sensitive public branding (mill name) and feature-flag capabilities.
pub async fn web_config(State(state): State<AppState>) -> ServerResult<Json<WebConfigResponse>> {
    let mill_name: Option<String> = sqlx::query_scalar(
        "SELECT name FROM mills ORDER BY created_at ASC LIMIT 1",
    )
    .fetch_optional(&state.pool)
    .await?;

    let is_initialized = mill_name.is_some();
    let web_write_enabled = state.config.web_write_enabled;

    Ok(Json(WebConfigResponse {
        is_initialized,
        mill_name: mill_name.unwrap_or_else(|| "The Rice".to_string()),
        read_only_mode: !web_write_enabled,
        version: SERVER_VERSION,
        capabilities: WebFeatureCapabilities::from_write_flag(web_write_enabled),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_web_capabilities_read_only_default() {
        let caps = WebFeatureCapabilities::from_write_flag(false);
        assert!(!caps.weigh);
        assert!(!caps.payments);
        assert!(!caps.master);
        assert!(!caps.warehouses);
        assert!(!caps.custom_milling);
        assert!(!caps.settings);
        assert!(caps.exports);
    }

    #[test]
    fn test_web_capabilities_write_enabled() {
        let caps = WebFeatureCapabilities::from_write_flag(true);
        assert!(!caps.weigh);
        assert!(caps.payments);
        assert!(caps.master);
        assert!(caps.warehouses);
        assert!(caps.settings);
        assert!(!caps.stock_adjust);
        assert!(!caps.milling);
        assert!(caps.custom_milling);
        assert!(!caps.users);
        assert!(caps.exports);
    }
}
