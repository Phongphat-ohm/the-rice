use axum::{extract::State, Json};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::Row;
use uuid::Uuid;

use crate::error::{ServerError, ServerResult};
use crate::middleware::auth::AuthContext;
use crate::services::sync_engine::{
    get_latest_seq, process_push_batch, PushEvent, PushEventResult,
};
use crate::state::AppState;

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct MigrationRow {
    pub uuid: Uuid,
    pub payload: Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MigrationImportRequest {
    pub device_id: String,
    pub entity_table: String,
    pub rows: Vec<MigrationRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationImportResponse {
    pub entity_table: String,
    pub received: usize,
    pub applied: usize,
    pub skipped: usize,
    pub rejected: usize,
    pub latest_seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationTableCounts {
    pub warehouses: i64,
    pub companies: i64,
    pub products: i64,
    pub weigh_tickets: i64,
    pub stock_movements: i64,
    pub milling_batches: i64,
    pub milling_revisions: i64,
    pub roles: i64,
    pub users: i64,
    pub audit_logs: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WarehouseStockParity {
    pub warehouse_uuid: String,
    pub warehouse_code: String,
    pub warehouse_name: String,
    pub total_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationParitySnapshot {
    pub counts: MigrationTableCounts,
    pub buy_count: i64,
    pub buy_net_amount: f64,
    pub sell_count: i64,
    pub sell_net_amount: f64,
    pub warehouses_stock: Vec<WarehouseStockParity>,
    pub latest_seq: i64,
}

const ALLOWED_MIGRATION_TABLES: &[&str] = &[
    "roles",
    "users",
    "app_settings",
    "warehouses",
    "companies",
    "products",
    "weigh_tickets",
    "stock_movements",
    "milling_batches",
    "milling_revisions",
    "audit_logs",
];

// ---------------------------------------------------------------------------
// POST /api/v1/migration/import (Idempotent Chunked Import)
// ---------------------------------------------------------------------------

pub async fn import_chunk(
    State(state): State<AppState>,
    auth: AuthContext,
    Json(req): Json<MigrationImportRequest>,
) -> ServerResult<Json<MigrationImportResponse>> {
    if !auth.is_super_admin {
        return Err(ServerError::Forbidden(
            "เฉพาะผู้ดูแลระบบสูงสุดเท่านั้นที่สามารถนำเข้าข้อมูลย้ายระบบ (Migration) ได้".into(),
        ));
    }

    if !ALLOWED_MIGRATION_TABLES.contains(&req.entity_table.as_str()) {
        return Err(ServerError::BadRequest(format!(
            "ไม่รองรับตาราง '{}' สำหรับการย้ายข้อมูล",
            req.entity_table
        )));
    }
    if req.rows.len() > 500 {
        return Err(ServerError::BadRequest(
            "อัปโหลดได้สูงสุด 500 แถวต่อชุด (chunk)".into(),
        ));
    }

    let device_id = if req.device_id.trim().is_empty() {
        "migration"
    } else {
        req.device_id.trim()
    };

    let received = req.rows.len();
    // Deterministic event_id = row.uuid guarantees 100% idempotent resume/retry
    // and populates sync_events so additional stations (S2+) can pull full history.
    let push_events: Vec<PushEvent> = req
        .rows
        .into_iter()
        .map(|row| PushEvent {
            event_id: row.uuid,
            entity_table: req.entity_table.clone(),
            entity_uuid: row.uuid,
            operation: "insert".to_string(),
            payload: row.payload,
        })
        .collect();

    let batch_res = process_push_batch(&state.pool, &auth, device_id, push_events).await?;

    let mut applied = 0usize;
    let mut skipped = 0usize;
    let mut rejected = 0usize;
    for r in batch_res.results {
        match r {
            PushEventResult::Applied { .. } => applied += 1,
            PushEventResult::Duplicate { .. } => skipped += 1,
            PushEventResult::Conflict { .. } | PushEventResult::Rejected { .. } => rejected += 1,
        }
    }

    if applied > 0 {
        state
            .broadcaster
            .notify(auth.mill_id, batch_res.latest_seq, device_id);
    }

    Ok(Json(MigrationImportResponse {
        entity_table: req.entity_table,
        received,
        applied,
        skipped,
        rejected,
        latest_seq: batch_res.latest_seq,
    }))
}

// ---------------------------------------------------------------------------
// GET /api/v1/migration/parity (Authoritative Cloud Parity Summary)
// ---------------------------------------------------------------------------

async fn count_table(pool: &sqlx::PgPool, table: &str, mill_id: Uuid) -> ServerResult<i64> {
    let sql = format!("SELECT COUNT(*) FROM {table} WHERE mill_id = $1");
    let cnt: i64 = sqlx::query_scalar(&sql)
        .bind(mill_id)
        .fetch_one(pool)
        .await?;
    Ok(cnt)
}

pub async fn get_parity(
    State(state): State<AppState>,
    auth: AuthContext,
) -> ServerResult<Json<MigrationParitySnapshot>> {
    if !auth.is_super_admin {
        auth.require_permission("settings.general")?;
        auth.require_permission("settings.backup")?;
    }

    let mill_id = auth.mill_id;
    let counts = MigrationTableCounts {
        warehouses: count_table(&state.pool, "warehouses", mill_id).await?,
        companies: count_table(&state.pool, "companies", mill_id).await?,
        products: count_table(&state.pool, "products", mill_id).await?,
        weigh_tickets: count_table(&state.pool, "weigh_tickets", mill_id).await?,
        stock_movements: count_table(&state.pool, "stock_movements", mill_id).await?,
        milling_batches: count_table(&state.pool, "milling_batches", mill_id).await?,
        milling_revisions: count_table(&state.pool, "milling_revisions", mill_id).await?,
        roles: count_table(&state.pool, "roles", mill_id).await?,
        users: count_table(&state.pool, "users", mill_id).await?,
        audit_logs: count_table(&state.pool, "audit_logs", mill_id).await?,
    };

    let totals_rows = sqlx::query(
        "SELECT transaction_type,
                COUNT(*) AS cnt,
                COALESCE(SUM(net_amount), 0)::FLOAT8 AS amt
         FROM weigh_tickets
         WHERE mill_id = $1 AND deleted_at IS NULL AND status = 'completed'
         GROUP BY transaction_type",
    )
    .bind(mill_id)
    .fetch_all(&state.pool)
    .await?;

    let mut buy_count = 0i64;
    let mut buy_net_amount = 0.0f64;
    let mut sell_count = 0i64;
    let mut sell_net_amount = 0.0f64;
    for r in totals_rows {
        let tx_type: String = r.get("transaction_type");
        if tx_type == "buy" {
            buy_count = r.get("cnt");
            buy_net_amount = r.get("amt");
        } else if tx_type == "sell" {
            sell_count = r.get("cnt");
            sell_net_amount = r.get("amt");
        }
    }

    let stock_rows = sqlx::query(
        "SELECT COALESCE(w.id::TEXT, '') AS warehouse_uuid,
                COALESCE(w.code, '') AS warehouse_code,
                COALESCE(w.name, MAX(sm.warehouse_name_snapshot)) AS warehouse_name,
                COALESCE(SUM(sm.quantity_kg), 0)::FLOAT8 AS total_kg
         FROM stock_movements sm
         LEFT JOIN warehouses w ON w.id = sm.warehouse_id
         WHERE sm.mill_id = $1
         GROUP BY w.id, w.code, w.name
         ORDER BY warehouse_code ASC, warehouse_name ASC",
    )
    .bind(mill_id)
    .fetch_all(&state.pool)
    .await?;

    let warehouses_stock = stock_rows
        .into_iter()
        .map(|r| WarehouseStockParity {
            warehouse_uuid: r.get("warehouse_uuid"),
            warehouse_code: r.get("warehouse_code"),
            warehouse_name: r.get("warehouse_name"),
            total_kg: r.get("total_kg"),
        })
        .collect();

    let latest_seq = get_latest_seq(&state.pool, mill_id).await?;

    Ok(Json(MigrationParitySnapshot {
        counts,
        buy_count,
        buy_net_amount,
        sell_count,
        sell_net_amount,
        warehouses_stock,
        latest_seq,
    }))
}
