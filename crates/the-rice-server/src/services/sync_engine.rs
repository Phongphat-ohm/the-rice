use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{PgPool, Postgres, Row, Transaction};
use the_rice_core::sync_rules::{
    evaluate_append_only, evaluate_lww_conflict, evaluate_ticket_sync_conflict, ConflictDecision,
    PaymentStatus, TicketStatus, TicketSyncSnapshot,
};
use uuid::Uuid;

use crate::error::{ServerError, ServerResult};

// ---------------------------------------------------------------------------
// Sync Wire DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushRequest {
    pub device_id: String,
    pub events: Vec<PushEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushEvent {
    pub event_id: Uuid,
    pub entity_table: String,
    pub entity_uuid: Uuid,
    pub operation: String, // "insert" | "update" | "delete"
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushResponse {
    pub latest_seq: i64,
    pub applied_count: usize,
    pub results: Vec<PushEventResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PushEventResult {
    Applied {
        event_id: Uuid,
        seq: i64,
    },
    Duplicate {
        event_id: Uuid,
        seq: Option<i64>,
    },
    Conflict {
        event_id: Uuid,
        conflict_id: Uuid,
        reason: String,
    },
    Rejected {
        event_id: Uuid,
        reason: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullEvent {
    pub seq: i64,
    pub event_id: Uuid,
    pub entity_table: String,
    pub entity_uuid: Uuid,
    pub operation: String,
    pub payload: Value,
    pub origin_device_id: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullResponse {
    pub events: Vec<PullEvent>,
    pub next_cursor: i64,
    pub has_more: bool,
    pub latest_seq: i64,
}

// ---------------------------------------------------------------------------
// Public Sync Engine Entrypoints
// ---------------------------------------------------------------------------

pub async fn process_push_batch(
    pool: &PgPool,
    mill_id: Uuid,
    device_id: &str,
    events: Vec<PushEvent>,
) -> ServerResult<PushResponse> {
    if events.len() > 500 {
        return Err(ServerError::BadRequest(
            "ส่งข้อมูล Sync ได้สูงสุด 500 รายการต่อครั้ง".into(),
        ));
    }

    let mut results = Vec::with_capacity(events.len());
    let mut applied_count = 0usize;
    let mut max_seq: i64 = 0;

    for ev in events {
        if !matches!(ev.operation.as_str(), "insert" | "update" | "delete") {
            results.push(PushEventResult::Rejected {
                event_id: ev.event_id,
                reason: format!("operation ไม่ถูกต้อง: {}", ev.operation),
            });
            continue;
        }

        let res = process_single_event(pool, mill_id, device_id, &ev).await?;
        match &res {
            PushEventResult::Applied { seq, .. } => {
                applied_count += 1;
                if *seq > max_seq {
                    max_seq = *seq;
                }
            }
            PushEventResult::Duplicate { seq: Some(s), .. } => {
                if *s > max_seq {
                    max_seq = *s;
                }
            }
            _ => {}
        }
        results.push(res);
    }

    let latest_seq = if max_seq > 0 {
        max_seq
    } else {
        get_latest_seq(pool, mill_id).await?
    };

    Ok(PushResponse {
        latest_seq,
        applied_count,
        results,
    })
}

pub async fn pull_events(
    pool: &PgPool,
    mill_id: Uuid,
    cursor: i64,
    limit: i64,
    device_id: Option<&str>,
) -> ServerResult<PullResponse> {
    let safe_limit = limit.clamp(1, 1000);
    let fetch_limit = safe_limit + 1;

    let rows = sqlx::query(
        "SELECT seq, event_id, entity_table, entity_uuid, operation, payload, origin_device_id, created_at
         FROM sync_events
         WHERE mill_id = $1 AND seq > $2
         ORDER BY seq ASC
         LIMIT $3",
    )
    .bind(mill_id)
    .bind(cursor)
    .bind(fetch_limit)
    .fetch_all(pool)
    .await?;

    let has_more = rows.len() as i64 > safe_limit;
    let events: Vec<PullEvent> = rows
        .into_iter()
        .take(safe_limit as usize)
        .map(|r| PullEvent {
            seq: r.get("seq"),
            event_id: r.get("event_id"),
            entity_table: r.get("entity_table"),
            entity_uuid: r.get("entity_uuid"),
            operation: r.get("operation"),
            payload: r.get("payload"),
            origin_device_id: r.get("origin_device_id"),
            created_at: r.get("created_at"),
        })
        .collect();

    let next_cursor = events.last().map(|e| e.seq).unwrap_or(cursor);
    let latest_seq = get_latest_seq(pool, mill_id).await?;

    if let Some(dev) = device_id.filter(|d| !d.trim().is_empty()) {
        let _ = sqlx::query(
            "UPDATE devices SET last_pulled_cursor = GREATEST(last_pulled_cursor, $3), updated_at = now()
             WHERE mill_id = $1 AND device_id = $2",
        )
        .bind(mill_id)
        .bind(dev)
        .bind(next_cursor)
        .execute(pool)
        .await;
    }

    Ok(PullResponse {
        events,
        next_cursor,
        has_more,
        latest_seq,
    })
}

pub async fn get_latest_seq(pool: &PgPool, mill_id: Uuid) -> ServerResult<i64> {
    let seq: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(seq), 0) FROM sync_events WHERE mill_id = $1",
    )
    .bind(mill_id)
    .fetch_one(pool)
    .await?;
    Ok(seq)
}

pub async fn append_sync_event(
    tx: &mut Transaction<'_, Postgres>,
    event_id: Uuid,
    mill_id: Uuid,
    entity_table: &str,
    entity_uuid: Uuid,
    operation: &str,
    payload: &Value,
    origin_device_id: &str,
) -> ServerResult<i64> {
    let seq: i64 = sqlx::query_scalar(
        "INSERT INTO sync_events (event_id, mill_id, entity_table, entity_uuid, operation, payload, origin_device_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING seq",
    )
    .bind(event_id)
    .bind(mill_id)
    .bind(entity_table)
    .bind(entity_uuid)
    .bind(operation)
    .bind(payload)
    .bind(origin_device_id)
    .fetch_one(&mut **tx)
    .await?;
    Ok(seq)
}

// ---------------------------------------------------------------------------
// Per-Event Transaction Processor
// ---------------------------------------------------------------------------

async fn process_single_event(
    pool: &PgPool,
    mill_id: Uuid,
    device_id: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let mut tx = pool.begin().await?;

    // 1. Idempotency check by event_id
    let existing_seq: Option<i64> = sqlx::query_scalar(
        "SELECT seq FROM sync_events WHERE event_id = $1 AND mill_id = $2",
    )
    .bind(ev.event_id)
    .bind(mill_id)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some(seq) = existing_seq {
        tx.commit().await?;
        return Ok(PushEventResult::Duplicate {
            event_id: ev.event_id,
            seq: Some(seq),
        });
    }

    let origin = str_field(&ev.payload, "origin_device_id")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| device_id.to_string());

    let result = match ev.entity_table.as_str() {
        // Append-Only Ledger tables
        "stock_movements" => apply_stock_movement(&mut tx, mill_id, &origin, ev).await?,
        "audit_logs" => apply_audit_log(&mut tx, mill_id, &origin, ev).await?,
        "milling_revisions" => apply_milling_revision(&mut tx, mill_id, &origin, ev).await?,

        // State Machine + Conflict Queue tables
        "weigh_tickets" => apply_weigh_ticket(&mut tx, mill_id, &origin, ev).await?,
        "milling_batches" => apply_milling_batch(&mut tx, mill_id, &origin, ev).await?,

        // Master Data LWW tables
        "companies" => apply_company(&mut tx, mill_id, &origin, ev).await?,
        "warehouses" => apply_warehouse(&mut tx, mill_id, &origin, ev).await?,
        "products" => apply_product(&mut tx, mill_id, &origin, ev).await?,
        "roles" => apply_role(&mut tx, mill_id, &origin, ev).await?,
        "users" => apply_user(&mut tx, mill_id, &origin, ev).await?,
        "app_settings" => apply_app_settings(&mut tx, mill_id, &origin, ev).await?,

        other => PushEventResult::Rejected {
            event_id: ev.event_id,
            reason: format!("ไม่รองรับตาราง '{other}' ในการ Sync"),
        },
    };

    tx.commit().await?;
    Ok(result)
}

// ---------------------------------------------------------------------------
// 1. Append-Only Handlers
// ---------------------------------------------------------------------------

async fn apply_stock_movement(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM stock_movements WHERE id = $1 AND mill_id = $2)",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .fetch_one(&mut **tx)
    .await?;

    if matches!(evaluate_append_only(exists), ConflictDecision::IgnoreDuplicate) {
        return Ok(PushEventResult::Duplicate {
            event_id: ev.event_id,
            seq: None,
        });
    }

    let p = &ev.payload;
    let warehouse_id = resolve_existing_fk(tx, "warehouses", mill_id, opt_uuid(p, "warehouse_id")?).await?;
    let warehouse_name = req_str(p, "warehouse_name_snapshot")?;
    let product_id = resolve_existing_fk(tx, "products", mill_id, opt_uuid(p, "product_id")?).await?;
    let product_name = req_str(p, "product_name_snapshot")?;
    let product_category = str_field(p, "product_category_snapshot").unwrap_or_else(|| "paddy".into());
    let movement_type = req_str(p, "movement_type")?;
    let quantity_kg = f64_field(p, "quantity_kg").unwrap_or(0.0);
    let reference_no = str_field(p, "reference_no").unwrap_or_default();
    let note = str_field(p, "note").unwrap_or_default();
    let created_by = str_field(p, "created_by").unwrap_or_else(|| "sync".into());
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO stock_movements (
            id, mill_id, warehouse_id, warehouse_name_snapshot, product_id,
            product_name_snapshot, product_category_snapshot, movement_type,
            quantity_kg, reference_no, note, created_by, origin_device_id, created_at, synced_at
         ) VALUES (
            $1, $2, $3, $4, $5, $6, $7, $8,
            $9::FLOAT8::NUMERIC, $10, $11, $12, $13, $14, now()
         ) ON CONFLICT (id) DO NOTHING",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(warehouse_id)
    .bind(&warehouse_name)
    .bind(product_id)
    .bind(&product_name)
    .bind(&product_category)
    .bind(&movement_type)
    .bind(quantity_kg)
    .bind(&reference_no)
    .bind(&note)
    .bind(&created_by)
    .bind(origin)
    .bind(created_at)
    .execute(&mut **tx)
    .await?;

    let seq = append_sync_event(
        tx,
        ev.event_id,
        mill_id,
        "stock_movements",
        ev.entity_uuid,
        "insert",
        p,
        origin,
    )
    .await?;

    Ok(PushEventResult::Applied {
        event_id: ev.event_id,
        seq,
    })
}

async fn apply_audit_log(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM audit_logs WHERE id = $1 AND mill_id = $2)",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .fetch_one(&mut **tx)
    .await?;

    if matches!(evaluate_append_only(exists), ConflictDecision::IgnoreDuplicate) {
        return Ok(PushEventResult::Duplicate {
            event_id: ev.event_id,
            seq: None,
        });
    }

    let p = &ev.payload;
    let user_id = resolve_existing_fk(tx, "users", mill_id, opt_uuid(p, "user_id")?).await?;
    let username = str_field(p, "username").unwrap_or_else(|| "system".into());
    let action = req_str(p, "action")?;
    let entity_type = req_str(p, "entity_type")?;
    let entity_id = str_field(p, "entity_id").unwrap_or_default();
    let before_json = p.get("before_json").filter(|v| !v.is_null()).cloned();
    let after_json = p.get("after_json").filter(|v| !v.is_null()).cloned();
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO audit_logs (
            id, mill_id, user_id, username, action, entity_type, entity_id,
            before_json, after_json, origin_device_id, created_at
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(user_id)
    .bind(&username)
    .bind(&action)
    .bind(&entity_type)
    .bind(&entity_id)
    .bind(before_json)
    .bind(after_json)
    .bind(origin)
    .bind(created_at)
    .execute(&mut **tx)
    .await?;

    let seq = append_sync_event(
        tx,
        ev.event_id,
        mill_id,
        "audit_logs",
        ev.entity_uuid,
        "insert",
        p,
        origin,
    )
    .await?;

    Ok(PushEventResult::Applied {
        event_id: ev.event_id,
        seq,
    })
}

async fn apply_milling_revision(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM milling_revisions WHERE id = $1 AND mill_id = $2)",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .fetch_one(&mut **tx)
    .await?;

    if matches!(evaluate_append_only(exists), ConflictDecision::IgnoreDuplicate) {
        return Ok(PushEventResult::Duplicate {
            event_id: ev.event_id,
            seq: None,
        });
    }

    let p = &ev.payload;
    let batch_id = opt_uuid(p, "batch_id")?
        .ok_or_else(|| ServerError::BadRequest("milling_revisions ต้องระบุ batch_id".into()))?;
    let revision_no = i64_field(p, "revision_no").unwrap_or(1) as i32;
    let reason = str_field(p, "reason").unwrap_or_default();
    let summary_note = str_field(p, "summary_note").unwrap_or_default();
    let before_json = p.get("before_json").cloned().unwrap_or_else(|| json!({}));
    let after_json = p.get("after_json").cloned().unwrap_or_else(|| json!({}));
    let edited_by = str_field(p, "edited_by").unwrap_or_else(|| "sync".into());
    let edited_at = opt_ts(p, "edited_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO milling_revisions (
            id, mill_id, batch_id, revision_no, reason, summary_note,
            before_json, after_json, edited_by, edited_at, origin_device_id
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(batch_id)
    .bind(revision_no)
    .bind(&reason)
    .bind(&summary_note)
    .bind(before_json)
    .bind(after_json)
    .bind(&edited_by)
    .bind(edited_at)
    .bind(origin)
    .execute(&mut **tx)
    .await?;

    let seq = append_sync_event(
        tx,
        ev.event_id,
        mill_id,
        "milling_revisions",
        ev.entity_uuid,
        "insert",
        p,
        origin,
    )
    .await?;

    Ok(PushEventResult::Applied {
        event_id: ev.event_id,
        seq,
    })
}

// ---------------------------------------------------------------------------
// 2. State Machine + Conflict Queue Handlers
// ---------------------------------------------------------------------------

async fn apply_weigh_ticket(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let p = &ev.payload;
    let incoming_status = TicketStatus::from_str(&req_str(p, "status")?)?;
    let incoming_payment = PaymentStatus::from_str(
        &str_field(p, "payment_status").unwrap_or_else(|| "unpaid".into()),
    )?;
    let incoming_version = i64_field(p, "version").unwrap_or(1);
    let incoming_net_weight = f64_field(p, "net_weight").unwrap_or(0.0);
    let incoming_net_amount = f64_field(p, "net_amount").unwrap_or(0.0);

    let existing = sqlx::query(
        "SELECT status, payment_status, version,
                net_weight::FLOAT8 AS net_weight,
                net_amount::FLOAT8 AS net_amount,
                origin_device_id,
                row_to_json(weigh_tickets.*) AS snapshot_json
         FROM weigh_tickets
         WHERE id = $1 AND mill_id = $2
         FOR UPDATE",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .fetch_optional(&mut **tx)
    .await?;

    if let Some(row) = existing {
        let local_status_str: String = row.get("status");
        let local_payment_str: String = row.get("payment_status");
        let local_version: i32 = row.get("version");
        let local_net_weight: f64 = row.get("net_weight");
        let local_net_amount: f64 = row.get("net_amount");
        let local_origin: String = row.get("origin_device_id");
        let local_json: Value = row.get("snapshot_json");

        let local_snap = TicketSyncSnapshot {
            status: TicketStatus::from_str(&local_status_str)?,
            payment_status: PaymentStatus::from_str(&local_payment_str)?,
            version: local_version as i64,
            net_weight: local_net_weight,
            net_amount: local_net_amount,
            origin_device_id: local_origin,
        };
        let incoming_snap = TicketSyncSnapshot {
            status: incoming_status,
            payment_status: incoming_payment,
            version: incoming_version,
            net_weight: incoming_net_weight,
            net_amount: incoming_net_amount,
            origin_device_id: origin.to_string(),
        };

        match evaluate_ticket_sync_conflict(&local_snap, &incoming_snap) {
            ConflictDecision::IgnoreDuplicate => {
                return Ok(PushEventResult::Duplicate {
                    event_id: ev.event_id,
                    seq: None,
                });
            }
            ConflictDecision::Conflict { reason } => {
                let conflict_id = record_conflict(
                    tx,
                    ev.event_id,
                    mill_id,
                    "weigh_tickets",
                    ev.entity_uuid,
                    &local_json,
                    p,
                    &reason,
                )
                .await?;
                return Ok(PushEventResult::Conflict {
                    event_id: ev.event_id,
                    conflict_id,
                    reason,
                });
            }
            ConflictDecision::Apply => {
                upsert_weigh_ticket_row(tx, mill_id, ev.entity_uuid, origin, p).await?;
                let seq = append_sync_event(
                    tx,
                    ev.event_id,
                    mill_id,
                    "weigh_tickets",
                    ev.entity_uuid,
                    &ev.operation,
                    p,
                    origin,
                )
                .await?;
                return Ok(PushEventResult::Applied {
                    event_id: ev.event_id,
                    seq,
                });
            }
        }
    }

    // New ticket
    upsert_weigh_ticket_row(tx, mill_id, ev.entity_uuid, origin, p).await?;
    let seq = append_sync_event(
        tx,
        ev.event_id,
        mill_id,
        "weigh_tickets",
        ev.entity_uuid,
        "insert",
        p,
        origin,
    )
    .await?;

    Ok(PushEventResult::Applied {
        event_id: ev.event_id,
        seq,
    })
}

pub async fn upsert_weigh_ticket_row(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    ticket_id: Uuid,
    origin: &str,
    p: &Value,
) -> ServerResult<()> {
    let ticket_no = req_str(p, "ticket_no")?;
    let queue_code = str_field(p, "queue_code").unwrap_or_default();
    let transaction_type = req_str(p, "transaction_type")?;
    let status = req_str(p, "status")?;
    let license_plate = req_str(p, "license_plate")?;
    let company_id = resolve_existing_fk(tx, "companies", mill_id, opt_uuid(p, "company_id")?).await?;
    let company_name = req_str(p, "company_name_snapshot")?;
    let product_id = resolve_existing_fk(tx, "products", mill_id, opt_uuid(p, "product_id")?).await?;
    let product_name = req_str(p, "product_name_snapshot")?;
    let product_cat = str_field(p, "product_category_snapshot").unwrap_or_else(|| "paddy".into());
    let warehouse_id = resolve_existing_fk(tx, "warehouses", mill_id, opt_uuid(p, "warehouse_id")?).await?;
    let warehouse_name = str_field(p, "warehouse_name_snapshot").unwrap_or_default();
    let time_in = opt_ts(p, "time_in")?.unwrap_or_else(Utc::now);
    let time_out = opt_ts(p, "time_out")?;
    let weight_deduct_value = f64_field(p, "weight_deduct_value").unwrap_or(0.0);
    let weight_deduct_mode = str_field(p, "weight_deduct_mode").unwrap_or_else(|| "percent".into());
    let unit_price = f64_field(p, "unit_price").unwrap_or(0.0);
    let price_unit = str_field(p, "price_unit").unwrap_or_else(|| "kg".into());
    let money_deduct_value = f64_field(p, "money_deduct_value").unwrap_or(0.0);
    let money_deduct_mode = str_field(p, "money_deduct_mode").unwrap_or_else(|| "flat".into());
    let weight_in = f64_field(p, "weight_in").unwrap_or(0.0);
    let weight_out = f64_field(p, "weight_out").unwrap_or(0.0);
    let net_weight = f64_field(p, "net_weight").unwrap_or(0.0);
    let weight_deduct_amount = f64_field(p, "weight_deduct_amount").unwrap_or(0.0);
    let remaining_weight = f64_field(p, "remaining_weight").unwrap_or(0.0);
    let gross_amount = f64_field(p, "gross_amount").unwrap_or(0.0);
    let money_deduct_amount = f64_field(p, "money_deduct_amount").unwrap_or(0.0);
    let net_amount = f64_field(p, "net_amount").unwrap_or(0.0);
    let remarks = str_field(p, "remarks").unwrap_or_default();
    let payment_status = str_field(p, "payment_status").unwrap_or_else(|| "unpaid".into());
    let payment_method = str_field(p, "payment_method").unwrap_or_default();
    let payment_reference = str_field(p, "payment_reference").unwrap_or_default();
    let paid_at = opt_ts(p, "paid_at")?;
    let paid_by = str_field(p, "paid_by");
    let void_reason = str_field(p, "void_reason");
    let voided_by = str_field(p, "voided_by");
    let voided_at = opt_ts(p, "voided_at")?;
    let created_by = str_field(p, "created_by").unwrap_or_else(|| "sync".into());
    let version = i64_field(p, "version").unwrap_or(1) as i32;
    let updated_at = opt_ts(p, "updated_at")?.unwrap_or_else(Utc::now);
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO weigh_tickets (
            id, mill_id, ticket_no, queue_code, transaction_type, status, license_plate,
            company_id, company_name_snapshot, product_id, product_name_snapshot, product_category_snapshot,
            warehouse_id, warehouse_name_snapshot, time_in, time_out,
            weight_deduct_value, weight_deduct_mode, unit_price, price_unit,
            money_deduct_value, money_deduct_mode,
            weight_in, weight_out, net_weight, weight_deduct_amount, remaining_weight,
            gross_amount, money_deduct_amount, net_amount, remarks,
            payment_status, payment_method, payment_reference, paid_at, paid_by,
            void_reason, voided_by, voided_at, created_by,
            version, updated_at, synced_at, origin_device_id, created_at
         ) VALUES (
            $1, $2, $3, $4, $5, $6, $7,
            $8, $9, $10, $11, $12,
            $13, $14, $15, $16,
            $17::FLOAT8::NUMERIC, $18, $19::FLOAT8::NUMERIC, $20,
            $21::FLOAT8::NUMERIC, $22,
            $23::FLOAT8::NUMERIC, $24::FLOAT8::NUMERIC, $25::FLOAT8::NUMERIC, $26::FLOAT8::NUMERIC, $27::FLOAT8::NUMERIC,
            $28::FLOAT8::NUMERIC, $29::FLOAT8::NUMERIC, $30::FLOAT8::NUMERIC, $31,
            $32, $33, $34, $35, $36,
            $37, $38, $39, $40,
            $41, $42, now(), $43, $44
         )
         ON CONFLICT (id) DO UPDATE SET
            queue_code = EXCLUDED.queue_code,
            status = EXCLUDED.status,
            license_plate = EXCLUDED.license_plate,
            company_id = EXCLUDED.company_id,
            company_name_snapshot = EXCLUDED.company_name_snapshot,
            product_id = EXCLUDED.product_id,
            product_name_snapshot = EXCLUDED.product_name_snapshot,
            product_category_snapshot = EXCLUDED.product_category_snapshot,
            warehouse_id = EXCLUDED.warehouse_id,
            warehouse_name_snapshot = EXCLUDED.warehouse_name_snapshot,
            time_out = EXCLUDED.time_out,
            weight_deduct_value = EXCLUDED.weight_deduct_value,
            weight_deduct_mode = EXCLUDED.weight_deduct_mode,
            unit_price = EXCLUDED.unit_price,
            price_unit = EXCLUDED.price_unit,
            money_deduct_value = EXCLUDED.money_deduct_value,
            money_deduct_mode = EXCLUDED.money_deduct_mode,
            weight_in = EXCLUDED.weight_in,
            weight_out = EXCLUDED.weight_out,
            net_weight = EXCLUDED.net_weight,
            weight_deduct_amount = EXCLUDED.weight_deduct_amount,
            remaining_weight = EXCLUDED.remaining_weight,
            gross_amount = EXCLUDED.gross_amount,
            money_deduct_amount = EXCLUDED.money_deduct_amount,
            net_amount = EXCLUDED.net_amount,
            remarks = EXCLUDED.remarks,
            payment_status = EXCLUDED.payment_status,
            payment_method = EXCLUDED.payment_method,
            payment_reference = EXCLUDED.payment_reference,
            paid_at = EXCLUDED.paid_at,
            paid_by = EXCLUDED.paid_by,
            void_reason = EXCLUDED.void_reason,
            voided_by = EXCLUDED.voided_by,
            voided_at = EXCLUDED.voided_at,
            version = GREATEST(weigh_tickets.version, EXCLUDED.version),
            updated_at = EXCLUDED.updated_at,
            synced_at = now(),
            origin_device_id = EXCLUDED.origin_device_id",
    )
    .bind(ticket_id)
    .bind(mill_id)
    .bind(&ticket_no)
    .bind(&queue_code)
    .bind(&transaction_type)
    .bind(&status)
    .bind(&license_plate)
    .bind(company_id)
    .bind(&company_name)
    .bind(product_id)
    .bind(&product_name)
    .bind(&product_cat)
    .bind(warehouse_id)
    .bind(&warehouse_name)
    .bind(time_in)
    .bind(time_out)
    .bind(weight_deduct_value)
    .bind(&weight_deduct_mode)
    .bind(unit_price)
    .bind(&price_unit)
    .bind(money_deduct_value)
    .bind(&money_deduct_mode)
    .bind(weight_in)
    .bind(weight_out)
    .bind(net_weight)
    .bind(weight_deduct_amount)
    .bind(remaining_weight)
    .bind(gross_amount)
    .bind(money_deduct_amount)
    .bind(net_amount)
    .bind(&remarks)
    .bind(&payment_status)
    .bind(&payment_method)
    .bind(&payment_reference)
    .bind(paid_at)
    .bind(paid_by)
    .bind(void_reason)
    .bind(voided_by)
    .bind(voided_at)
    .bind(&created_by)
    .bind(version)
    .bind(updated_at)
    .bind(origin)
    .bind(created_at)
    .execute(&mut **tx)
    .await?;

    Ok(())
}

async fn apply_milling_batch(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let p = &ev.payload;
    let incoming_status = req_str(p, "status")?;
    let incoming_version = i64_field(p, "version").unwrap_or(1) as i32;
    let incoming_output_kg = f64_field(p, "total_output_kg").unwrap_or(0.0);

    let existing = sqlx::query(
        "SELECT status, version, total_output_kg::FLOAT8 AS total_output_kg,
                row_to_json(milling_batches.*) AS snapshot_json
         FROM milling_batches
         WHERE id = $1 AND mill_id = $2
         FOR UPDATE",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .fetch_optional(&mut **tx)
    .await?;

    if let Some(row) = existing {
        let local_status: String = row.get("status");
        let local_version: i32 = row.get("version");
        let local_output_kg: f64 = row.get("total_output_kg");
        let local_json: Value = row.get("snapshot_json");

        if local_status == incoming_status
            && incoming_version <= local_version
            && (local_output_kg - incoming_output_kg).abs() < 1e-6
        {
            return Ok(PushEventResult::Duplicate {
                event_id: ev.event_id,
                seq: None,
            });
        }

        // Concurrent divergent completion or void conflict
        let divergent_complete = local_status == "completed"
            && incoming_status == "completed"
            && incoming_version <= local_version
            && (local_output_kg - incoming_output_kg).abs() >= 1e-6;
        let void_conflict = local_status == "voided" && incoming_status != "voided";

        if divergent_complete {
            let reason = "รอบสีข้าวเดียวกันถูกปิดพร้อมกันจากหลายเครื่องด้วยผลผลิตที่ต่างกัน".to_string();
            let conflict_id = record_conflict(
                tx,
                ev.event_id,
                mill_id,
                "milling_batches",
                ev.entity_uuid,
                &local_json,
                p,
                &reason,
            )
            .await?;
            return Ok(PushEventResult::Conflict {
                event_id: ev.event_id,
                conflict_id,
                reason,
            });
        }
        if void_conflict {
            return Ok(PushEventResult::Duplicate {
                event_id: ev.event_id,
                seq: None,
            });
        }
    }

    let batch_no = req_str(p, "batch_no")?;
    let started_at = opt_ts(p, "started_at")?.unwrap_or_else(Utc::now);
    let completed_at = opt_ts(p, "completed_at")?;
    let total_input_kg = f64_field(p, "total_input_kg").unwrap_or(0.0);
    let milled_rice_kg = f64_field(p, "milled_rice_kg").unwrap_or(0.0);
    let loss_kg = f64_field(p, "loss_kg").unwrap_or(0.0);
    let loss_percent = f64_field(p, "loss_percent").unwrap_or(0.0);
    let yield_percent = f64_field(p, "yield_percent").unwrap_or(0.0);
    let milled_rice_percent = f64_field(p, "milled_rice_percent").unwrap_or(0.0);
    let remarks = str_field(p, "remarks").unwrap_or_default();
    let void_reason = str_field(p, "void_reason");
    let voided_by = str_field(p, "voided_by");
    let voided_at = opt_ts(p, "voided_at")?;
    let created_by = str_field(p, "created_by").unwrap_or_else(|| "sync".into());
    let updated_at = opt_ts(p, "updated_at")?.unwrap_or_else(Utc::now);
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO milling_batches (
            id, mill_id, batch_no, status, started_at, completed_at,
            total_input_kg, total_output_kg, milled_rice_kg, loss_kg,
            loss_percent, yield_percent, milled_rice_percent, remarks,
            void_reason, voided_by, voided_at, created_by,
            version, updated_at, synced_at, origin_device_id, created_at
         ) VALUES (
            $1, $2, $3, $4, $5, $6,
            $7::FLOAT8::NUMERIC, $8::FLOAT8::NUMERIC, $9::FLOAT8::NUMERIC, $10::FLOAT8::NUMERIC,
            $11::FLOAT8::NUMERIC, $12::FLOAT8::NUMERIC, $13::FLOAT8::NUMERIC, $14,
            $15, $16, $17, $18,
            $19, $20, now(), $21, $22
         )
         ON CONFLICT (id) DO UPDATE SET
            status = EXCLUDED.status,
            completed_at = EXCLUDED.completed_at,
            total_input_kg = EXCLUDED.total_input_kg,
            total_output_kg = EXCLUDED.total_output_kg,
            milled_rice_kg = EXCLUDED.milled_rice_kg,
            loss_kg = EXCLUDED.loss_kg,
            loss_percent = EXCLUDED.loss_percent,
            yield_percent = EXCLUDED.yield_percent,
            milled_rice_percent = EXCLUDED.milled_rice_percent,
            remarks = EXCLUDED.remarks,
            void_reason = EXCLUDED.void_reason,
            voided_by = EXCLUDED.voided_by,
            voided_at = EXCLUDED.voided_at,
            version = GREATEST(milling_batches.version, EXCLUDED.version),
            updated_at = EXCLUDED.updated_at,
            synced_at = now(),
            origin_device_id = EXCLUDED.origin_device_id",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(&batch_no)
    .bind(&incoming_status)
    .bind(started_at)
    .bind(completed_at)
    .bind(total_input_kg)
    .bind(incoming_output_kg)
    .bind(milled_rice_kg)
    .bind(loss_kg)
    .bind(loss_percent)
    .bind(yield_percent)
    .bind(milled_rice_percent)
    .bind(&remarks)
    .bind(void_reason)
    .bind(voided_by)
    .bind(voided_at)
    .bind(&created_by)
    .bind(incoming_version)
    .bind(updated_at)
    .bind(origin)
    .bind(created_at)
    .execute(&mut **tx)
    .await?;

    let seq = append_sync_event(
        tx,
        ev.event_id,
        mill_id,
        "milling_batches",
        ev.entity_uuid,
        &ev.operation,
        p,
        origin,
    )
    .await?;

    Ok(PushEventResult::Applied {
        event_id: ev.event_id,
        seq,
    })
}

// ---------------------------------------------------------------------------
// 3. Last-Write-Wins (LWW) Master Data Handlers
// ---------------------------------------------------------------------------

async fn check_lww(
    tx: &mut Transaction<'_, Postgres>,
    table: &str,
    mill_id: Uuid,
    entity_uuid: Uuid,
    incoming_updated_at: DateTime<Utc>,
    incoming_origin: &str,
) -> ServerResult<bool> {
    let sql = format!(
        "SELECT updated_at, origin_device_id FROM {table} WHERE id = $1 AND mill_id = $2 FOR UPDATE"
    );
    let existing = sqlx::query(&sql)
        .bind(entity_uuid)
        .bind(mill_id)
        .fetch_optional(&mut **tx)
        .await?;

    if let Some(row) = existing {
        let local_ts: DateTime<Utc> = row.get("updated_at");
        let local_origin: String = row.get("origin_device_id");
        let decision = evaluate_lww_conflict(
            &local_ts.to_rfc3339(),
            &local_origin,
            &incoming_updated_at.to_rfc3339(),
            incoming_origin,
        );
        return Ok(matches!(decision, ConflictDecision::Apply));
    }
    Ok(true)
}

async fn apply_company(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let p = &ev.payload;
    let updated_at = opt_ts(p, "updated_at")?.unwrap_or_else(Utc::now);
    if !check_lww(tx, "companies", mill_id, ev.entity_uuid, updated_at, origin).await? {
        return Ok(PushEventResult::Duplicate {
            event_id: ev.event_id,
            seq: None,
        });
    }

    let code = req_str(p, "code")?.to_uppercase();
    let name = req_str(p, "name")?;
    let phone = str_field(p, "phone").unwrap_or_default();
    let address = str_field(p, "address").unwrap_or_default();
    let tax_id = str_field(p, "tax_id").unwrap_or_default();
    let company_type = str_field(p, "company_type").unwrap_or_else(|| "both".into());
    let is_active = bool_field(p, "is_active").unwrap_or(true);
    let version = i64_field(p, "version").unwrap_or(1) as i32;
    let deleted_at = opt_ts(p, "deleted_at")?;
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO companies (
            id, mill_id, code, name, phone, address, tax_id, company_type,
            is_active, version, updated_at, deleted_at, synced_at, origin_device_id, created_at
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, now(), $13, $14)
         ON CONFLICT (id) DO UPDATE SET
            code = EXCLUDED.code,
            name = EXCLUDED.name,
            phone = EXCLUDED.phone,
            address = EXCLUDED.address,
            tax_id = EXCLUDED.tax_id,
            company_type = EXCLUDED.company_type,
            is_active = EXCLUDED.is_active,
            version = GREATEST(companies.version, EXCLUDED.version),
            updated_at = EXCLUDED.updated_at,
            deleted_at = EXCLUDED.deleted_at,
            synced_at = now(),
            origin_device_id = EXCLUDED.origin_device_id",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(&code)
    .bind(&name)
    .bind(&phone)
    .bind(&address)
    .bind(&tax_id)
    .bind(&company_type)
    .bind(is_active)
    .bind(version)
    .bind(updated_at)
    .bind(deleted_at)
    .bind(origin)
    .bind(created_at)
    .execute(&mut **tx)
    .await?;

    let seq = append_sync_event(
        tx,
        ev.event_id,
        mill_id,
        "companies",
        ev.entity_uuid,
        &ev.operation,
        p,
        origin,
    )
    .await?;

    Ok(PushEventResult::Applied {
        event_id: ev.event_id,
        seq,
    })
}

async fn apply_warehouse(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let p = &ev.payload;
    let updated_at = opt_ts(p, "updated_at")?.unwrap_or_else(Utc::now);
    if !check_lww(tx, "warehouses", mill_id, ev.entity_uuid, updated_at, origin).await? {
        return Ok(PushEventResult::Duplicate {
            event_id: ev.event_id,
            seq: None,
        });
    }

    let code = req_str(p, "code")?.to_uppercase();
    let name = req_str(p, "name")?;
    let location = str_field(p, "location").unwrap_or_default();
    let capacity_tons = f64_field(p, "capacity_tons").unwrap_or(0.0);
    let is_active = bool_field(p, "is_active").unwrap_or(true);
    let version = i64_field(p, "version").unwrap_or(1) as i32;
    let deleted_at = opt_ts(p, "deleted_at")?;
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO warehouses (
            id, mill_id, code, name, location, capacity_tons,
            is_active, version, updated_at, deleted_at, synced_at, origin_device_id, created_at
         ) VALUES ($1, $2, $3, $4, $5, $6::FLOAT8::NUMERIC, $7, $8, $9, $10, now(), $11, $12)
         ON CONFLICT (id) DO UPDATE SET
            code = EXCLUDED.code,
            name = EXCLUDED.name,
            location = EXCLUDED.location,
            capacity_tons = EXCLUDED.capacity_tons,
            is_active = EXCLUDED.is_active,
            version = GREATEST(warehouses.version, EXCLUDED.version),
            updated_at = EXCLUDED.updated_at,
            deleted_at = EXCLUDED.deleted_at,
            synced_at = now(),
            origin_device_id = EXCLUDED.origin_device_id",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(&code)
    .bind(&name)
    .bind(&location)
    .bind(capacity_tons)
    .bind(is_active)
    .bind(version)
    .bind(updated_at)
    .bind(deleted_at)
    .bind(origin)
    .bind(created_at)
    .execute(&mut **tx)
    .await?;

    let seq = append_sync_event(
        tx,
        ev.event_id,
        mill_id,
        "warehouses",
        ev.entity_uuid,
        &ev.operation,
        p,
        origin,
    )
    .await?;

    Ok(PushEventResult::Applied {
        event_id: ev.event_id,
        seq,
    })
}

async fn apply_product(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let p = &ev.payload;
    let updated_at = opt_ts(p, "updated_at")?.unwrap_or_else(Utc::now);
    if !check_lww(tx, "products", mill_id, ev.entity_uuid, updated_at, origin).await? {
        return Ok(PushEventResult::Duplicate {
            event_id: ev.event_id,
            seq: None,
        });
    }

    let code = req_str(p, "code")?.to_uppercase();
    let name = req_str(p, "name")?;
    let category = str_field(p, "category").unwrap_or_else(|| "paddy".into());
    let default_price = f64_field(p, "default_price").unwrap_or(0.0);
    let default_price_unit = str_field(p, "default_price_unit").unwrap_or_else(|| "kg".into());
    let default_warehouse_id = resolve_existing_fk(tx, "warehouses", mill_id, opt_uuid(p, "default_warehouse_id")?).await?;
    let is_active = bool_field(p, "is_active").unwrap_or(true);
    let version = i64_field(p, "version").unwrap_or(1) as i32;
    let deleted_at = opt_ts(p, "deleted_at")?;
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO products (
            id, mill_id, code, name, category, default_price, default_price_unit,
            default_warehouse_id, is_active, version, updated_at, deleted_at, synced_at, origin_device_id, created_at
         ) VALUES ($1, $2, $3, $4, $5, $6::FLOAT8::NUMERIC, $7, $8, $9, $10, $11, $12, now(), $13, $14)
         ON CONFLICT (id) DO UPDATE SET
            code = EXCLUDED.code,
            name = EXCLUDED.name,
            category = EXCLUDED.category,
            default_price = EXCLUDED.default_price,
            default_price_unit = EXCLUDED.default_price_unit,
            default_warehouse_id = EXCLUDED.default_warehouse_id,
            is_active = EXCLUDED.is_active,
            version = GREATEST(products.version, EXCLUDED.version),
            updated_at = EXCLUDED.updated_at,
            deleted_at = EXCLUDED.deleted_at,
            synced_at = now(),
            origin_device_id = EXCLUDED.origin_device_id",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(&code)
    .bind(&name)
    .bind(&category)
    .bind(default_price)
    .bind(&default_price_unit)
    .bind(default_warehouse_id)
    .bind(is_active)
    .bind(version)
    .bind(updated_at)
    .bind(deleted_at)
    .bind(origin)
    .bind(created_at)
    .execute(&mut **tx)
    .await?;

    let seq = append_sync_event(
        tx,
        ev.event_id,
        mill_id,
        "products",
        ev.entity_uuid,
        &ev.operation,
        p,
        origin,
    )
    .await?;

    Ok(PushEventResult::Applied {
        event_id: ev.event_id,
        seq,
    })
}

async fn apply_role(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let p = &ev.payload;
    let updated_at = opt_ts(p, "updated_at")?.unwrap_or_else(Utc::now);
    if !check_lww(tx, "roles", mill_id, ev.entity_uuid, updated_at, origin).await? {
        return Ok(PushEventResult::Duplicate {
            event_id: ev.event_id,
            seq: None,
        });
    }

    let code = req_str(p, "code")?;
    let name = req_str(p, "name")?;
    let description = str_field(p, "description").unwrap_or_default();
    let is_system = bool_field(p, "is_system").unwrap_or(false);
    let is_super_admin = bool_field(p, "is_super_admin").unwrap_or(false);
    let version = i64_field(p, "version").unwrap_or(1) as i32;
    let deleted_at = opt_ts(p, "deleted_at")?;
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO roles (
            id, mill_id, code, name, description, is_system, is_super_admin,
            version, updated_at, deleted_at, synced_at, origin_device_id, created_at
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, now(), $11, $12)
         ON CONFLICT (id) DO UPDATE SET
            name = EXCLUDED.name,
            description = EXCLUDED.description,
            version = GREATEST(roles.version, EXCLUDED.version),
            updated_at = EXCLUDED.updated_at,
            deleted_at = EXCLUDED.deleted_at,
            synced_at = now(),
            origin_device_id = EXCLUDED.origin_device_id",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(&code)
    .bind(&name)
    .bind(&description)
    .bind(is_system)
    .bind(is_super_admin)
    .bind(version)
    .bind(updated_at)
    .bind(deleted_at)
    .bind(origin)
    .bind(created_at)
    .execute(&mut **tx)
    .await?;

    if let Some(perms) = p.get("permissions").and_then(|v| v.as_array()) {
        sqlx::query("DELETE FROM role_permissions WHERE role_id = $1")
            .bind(ev.entity_uuid)
            .execute(&mut **tx)
            .await?;
        for perm in perms.iter().filter_map(|v| v.as_str()) {
            sqlx::query(
                "INSERT INTO role_permissions (role_id, permission_key) VALUES ($1, $2) ON CONFLICT DO NOTHING",
            )
            .bind(ev.entity_uuid)
            .bind(perm)
            .execute(&mut **tx)
            .await?;
        }
    }

    let seq = append_sync_event(
        tx,
        ev.event_id,
        mill_id,
        "roles",
        ev.entity_uuid,
        &ev.operation,
        p,
        origin,
    )
    .await?;

    Ok(PushEventResult::Applied {
        event_id: ev.event_id,
        seq,
    })
}

async fn apply_user(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let p = &ev.payload;
    let updated_at = opt_ts(p, "updated_at")?.unwrap_or_else(Utc::now);
    if !check_lww(tx, "users", mill_id, ev.entity_uuid, updated_at, origin).await? {
        return Ok(PushEventResult::Duplicate {
            event_id: ev.event_id,
            seq: None,
        });
    }

    let username = req_str(p, "username")?.to_lowercase();
    let password_hash = req_str(p, "password_hash")?;
    let full_name = req_str(p, "full_name")?;
    let role = str_field(p, "role").unwrap_or_else(|| "operator".into());
    let role_id = resolve_existing_fk(tx, "roles", mill_id, opt_uuid(p, "role_id")?).await?;
    let is_active = bool_field(p, "is_active").unwrap_or(true);
    let must_change_password = bool_field(p, "must_change_password").unwrap_or(false);
    let version = i64_field(p, "version").unwrap_or(1) as i32;
    let deleted_at = opt_ts(p, "deleted_at")?;
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO users (
            id, mill_id, username, password_hash, full_name, role, role_id,
            is_active, must_change_password, version, updated_at, deleted_at, synced_at, origin_device_id, created_at
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, now(), $13, $14)
         ON CONFLICT (id) DO UPDATE SET
            password_hash = EXCLUDED.password_hash,
            full_name = EXCLUDED.full_name,
            role = EXCLUDED.role,
            role_id = EXCLUDED.role_id,
            is_active = EXCLUDED.is_active,
            must_change_password = EXCLUDED.must_change_password,
            version = GREATEST(users.version, EXCLUDED.version),
            updated_at = EXCLUDED.updated_at,
            deleted_at = EXCLUDED.deleted_at,
            synced_at = now(),
            origin_device_id = EXCLUDED.origin_device_id",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(&username)
    .bind(&password_hash)
    .bind(&full_name)
    .bind(&role)
    .bind(role_id)
    .bind(is_active)
    .bind(must_change_password)
    .bind(version)
    .bind(updated_at)
    .bind(deleted_at)
    .bind(origin)
    .bind(created_at)
    .execute(&mut **tx)
    .await?;

    let seq = append_sync_event(
        tx,
        ev.event_id,
        mill_id,
        "users",
        ev.entity_uuid,
        &ev.operation,
        p,
        origin,
    )
    .await?;

    Ok(PushEventResult::Applied {
        event_id: ev.event_id,
        seq,
    })
}

async fn apply_app_settings(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let p = &ev.payload;
    let updated_at = opt_ts(p, "updated_at")?.unwrap_or_else(Utc::now);

    let existing = sqlx::query(
        "SELECT id, updated_at, origin_device_id FROM app_settings WHERE mill_id = $1 FOR UPDATE",
    )
    .bind(mill_id)
    .fetch_optional(&mut **tx)
    .await?;

    if let Some(row) = existing {
        let local_ts: DateTime<Utc> = row.get("updated_at");
        let local_origin: String = row.get("origin_device_id");
        if !matches!(
            evaluate_lww_conflict(
                &local_ts.to_rfc3339(),
                &local_origin,
                &updated_at.to_rfc3339(),
                origin
            ),
            ConflictDecision::Apply
        ) {
            return Ok(PushEventResult::Duplicate {
                event_id: ev.event_id,
                seq: None,
            });
        }
    }

    sqlx::query(
        "INSERT INTO app_settings (
            id, mill_id, mill_name, mill_address, mill_phone, mill_tax_id,
            buy_prefix, sell_prefix, rounding_mode, default_paper_size, queue_slip_width,
            auto_open_queue_slip, sig_weigher_name, sig_payer_name, sig_receiver_name,
            allow_manual_signer_edit, version, updated_at, origin_device_id
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19)
         ON CONFLICT (mill_id) DO UPDATE SET
            mill_name = EXCLUDED.mill_name,
            mill_address = EXCLUDED.mill_address,
            mill_phone = EXCLUDED.mill_phone,
            mill_tax_id = EXCLUDED.mill_tax_id,
            buy_prefix = EXCLUDED.buy_prefix,
            sell_prefix = EXCLUDED.sell_prefix,
            rounding_mode = EXCLUDED.rounding_mode,
            default_paper_size = EXCLUDED.default_paper_size,
            queue_slip_width = EXCLUDED.queue_slip_width,
            auto_open_queue_slip = EXCLUDED.auto_open_queue_slip,
            sig_weigher_name = EXCLUDED.sig_weigher_name,
            sig_payer_name = EXCLUDED.sig_payer_name,
            sig_receiver_name = EXCLUDED.sig_receiver_name,
            allow_manual_signer_edit = EXCLUDED.allow_manual_signer_edit,
            version = GREATEST(app_settings.version, EXCLUDED.version),
            updated_at = EXCLUDED.updated_at,
            origin_device_id = EXCLUDED.origin_device_id",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(str_field(p, "mill_name").unwrap_or_default())
    .bind(str_field(p, "mill_address").unwrap_or_default())
    .bind(str_field(p, "mill_phone").unwrap_or_default())
    .bind(str_field(p, "mill_tax_id").unwrap_or_default())
    .bind(str_field(p, "buy_prefix").unwrap_or_else(|| "BUY".into()))
    .bind(str_field(p, "sell_prefix").unwrap_or_else(|| "SELL".into()))
    .bind(str_field(p, "rounding_mode").unwrap_or_else(|| "two_decimals".into()))
    .bind(str_field(p, "default_paper_size").unwrap_or_else(|| "a5_landscape".into()))
    .bind(str_field(p, "queue_slip_width").unwrap_or_else(|| "80mm".into()))
    .bind(bool_field(p, "auto_open_queue_slip").unwrap_or(false))
    .bind(str_field(p, "sig_weigher_name").unwrap_or_default())
    .bind(str_field(p, "sig_payer_name").unwrap_or_default())
    .bind(str_field(p, "sig_receiver_name").unwrap_or_default())
    .bind(bool_field(p, "allow_manual_signer_edit").unwrap_or(false))
    .bind(i64_field(p, "version").unwrap_or(1) as i32)
    .bind(updated_at)
    .bind(origin)
    .execute(&mut **tx)
    .await?;

    let seq = append_sync_event(
        tx,
        ev.event_id,
        mill_id,
        "app_settings",
        ev.entity_uuid,
        &ev.operation,
        p,
        origin,
    )
    .await?;

    Ok(PushEventResult::Applied {
        event_id: ev.event_id,
        seq,
    })
}

// ---------------------------------------------------------------------------
// Conflict Queue Recording & JSON Field Helpers
// ---------------------------------------------------------------------------

async fn record_conflict(
    tx: &mut Transaction<'_, Postgres>,
    event_id: Uuid,
    mill_id: Uuid,
    entity_table: &str,
    entity_uuid: Uuid,
    local_json: &Value,
    incoming_json: &Value,
    reason: &str,
) -> ServerResult<Uuid> {
    let inserted: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO sync_conflicts (
            id, event_id, mill_id, entity_table, entity_uuid, local_json, incoming_json, reason, status
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'pending')
         ON CONFLICT (mill_id, event_id) DO NOTHING
         RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(event_id)
    .bind(mill_id)
    .bind(entity_table)
    .bind(entity_uuid)
    .bind(local_json)
    .bind(incoming_json)
    .bind(reason)
    .fetch_optional(&mut **tx)
    .await?;

    if let Some(id) = inserted {
        return Ok(id);
    }

    let existing_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM sync_conflicts WHERE mill_id = $1 AND event_id = $2",
    )
    .bind(mill_id)
    .bind(event_id)
    .fetch_one(&mut **tx)
    .await?;
    Ok(existing_id)
}

async fn resolve_existing_fk(
    tx: &mut Transaction<'_, Postgres>,
    table: &str,
    mill_id: Uuid,
    candidate: Option<Uuid>,
) -> ServerResult<Option<Uuid>> {
    let Some(id) = candidate else {
        return Ok(None);
    };
    let sql = format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE id = $1 AND mill_id = $2)");
    let exists: bool = sqlx::query_scalar(&sql)
        .bind(id)
        .bind(mill_id)
        .fetch_one(&mut **tx)
        .await?;
    Ok(if exists { Some(id) } else { None })
}

