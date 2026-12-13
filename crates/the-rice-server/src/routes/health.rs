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
