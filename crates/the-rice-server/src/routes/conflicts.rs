use axum::{
    extract::{Path, Query, State},
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

use crate::error::{ServerError, ServerResult};
use crate::middleware::auth::AuthContext;
use crate::services::sync_engine::{append_sync_event, upsert_weigh_ticket_row};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListConflictsQuery {
    pub status: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SyncConflictRow {
    pub id: Uuid,
    pub event_id: Uuid,
    pub mill_id: Uuid,
    pub entity_table: String,
    pub entity_uuid: Uuid,
    pub local_json: Value,
    pub incoming_json: Value,
    pub reason: String,
    pub status: String,
    pub resolution: Option<Value>,
    pub resolved_by: Option<String>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct ResolveConflictRequest {
    pub action: String, // "keep_server" | "apply_incoming" | "dismiss"
    #[serde(default)]
    pub note: String,
}

pub async fn list_conflicts(
    State(state): State<AppState>,
    auth: AuthContext,
    Query(q): Query<ListConflictsQuery>,
) -> ServerResult<Json<Vec<SyncConflictRow>>> {
    auth.require_any_permission(&["settings.audit", "settings.general"])?;

    let status = q
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(st) = status {
        if !matches!(st, "pending" | "resolved" | "dismissed") {
            return Err(ServerError::BadRequest("สถานะ conflict ไม่ถูกต้อง".into()));
        }
    }

    let rows = sqlx::query(
        "SELECT id, event_id, mill_id, entity_table, entity_uuid,
                local_json, incoming_json, reason, status, resolution,
                resolved_by, resolved_at, created_at
         FROM sync_conflicts
         WHERE mill_id = $1 AND ($2::TEXT IS NULL OR status = $2)
         ORDER BY created_at DESC
         LIMIT 200",
    )
    .bind(auth.mill_id)
    .bind(status)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| SyncConflictRow {
                id: r.get("id"),
                event_id: r.get("event_id"),
                mill_id: r.get("mill_id"),
                entity_table: r.get("entity_table"),
                entity_uuid: r.get("entity_uuid"),
                local_json: r.get("local_json"),
                incoming_json: r.get("incoming_json"),
                reason: r.get("reason"),
                status: r.get("status"),
                resolution: r.get("resolution"),
                resolved_by: r.get("resolved_by"),
                resolved_at: r.get("resolved_at"),
                created_at: r.get("created_at"),
            })
            .collect(),
    ))
}

pub async fn resolve_conflict(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(conflict_id): Path<Uuid>,
    Json(req): Json<ResolveConflictRequest>,
) -> ServerResult<Json<SyncConflictRow>> {
    auth.require_permission("settings.general")?;
    auth.ensure_web_write_allowed(state.config.web_write_enabled)?;

    let action = req.action.trim();
    if !matches!(action, "keep_server" | "apply_incoming" | "dismiss") {
        return Err(ServerError::BadRequest(
            "action ต้องเป็น keep_server, apply_incoming หรือ dismiss".into(),
        ));
    }

    let mut tx = state.pool.begin().await?;
    let row = sqlx::query(
        "SELECT id, event_id, mill_id, entity_table, entity_uuid,
                local_json, incoming_json, reason, status
         FROM sync_conflicts
         WHERE id = $1 AND mill_id = $2
         FOR UPDATE",
    )
    .bind(conflict_id)
    .bind(auth.mill_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ServerError::NotFound("ไม่พบรายการความขัดแย้งที่ระบุ".into()))?;

    let current_status: String = row.get("status");
    if current_status != "pending" {
        return Err(ServerError::Conflict(
            "รายการความขัดแย้งนี้ถูกดำเนินการไปแล้ว".into(),
        ));
    }

    let entity_table: String = row.get("entity_table");
    let entity_uuid: Uuid = row.get("entity_uuid");
    let incoming_json: Value = row.get("incoming_json");
    let origin = auth.device_id.as_deref().unwrap_or("cloud");
    let mut emitted_seq: Option<i64> = None;

    if action == "apply_incoming" {
        if entity_table == "weigh_tickets" {
            upsert_weigh_ticket_row(&mut tx, auth.mill_id, entity_uuid, origin, &incoming_json)
                .await?;
            // Bump version so all devices accept the admin-resolved winner
            let updated_snap: Value = sqlx::query_scalar(
                "UPDATE weigh_tickets
                 SET version = version + 1, updated_at = now(), synced_at = now(), origin_device_id = $3
                 WHERE id = $1 AND mill_id = $2
                 RETURNING row_to_json(weigh_tickets.*)",
            )
            .bind(entity_uuid)
            .bind(auth.mill_id)
            .bind(origin)
            .fetch_one(&mut *tx)
            .await?;

            let seq = append_sync_event(
                &mut tx,
                Uuid::now_v7(),
                auth.mill_id,
                "weigh_tickets",
                entity_uuid,
                "update",
                &updated_snap,
                origin,
            )
            .await?;
            emitted_seq = Some(seq);
        } else {
            return Err(ServerError::BadRequest(format!(
                "ยังไม่รองรับ apply_incoming สำหรับตาราง '{entity_table}'"
            )));
        }
    }

    let new_status = if action == "dismiss" {
        "dismissed"
    } else {
        "resolved"
    };
    let resolution = json!({
        "action": action,
        "note": req.note.trim(),
    });

    let updated = sqlx::query(
        "UPDATE sync_conflicts
         SET status = $3, resolution = $4, resolved_by = $5, resolved_at = now()
         WHERE id = $1 AND mill_id = $2
         RETURNING id, event_id, mill_id, entity_table, entity_uuid,
                   local_json, incoming_json, reason, status, resolution,
                   resolved_by, resolved_at, created_at",
    )
    .bind(conflict_id)
    .bind(auth.mill_id)
    .bind(new_status)
    .bind(&resolution)
    .bind(&auth.username)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        "INSERT INTO audit_logs (id, mill_id, user_id, username, action, entity_type, entity_id, after_json, origin_device_id)
         VALUES ($1, $2, $3, $4, 'RESOLVE_CONFLICT', $5, $6, $7, $8)",
    )
    .bind(Uuid::now_v7())
    .bind(auth.mill_id)
    .bind(auth.user_id)
    .bind(&auth.username)
    .bind(&entity_table)
    .bind(entity_uuid.to_string())
    .bind(&resolution)
    .bind(origin)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    if let Some(seq) = emitted_seq {
        state.broadcaster.notify(auth.mill_id, seq, origin);
    }

    Ok(Json(SyncConflictRow {
        id: updated.get("id"),
        event_id: updated.get("event_id"),
        mill_id: updated.get("mill_id"),
        entity_table: updated.get("entity_table"),
        entity_uuid: updated.get("entity_uuid"),
        local_json: updated.get("local_json"),
        incoming_json: updated.get("incoming_json"),
        reason: updated.get("reason"),
        status: updated.get("status"),
        resolution: updated.get("resolution"),
        resolved_by: updated.get("resolved_by"),
        resolved_at: updated.get("resolved_at"),
        created_at: updated.get("created_at"),
    }))
}