fn str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| x.as_str()).map(|s| s.to_string())
}

fn req_str(v: &Value, key: &str) -> ServerResult<String> {
    str_field(v, key)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| ServerError::BadRequest(format!("ขาดฟิลด์ '{key}' ใน payload")))
}

fn f64_field(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(|x| {
        x.as_f64()
            .or_else(|| x.as_str().and_then(|s| s.parse::<f64>().ok()))
    })
}

fn i64_field(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(|x| x.as_i64())
}

fn bool_field(v: &Value, key: &str) -> Option<bool> {
    v.get(key).and_then(|x| {
        x.as_bool()
            .or_else(|| x.as_i64().map(|n| n != 0))
    })
}

fn opt_uuid(v: &Value, key: &str) -> ServerResult<Option<Uuid>> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => Uuid::parse_str(s.trim())
            .map(Some)
            .map_err(|_| ServerError::BadRequest(format!("UUID ในฟิลด์ '{key}' ไม่ถูกต้อง"))),
        _ => Err(ServerError::BadRequest(format!(
            "UUID ในฟิลด์ '{key}' ต้องเป็นสตริง"
        ))),
    }
}

fn opt_ts(v: &Value, key: &str) -> ServerResult<Option<DateTime<Utc>>> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => DateTime::parse_from_rfc3339(s.trim())
            .map(|dt| Some(dt.with_timezone(&Utc)))
            .map_err(|_| {
                ServerError::BadRequest(format!("รูปแบบเวลา RFC3339 ในฟิลด์ '{key}' ไม่ถูกต้อง"))
            }),
        _ => Err(ServerError::BadRequest(format!(
            "รูปแบบเวลาในฟิลด์ '{key}' ไม่ถูกต้อง"
        ))),
    }
}
