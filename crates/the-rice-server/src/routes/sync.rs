use axum::{
    extract::{Query, State},
    Json,
};
use serde::Deserialize;

use crate::error::{ServerError, ServerResult};
use crate::middleware::auth::AuthContext;
use crate::services::sync_engine::{
    process_push_batch, pull_events, PullResponse, PushRequest, PushResponse,
};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct PullQuery {
    #[serde(default)]
    pub cursor: i64,
    #[serde(default = "default_pull_limit")]
    pub limit: i64,
}

fn default_pull_limit() -> i64 {
    200
}

pub async fn push(
    State(state): State<AppState>,
    auth: AuthContext,
    Json(req): Json<PushRequest>,
) -> ServerResult<Json<PushResponse>> {
    let device_id = req.device_id.trim();
    if device_id.is_empty() {
        return Err(ServerError::BadRequest("กรุณาระบุ device_id".into()));
    }

    let response = process_push_batch(&state.pool, auth.mill_id, device_id, req.events).await?;

    if response.applied_count > 0 {
        state
            .broadcaster
            .notify(auth.mill_id, response.latest_seq, device_id);
    }

    Ok(Json(response))
}

pub async fn pull(
    State(state): State<AppState>,
    auth: AuthContext,
    Query(q): Query<PullQuery>,
) -> ServerResult<Json<PullResponse>> {
    let response = pull_events(
        &state.pool,
        auth.mill_id,
        q.cursor.max(0),
        q.limit,
        auth.device_id.as_deref(),
    )
    .await?;

    Ok(Json(response))
}
