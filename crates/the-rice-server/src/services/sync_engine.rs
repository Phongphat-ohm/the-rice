use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{PgPool, Postgres, Row, Transaction};
use the_rice_core::auth::validate_permission_keys;
use the_rice_core::custom_milling::CustomMillingOrderStatus;
use the_rice_core::sync_rules::{
    evaluate_append_only, evaluate_cm_order_sync_conflict, evaluate_lww_conflict,
    evaluate_ticket_sync_conflict, ConflictDecision, CustomMillingOrderSyncSnapshot, PaymentStatus,
    TicketStatus, TicketSyncSnapshot,
};
use uuid::Uuid;

use crate::error::{ServerError, ServerResult};
use crate::middleware::auth::AuthContext;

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
// Sync RBAC Authorization Helpers
// ---------------------------------------------------------------------------

pub fn authorize_push_event(auth: &AuthContext, ev: &PushEvent) -> Result<(), String> {
    // Always validate permission keys for roles regardless of super_admin
    if ev.entity_table == "roles" {
        if let Some(perms) = ev.payload.get("permissions").and_then(|v| v.as_array()) {
            let keys: Vec<String> = perms
                .iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect();
            if let Err(e) = validate_permission_keys(&keys) {
                return Err(e.to_string());
            }
        }
    }

    if auth.is_super_admin {
        return Ok(());
    }

    let p = &ev.payload;
    match ev.entity_table.as_str() {
        "roles" => {
            if !auth.has_permission("settings.roles") {
                return Err("ต้องมีสิทธิ์จัดการบทบาทและสิทธิ์ (settings.roles)".into());
            }
            if bool_field(p, "is_super_admin").unwrap_or(false) {
                return Err("เฉพาะผู้ดูแลระบบสูงสุดเท่านั้นที่สร้างหรือแก้ไขบทบาทผู้ดูแลระบบสูงสุดได้".into());
            }
            if let Some(perms) = p.get("permissions").and_then(|v| v.as_array()) {
                for perm in perms.iter().filter_map(|v| v.as_str()) {
                    if !auth.has_permission(perm) {
                        return Err(format!("ไม่สามารถมอบสิทธิ์ '{perm}' ที่ตนเองไม่มีได้"));
                    }
                }
            }
            Ok(())
        }
        "users" => {
            if !auth.has_permission("settings.users") {
                return Err("ต้องมีสิทธิ์จัดการผู้ใช้งานระบบ (settings.users)".into());
            }
            let target_role = str_field(p, "role").unwrap_or_default();
            if target_role == "admin" || bool_field(p, "is_super_admin").unwrap_or(false) {
                return Err("เฉพาะผู้ดูแลระบบสูงสุดเท่านั้นที่จัดการบัญชีผู้ดูแลระบบสูงสุดได้".into());
            }
            Ok(())
        }
        "app_settings" => {
            if !auth.has_permission("settings.general") {
                return Err("ต้องมีสิทธิ์ตั้งค่าข้อมูลโรงสี (settings.general)".into());
            }
            Ok(())
        }
        "companies" => {
            if !auth.has_permission("companies.manage") {
                return Err("ต้องมีสิทธิ์จัดการข้อมูลคู่ค้า (companies.manage)".into());
            }
            Ok(())
        }
        "warehouses" => {
            if !auth.has_permission("warehouse.manage") {
                return Err("ต้องมีสิทธิ์จัดการคลังสินค้า (warehouse.manage)".into());
            }
            Ok(())
        }
        "products" => {
            if !auth.has_permission("products.manage") {
                return Err("ต้องมีสิทธิ์จัดการข้อมูลสินค้า (products.manage)".into());
            }
            Ok(())
        }
        "weigh_tickets" => {
            let tx_type = str_field(p, "transaction_type").unwrap_or_else(|| "buy".into());
            let (create_perm, void_perm) = if tx_type == "sell" {
                ("sell.create", "sell.void")
            } else {
                ("buy.create", "buy.void")
            };
            let status = str_field(p, "status").unwrap_or_else(|| "pending_out".into());
            let payment_status = str_field(p, "payment_status").unwrap_or_else(|| "unpaid".into());
            if status == "voided" {
                if !auth.has_permission(void_perm) {
                    return Err(format!("ต้องมีสิทธิ์ยกเลิกบิล ({void_perm})"));
                }
                return Ok(());
            }
            if payment_status == "paid" && status == "completed" {
                if !auth.has_any_permission(&["payments.pay", create_perm]) {
                    return Err(format!("ต้องมีสิทธิ์ชำระเงินหรือบันทึกบิล (payments.pay หรือ {create_perm})"));
                }
                return Ok(());
            }
            if !auth.has_permission(create_perm) {
                return Err(format!("ต้องมีสิทธิ์บันทึกบิล ({create_perm})"));
            }
            Ok(())
        }
        "milling_batches" => {
            let status = str_field(p, "status").unwrap_or_else(|| "in_progress".into());
            if status == "voided" {
                if !auth.has_permission("milling.void") {
                    return Err("ต้องมีสิทธิ์ยกเลิกรอบสีข้าว (milling.void)".into());
                }
            } else if ev.operation == "update" {
                if !auth.has_any_permission(&["milling.create", "milling.edit"]) {
                    return Err("ต้องมีสิทธิ์จัดการหรือแก้ไขรอบสีข้าว (milling.create / milling.edit)".into());
                }
            } else if !auth.has_permission("milling.create") {
                return Err("ต้องมีสิทธิ์เปิดรอบสีข้าว (milling.create)".into());
            }
            Ok(())
        }
        "milling_revisions" => {
            if !auth.has_any_permission(&["milling.create", "milling.edit", "milling.void"]) {
                return Err("ต้องมีสิทธิ์จัดการรอบสีข้าว".into());
            }
            Ok(())
        }
        "stock_movements" => {
            let mv_type = str_field(p, "movement_type").unwrap_or_default();
            let allowed = match mv_type.as_str() {
                "adjust" => auth.has_permission("warehouse.adjust"),
                "transfer_in" | "transfer_out" => auth.has_permission("warehouse.transfer"),
                "buy_in" => auth.has_permission("buy.create"),
                "sell_out" => auth.has_permission("sell.create"),
                "milling_in" | "milling_out" => {
                    auth.has_any_permission(&["milling.create", "milling.edit"])
                }
                "void_reversal" => auth.has_any_permission(&[
                    "buy.void",
                    "sell.void",
                    "milling.void",
                    "custom_milling.void",
                ]),
                "in" | "out" => auth.has_any_permission(&[
                    "buy.create",
                    "sell.create",
                    "milling.create",
                    "milling.edit",
                    "custom_milling.intake",
                    "custom_milling.mill",
                    "custom_milling.pickup",
                ]),
                _ => false,
            };
            if !allowed {
                return Err(format!("ไม่มีสิทธิ์บันทึกรายการสต็อกประเภท '{mv_type}'"));
            }
            Ok(())
        }
        "custom_milling_customers" => {
            if !auth.has_any_permission(&["custom_milling.intake", "custom_milling.pickup"]) {
                return Err("ต้องมีสิทธิ์รับฝากสีข้าว (custom_milling.intake)".into());
            }
            Ok(())
        }
        "custom_milling_orders" => {
            let status = str_field(p, "status").unwrap_or_else(|| "queued".into());
            let allowed = match status.as_str() {
                "voided" => auth.has_permission("custom_milling.void"),
                "milling" | "ready" => auth.has_permission("custom_milling.mill"),
                "partial_pickup" | "picked_up" => auth.has_permission("custom_milling.pickup"),
                _ => auth.has_permission("custom_milling.intake"),
            };
            if !allowed {
                return Err(format!(
                    "ไม่มีสิทธิ์ซิงค์ใบฝากสีข้าวในสถานะ '{status}'"
                ));
            }
            Ok(())
        }
        "custom_milling_bags" => {
            let status = str_field(p, "status").unwrap_or_else(|| "waiting".into());
            let allowed = match status.as_str() {
                "voided" => auth.has_permission("custom_milling.void"),
                "scanned" | "milled" => auth.has_permission("custom_milling.mill"),
                _ => auth.has_permission("custom_milling.intake"),
            };
            if !allowed {
                return Err(format!(
                    "ไม่มีสิทธิ์ซิงค์ถุงข้าวฝากสีในสถานะ '{status}'"
                ));
            }
            Ok(())
        }
        "custom_milling_runs" => {
            let status = str_field(p, "status").unwrap_or_else(|| "open".into());
            let allowed = if status == "voided" {
                auth.has_permission("custom_milling.void")
            } else {
                auth.has_permission("custom_milling.mill")
            };
            if !allowed {
                return Err("ต้องมีสิทธิ์จัดการรอบสีข้าวฝากสี (custom_milling.mill)".into());
            }
            Ok(())
        }
        "custom_milling_run_orders" | "custom_milling_byproducts" => {
            if !auth.has_permission("custom_milling.mill") {
                return Err("ต้องมีสิทธิ์จัดการรอบสีข้าวฝากสี (custom_milling.mill)".into());
            }
            Ok(())
        }
        "custom_milling_pickups" => {
            if !auth.has_permission("custom_milling.pickup") {
                return Err("ต้องมีสิทธิ์ส่งมอบข้าวฝากสี (custom_milling.pickup)".into());
            }
            Ok(())
        }
        "audit_logs" => {
            if let Some(u) = str_field(p, "username").filter(|s| !s.is_empty()) {
                if !u.eq_ignore_ascii_case(&auth.username) {
                    return Err("ไม่สามารถส่งบันทึก Audit Log แทนผู้ใช้อื่นได้".into());
                }
            }
            Ok(())
        }
        other => Err(format!("ไม่รองรับตาราง '{other}' ในการ Sync")),
    }
}

pub fn filter_pull_event(
    auth: &AuthContext,
    is_registered_device: bool,
    mut ev: PullEvent,
) -> Option<PullEvent> {
    if is_registered_device {
        return Some(ev);
    }

    let allowed = match ev.entity_table.as_str() {
        "companies" => auth.has_any_permission(&[
            "companies.view",
            "companies.manage",
            "buy.view",
            "sell.view",
            "payments.view",
            "reports.view",
        ]),
        "products" => auth.has_any_permission(&[
            "products.view",
            "products.manage",
            "buy.view",
            "sell.view",
            "milling.view",
            "warehouse.view",
            "reports.view",
        ]),
        "warehouses" => auth.has_any_permission(&[
            "warehouse.view",
            "warehouse.manage",
            "buy.view",
            "sell.view",
            "milling.view",
            "products.view",
        ]),
        "stock_movements" => auth.has_permission("warehouse.view"),
        "weigh_tickets" => {
            let tx_type = str_field(&ev.payload, "transaction_type").unwrap_or_default();
            if auth.has_any_permission(&["dashboard.view", "payments.view", "reports.view"]) {
                true
            } else if tx_type == "sell" {
                auth.has_permission("sell.view")
            } else {
                auth.has_permission("buy.view")
            }
        }
        "milling_batches" | "milling_revisions" => auth.has_permission("milling.view"),
        "custom_milling_customers"
        | "custom_milling_orders"
        | "custom_milling_runs"
        | "custom_milling_bags"
        | "custom_milling_run_orders"
        | "custom_milling_byproducts"
        | "custom_milling_pickups" => auth.has_any_permission(&[
            "custom_milling.view",
            "custom_milling.intake",
            "custom_milling.mill",
            "custom_milling.pickup",
            "custom_milling.report",
        ]),
        "roles" => auth.has_any_permission(&["settings.roles", "settings.users"]),
        "users" => auth.has_permission("settings.users"),
        "audit_logs" => auth.has_permission("settings.audit"),
        "app_settings" => auth.has_permission("settings.general"),
        _ => auth.is_super_admin,
    };

    if !allowed {
        return None;
    }

    // Never expose password hashes to non-device sync pull clients
    if ev.entity_table == "users" {
        if let Some(obj) = ev.payload.as_object_mut() {
            obj.remove("password_hash");
        }
    }

    Some(ev)
}

// ---------------------------------------------------------------------------
// Public Sync Engine Entrypoints
// ---------------------------------------------------------------------------

pub async fn process_push_batch(
    pool: &PgPool,
    auth: &AuthContext,
    device_id: &str,
    events: Vec<PushEvent>,
) -> ServerResult<PushResponse> {
    let mill_id = auth.mill_id;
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

        if let Err(reason) = authorize_push_event(auth, &ev) {
            results.push(PushEventResult::Rejected {
                event_id: ev.event_id,
                reason,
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
    auth: &AuthContext,
    cursor: i64,
    limit: i64,
) -> ServerResult<PullResponse> {
    let mill_id = auth.mill_id;
    let device_id = auth.device_id.as_deref();
    let is_registered_device: bool = if let Some(dev) = device_id.filter(|d| !d.trim().is_empty()) {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM devices WHERE mill_id = $1 AND device_id = $2)",
        )
        .bind(mill_id)
        .bind(dev)
        .fetch_one(pool)
        .await
        .unwrap_or(false)
    } else {
        false
    };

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
    let raw_events: Vec<PullEvent> = rows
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

    let next_cursor = raw_events.last().map(|e| e.seq).unwrap_or(cursor);
    let events: Vec<PullEvent> = raw_events
        .into_iter()
        .filter_map(|ev| filter_pull_event(auth, is_registered_device, ev))
        .collect();
    let latest_seq = get_latest_seq(pool, mill_id).await?;

    if is_registered_device {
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

        // Custom Rice Milling (v2.1 Phase 3)
        "custom_milling_customers" => apply_cm_customer(&mut tx, mill_id, &origin, ev).await?,
        "custom_milling_orders" => apply_cm_order(&mut tx, mill_id, &origin, ev).await?,
        "custom_milling_runs" => apply_cm_run(&mut tx, mill_id, &origin, ev).await?,
        "custom_milling_bags" => apply_cm_bag(&mut tx, mill_id, &origin, ev).await?,
        "custom_milling_run_orders" => apply_cm_run_order(&mut tx, mill_id, &origin, ev).await?,
        "custom_milling_byproducts" => apply_cm_byproduct(&mut tx, mill_id, &origin, ev).await?,
        "custom_milling_pickups" => apply_cm_pickup(&mut tx, mill_id, &origin, ev).await?,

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
            origin_device_id = EXCLUDED.origin_device_id
         WHERE weigh_tickets.mill_id = $2",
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
    let run_id = opt_uuid(p, "run_id")?;

    sqlx::query(
        "INSERT INTO milling_batches (
            id, mill_id, run_id, batch_no, status, started_at, completed_at,
            total_input_kg, total_output_kg, milled_rice_kg, loss_kg,
            loss_percent, yield_percent, milled_rice_percent, remarks,
            void_reason, voided_by, voided_at, created_by,
            version, updated_at, synced_at, origin_device_id, created_at
         ) VALUES (
            $1, $2, $23, $3, $4, $5, $6,
            $7::FLOAT8::NUMERIC, $8::FLOAT8::NUMERIC, $9::FLOAT8::NUMERIC, $10::FLOAT8::NUMERIC,
            $11::FLOAT8::NUMERIC, $12::FLOAT8::NUMERIC, $13::FLOAT8::NUMERIC, $14,
            $15, $16, $17, $18,
            $19, $20, now(), $21, $22
         )
         ON CONFLICT (id) DO UPDATE SET
            run_id = COALESCE(EXCLUDED.run_id, milling_batches.run_id),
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
            origin_device_id = EXCLUDED.origin_device_id
         WHERE milling_batches.mill_id = $2",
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
    .bind(run_id)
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
            origin_device_id = EXCLUDED.origin_device_id
         WHERE companies.mill_id = $2",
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
    let warehouse_kind = str_field(p, "warehouse_kind")
        .filter(|k| k == "mill" || k == "custody")
        .unwrap_or_else(|| "mill".into());
    let is_active = bool_field(p, "is_active").unwrap_or(true);
    let version = i64_field(p, "version").unwrap_or(1) as i32;
    let deleted_at = opt_ts(p, "deleted_at")?;
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO warehouses (
            id, mill_id, code, name, location, capacity_tons, warehouse_kind,
            is_active, version, updated_at, deleted_at, synced_at, origin_device_id, created_at
         ) VALUES ($1, $2, $3, $4, $5, $6::FLOAT8::NUMERIC, $7, $8, $9, $10, $11, now(), $12, $13)
         ON CONFLICT (id) DO UPDATE SET
            code = EXCLUDED.code,
            name = EXCLUDED.name,
            location = EXCLUDED.location,
            capacity_tons = EXCLUDED.capacity_tons,
            warehouse_kind = EXCLUDED.warehouse_kind,
            is_active = EXCLUDED.is_active,
            version = GREATEST(warehouses.version, EXCLUDED.version),
            updated_at = EXCLUDED.updated_at,
            deleted_at = EXCLUDED.deleted_at,
            synced_at = now(),
            origin_device_id = EXCLUDED.origin_device_id
         WHERE warehouses.mill_id = $2",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(&code)
    .bind(&name)
    .bind(&location)
    .bind(capacity_tons)
    .bind(&warehouse_kind)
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
            origin_device_id = EXCLUDED.origin_device_id
         WHERE products.mill_id = $2",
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
            origin_device_id = EXCLUDED.origin_device_id
         WHERE roles.mill_id = $2",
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

    let role_belongs_to_mill: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM roles WHERE id = $1 AND mill_id = $2)",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .fetch_one(&mut **tx)
    .await?;

    if !role_belongs_to_mill {
        return Ok(PushEventResult::Rejected {
            event_id: ev.event_id,
            reason: "ไม่พบบทบาทในโรงสีนี้ (mill_id mismatch)".into(),
        });
    }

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
            origin_device_id = EXCLUDED.origin_device_id
         WHERE users.mill_id = $2",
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

// ---------------------------------------------------------------------------
// 4. Custom Rice Milling (v2.1 Phase 3) Sync Handlers
// ---------------------------------------------------------------------------

async fn apply_cm_customer(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let p = &ev.payload;
    let updated_at = opt_ts(p, "updated_at")?.unwrap_or_else(Utc::now);
    if !check_lww(tx, "custom_milling_customers", mill_id, ev.entity_uuid, updated_at, origin).await? {
        return Ok(PushEventResult::Duplicate {
            event_id: ev.event_id,
            seq: None,
        });
    }

    let full_name = req_str(p, "full_name")?;
    let phone = str_field(p, "phone").unwrap_or_default();
    let phone_norm = str_field(p, "phone_normalized")
        .unwrap_or_else(|| phone.chars().filter(|c| c.is_ascii_digit()).collect());
    let address = str_field(p, "address").unwrap_or_default();
    let note = str_field(p, "note").unwrap_or_default();
    let is_active = bool_field(p, "is_active").unwrap_or(true);
    let version = i64_field(p, "version").unwrap_or(1) as i32;
    let deleted_at = opt_ts(p, "deleted_at")?;
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO custom_milling_customers (
            id, mill_id, full_name, phone, phone_normalized, address, note,
            is_active, version, updated_at, deleted_at, synced_at, origin_device_id, created_at
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, now(), $12, $13)
         ON CONFLICT (id) DO UPDATE SET
            full_name = EXCLUDED.full_name,
            phone = EXCLUDED.phone,
            phone_normalized = EXCLUDED.phone_normalized,
            address = EXCLUDED.address,
            note = EXCLUDED.note,
            is_active = EXCLUDED.is_active,
            version = GREATEST(custom_milling_customers.version, EXCLUDED.version),
            updated_at = EXCLUDED.updated_at,
            deleted_at = EXCLUDED.deleted_at,
            synced_at = now(),
            origin_device_id = EXCLUDED.origin_device_id
         WHERE custom_milling_customers.mill_id = $2",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(&full_name)
    .bind(&phone)
    .bind(&phone_norm)
    .bind(&address)
    .bind(&note)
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
        "custom_milling_customers",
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

async fn apply_cm_order(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let p = &ev.payload;
    let order_no = req_str(p, "order_no")?;
    let public_token = req_str(p, "public_token")?;
    let incoming_status = CustomMillingOrderStatus::from_str(
        &str_field(p, "status").unwrap_or_else(|| "queued".into()),
    )?;
    let incoming_version = i64_field(p, "version").unwrap_or(1);
    let incoming_milled_kg = f64_field(p, "milled_rice_kg").unwrap_or(0.0);
    let incoming_picked_kg = f64_field(p, "picked_up_kg").unwrap_or(0.0);

    // Check existing order for State Machine / Conflict Queue policy
    let existing = sqlx::query(
        "SELECT status, version, milled_rice_kg::FLOAT8 AS milled_rice_kg,
                picked_up_kg::FLOAT8 AS picked_up_kg, origin_device_id,
                row_to_json(custom_milling_orders.*) AS snap
         FROM custom_milling_orders
         WHERE id = $1 AND mill_id = $2",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .fetch_optional(&mut **tx)
    .await?;

    if let Some(row) = existing {
        let local_snap = CustomMillingOrderSyncSnapshot {
            status: CustomMillingOrderStatus::from_str(row.get("status"))?,
            version: row.get::<i32, _>("version") as i64,
            milled_rice_kg: row.get("milled_rice_kg"),
            picked_up_kg: row.get("picked_up_kg"),
            origin_device_id: row.get("origin_device_id"),
        };
        let incoming_snap = CustomMillingOrderSyncSnapshot {
            status: incoming_status,
            version: incoming_version,
            milled_rice_kg: incoming_milled_kg,
            picked_up_kg: incoming_picked_kg,
            origin_device_id: origin.to_string(),
        };
        match evaluate_cm_order_sync_conflict(&local_snap, &incoming_snap) {
            ConflictDecision::IgnoreDuplicate => {
                return Ok(PushEventResult::Duplicate {
                    event_id: ev.event_id,
                    seq: None,
                });
            }
            ConflictDecision::Conflict { reason } => {
                let conflict_id = Uuid::now_v7();
                let local_json: Value = row.get("snap");
                sqlx::query(
                    "INSERT INTO sync_conflicts (
                        id, mill_id, event_id, entity_table, entity_uuid,
                        local_json, incoming_json, reason, status
                     ) VALUES ($1, $2, $3, 'custom_milling_orders', $4, $5, $6, $7, 'pending')
                     ON CONFLICT (mill_id, event_id) DO NOTHING",
                )
                .bind(conflict_id)
                .bind(mill_id)
                .bind(ev.event_id)
                .bind(ev.entity_uuid)
                .bind(local_json)
                .bind(p)
                .bind(&reason)
                .execute(&mut **tx)
                .await?;
                return Ok(PushEventResult::Conflict {
                    event_id: ev.event_id,
                    conflict_id,
                    reason,
                });
            }
            ConflictDecision::Apply => {}
        }
    }

    let customer_id = resolve_existing_fk(
        tx,
        "custom_milling_customers",
        mill_id,
        opt_uuid(p, "customer_id")?,
    )
    .await?;
    let product_id = resolve_existing_fk(tx, "products", mill_id, opt_uuid(p, "product_id")?).await?;
    let custody_wh_id = resolve_existing_fk(
        tx,
        "warehouses",
        mill_id,
        opt_uuid(p, "custody_warehouse_id")?,
    )
    .await?;

    let queue_code = str_field(p, "queue_code").unwrap_or_default();
    let customer_name = str_field(p, "customer_name_snapshot").unwrap_or_default();
    let customer_phone = str_field(p, "customer_phone_snapshot").unwrap_or_default();
    let rice_variety = str_field(p, "rice_variety_snapshot").unwrap_or_default();
    let custody_wh_name = str_field(p, "custody_warehouse_name_snapshot").unwrap_or_default();
    let paddy_bags = i64_field(p, "paddy_bags").unwrap_or(1).max(1) as i32;
    let paddy_weight_kg = f64_field(p, "paddy_weight_kg");
    let milled_rice_bags = i64_field(p, "milled_rice_bags").map(|v| v as i32);
    let yield_percent = f64_field(p, "yield_percent");
    let picked_up_bags = i64_field(p, "picked_up_bags").unwrap_or(0) as i32;
    let fee_mode = str_field(p, "fee_mode").unwrap_or_else(|| "byproduct_exchange".into());
    let fee_unit = str_field(p, "fee_unit").unwrap_or_else(|| "per_bag".into());
    let fee_rate = f64_field(p, "fee_rate").unwrap_or(0.0);
    let service_fee = f64_field(p, "service_fee").unwrap_or(0.0);
    let payment_status = str_field(p, "payment_status").unwrap_or_else(|| "unpaid".into());
    let payment_method = str_field(p, "payment_method").unwrap_or_default();
    let payment_reference = str_field(p, "payment_reference").unwrap_or_default();
    let paid_at = opt_ts(p, "paid_at")?;
    let paid_by = str_field(p, "paid_by");
    let remarks = str_field(p, "remarks").unwrap_or_default();
    let void_reason = str_field(p, "void_reason");
    let voided_by = str_field(p, "voided_by");
    let voided_at = opt_ts(p, "voided_at")?;
    let created_by = str_field(p, "created_by").unwrap_or_else(|| "sync".into());
    let updated_at = opt_ts(p, "updated_at")?.unwrap_or_else(Utc::now);
    let deleted_at = opt_ts(p, "deleted_at")?;
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO custom_milling_orders (
            id, mill_id, order_no, queue_code, public_token, customer_id,
            customer_name_snapshot, customer_phone_snapshot, product_id, rice_variety_snapshot,
            custody_warehouse_id, custody_warehouse_name_snapshot,
            paddy_bags, paddy_weight_kg, milled_rice_kg, milled_rice_bags,
            yield_percent, picked_up_kg, picked_up_bags,
            fee_mode, fee_unit, fee_rate, service_fee,
            payment_status, payment_method, payment_reference, paid_at, paid_by,
            status, remarks, void_reason, voided_by, voided_at,
            created_by, version, updated_at, deleted_at, synced_at, origin_device_id, created_at
         ) VALUES (
            $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12,
            $13, $14::FLOAT8::NUMERIC, $15::FLOAT8::NUMERIC, $16,
            $17::FLOAT8::NUMERIC, $18::FLOAT8::NUMERIC, $19,
            $20, $21, $22::FLOAT8::NUMERIC, $23::FLOAT8::NUMERIC,
            $24, $25, $26, $27, $28,
            $29, $30, $31, $32, $33,
            $34, $35, $36, $37, now(), $38, $39
         )
         ON CONFLICT (id) DO UPDATE SET
            status = EXCLUDED.status,
            milled_rice_kg = EXCLUDED.milled_rice_kg,
            milled_rice_bags = EXCLUDED.milled_rice_bags,
            yield_percent = EXCLUDED.yield_percent,
            picked_up_kg = EXCLUDED.picked_up_kg,
            picked_up_bags = EXCLUDED.picked_up_bags,
            service_fee = EXCLUDED.service_fee,
            payment_status = EXCLUDED.payment_status,
            payment_method = EXCLUDED.payment_method,
            payment_reference = EXCLUDED.payment_reference,
            paid_at = EXCLUDED.paid_at,
            paid_by = EXCLUDED.paid_by,
            remarks = EXCLUDED.remarks,
            void_reason = EXCLUDED.void_reason,
            voided_by = EXCLUDED.voided_by,
            voided_at = EXCLUDED.voided_at,
            version = GREATEST(custom_milling_orders.version, EXCLUDED.version),
            updated_at = EXCLUDED.updated_at,
            deleted_at = EXCLUDED.deleted_at,
            synced_at = now(),
            origin_device_id = EXCLUDED.origin_device_id
         WHERE custom_milling_orders.mill_id = $2",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(&order_no)
    .bind(&queue_code)
    .bind(&public_token)
    .bind(customer_id)
    .bind(&customer_name)
    .bind(&customer_phone)
    .bind(product_id)
    .bind(&rice_variety)
    .bind(custody_wh_id)
    .bind(&custody_wh_name)
    .bind(paddy_bags)
    .bind(paddy_weight_kg)
    .bind(incoming_milled_kg)
    .bind(milled_rice_bags)
    .bind(yield_percent)
    .bind(incoming_picked_kg)
    .bind(picked_up_bags)
    .bind(&fee_mode)
    .bind(&fee_unit)
    .bind(fee_rate)
    .bind(service_fee)
    .bind(&payment_status)
    .bind(&payment_method)
    .bind(&payment_reference)
    .bind(paid_at)
    .bind(paid_by)
    .bind(incoming_status.as_str())
    .bind(&remarks)
    .bind(void_reason)
    .bind(voided_by)
    .bind(voided_at)
    .bind(&created_by)
    .bind(incoming_version as i32)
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
        "custom_milling_orders",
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

async fn apply_cm_run(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let p = &ev.payload;
    let run_no = req_str(p, "run_no")?;
    let status = str_field(p, "status").unwrap_or_else(|| "open".into());
    let started_at = opt_ts(p, "started_at")?.unwrap_or_else(Utc::now);
    let completed_at = opt_ts(p, "completed_at")?;
    let total_orders = i64_field(p, "total_orders").unwrap_or(0) as i32;
    let total_paddy_bags = i64_field(p, "total_paddy_bags").unwrap_or(0) as i32;
    let weighed_paddy_kg = f64_field(p, "weighed_paddy_kg").unwrap_or(0.0);
    let total_milled_rice_kg = f64_field(p, "total_milled_rice_kg").unwrap_or(0.0);
    let total_milled_rice_bags = i64_field(p, "total_milled_rice_bags").unwrap_or(0) as i32;
    let total_byproducts_kg = f64_field(p, "total_byproducts_kg").unwrap_or(0.0);
    let yield_pct = f64_field(p, "milled_rice_yield_percent");
    let remarks = str_field(p, "remarks").unwrap_or_default();
    let void_reason = str_field(p, "void_reason");
    let voided_by = str_field(p, "voided_by");
    let voided_at = opt_ts(p, "voided_at")?;
    let created_by = str_field(p, "created_by").unwrap_or_else(|| "sync".into());
    let version = i64_field(p, "version").unwrap_or(1) as i32;
    let updated_at = opt_ts(p, "updated_at")?.unwrap_or_else(Utc::now);
    let deleted_at = opt_ts(p, "deleted_at")?;
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO custom_milling_runs (
            id, mill_id, run_no, status, started_at, completed_at,
            total_orders, total_paddy_bags, weighed_paddy_kg,
            total_milled_rice_kg, total_milled_rice_bags,
            total_byproducts_kg, milled_rice_yield_percent,
            remarks, void_reason, voided_by, voided_at,
            created_by, version, updated_at, deleted_at, synced_at, origin_device_id, created_at
         ) VALUES (
            $1, $2, $3, $4, $5, $6, $7, $8, $9::FLOAT8::NUMERIC,
            $10::FLOAT8::NUMERIC, $11, $12::FLOAT8::NUMERIC, $13::FLOAT8::NUMERIC,
            $14, $15, $16, $17, $18, $19, $20, $21, now(), $22, $23
         )
         ON CONFLICT (id) DO UPDATE SET
            status = EXCLUDED.status,
            completed_at = EXCLUDED.completed_at,
            total_orders = EXCLUDED.total_orders,
            total_paddy_bags = EXCLUDED.total_paddy_bags,
            weighed_paddy_kg = EXCLUDED.weighed_paddy_kg,
            total_milled_rice_kg = EXCLUDED.total_milled_rice_kg,
            total_milled_rice_bags = EXCLUDED.total_milled_rice_bags,
            total_byproducts_kg = EXCLUDED.total_byproducts_kg,
            milled_rice_yield_percent = EXCLUDED.milled_rice_yield_percent,
            remarks = EXCLUDED.remarks,
            void_reason = EXCLUDED.void_reason,
            voided_by = EXCLUDED.voided_by,
            voided_at = EXCLUDED.voided_at,
            version = GREATEST(custom_milling_runs.version, EXCLUDED.version),
            updated_at = EXCLUDED.updated_at,
            deleted_at = EXCLUDED.deleted_at,
            synced_at = now(),
            origin_device_id = EXCLUDED.origin_device_id
         WHERE custom_milling_runs.mill_id = $2",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(&run_no)
    .bind(&status)
    .bind(started_at)
    .bind(completed_at)
    .bind(total_orders)
    .bind(total_paddy_bags)
    .bind(weighed_paddy_kg)
    .bind(total_milled_rice_kg)
    .bind(total_milled_rice_bags)
    .bind(total_byproducts_kg)
    .bind(yield_pct)
    .bind(&remarks)
    .bind(void_reason)
    .bind(voided_by)
    .bind(voided_at)
    .bind(&created_by)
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
        "custom_milling_runs",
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

async fn apply_cm_bag(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let p = &ev.payload;
    let Some(order_id) = resolve_existing_fk(
        tx,
        "custom_milling_orders",
        mill_id,
        opt_uuid(p, "order_id")?,
    )
    .await? else {
        return Ok(PushEventResult::Rejected {
            event_id: ev.event_id,
            reason: "ไม่พบใบฝากสีข้าวอ้างอิงสำหรับถุงข้าว".into(),
        });
    };
    let run_id =
        resolve_existing_fk(tx, "custom_milling_runs", mill_id, opt_uuid(p, "run_id")?).await?;
    let bag_index = i64_field(p, "bag_index").unwrap_or(1).max(1) as i32;
    let bag_total = i64_field(p, "bag_total").unwrap_or(1).max(1) as i32;
    let bag_tag_code = req_str(p, "bag_tag_code")?;
    let status = str_field(p, "status").unwrap_or_else(|| "waiting".into());
    let scanned_at = opt_ts(p, "scanned_at")?;
    let scanned_by = str_field(p, "scanned_by");
    let milled_at = opt_ts(p, "milled_at")?;
    let version = i64_field(p, "version").unwrap_or(1) as i32;
    let updated_at = opt_ts(p, "updated_at")?.unwrap_or_else(Utc::now);
    let deleted_at = opt_ts(p, "deleted_at")?;
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO custom_milling_bags (
            id, mill_id, order_id, bag_index, bag_total, bag_tag_code, status,
            run_id, scanned_at, scanned_by, milled_at,
            version, updated_at, deleted_at, synced_at, origin_device_id, created_at
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, now(), $15, $16)
         ON CONFLICT (id) DO UPDATE SET
            status = EXCLUDED.status,
            run_id = EXCLUDED.run_id,
            scanned_at = EXCLUDED.scanned_at,
            scanned_by = EXCLUDED.scanned_by,
            milled_at = EXCLUDED.milled_at,
            version = GREATEST(custom_milling_bags.version, EXCLUDED.version),
            updated_at = EXCLUDED.updated_at,
            deleted_at = EXCLUDED.deleted_at,
            synced_at = now(),
            origin_device_id = EXCLUDED.origin_device_id
         WHERE custom_milling_bags.mill_id = $2",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(order_id)
    .bind(bag_index)
    .bind(bag_total)
    .bind(&bag_tag_code)
    .bind(&status)
    .bind(run_id)
    .bind(scanned_at)
    .bind(scanned_by)
    .bind(milled_at)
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
        "custom_milling_bags",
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

async fn apply_cm_run_order(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let p = &ev.payload;
    let Some(run_id) =
        resolve_existing_fk(tx, "custom_milling_runs", mill_id, opt_uuid(p, "run_id")?).await?
    else {
        return Ok(PushEventResult::Rejected {
            event_id: ev.event_id,
            reason: "ไม่พบรอบสีข้าวอ้างอิง".into(),
        });
    };
    let Some(order_id) = resolve_existing_fk(
        tx,
        "custom_milling_orders",
        mill_id,
        opt_uuid(p, "order_id")?,
    )
    .await?
    else {
        return Ok(PushEventResult::Rejected {
            event_id: ev.event_id,
            reason: "ไม่พบใบฝากสีข้าวอ้างอิง".into(),
        });
    };

    let scanned_bags = i64_field(p, "scanned_bags").unwrap_or(0) as i32;
    let milled_rice_kg = f64_field(p, "milled_rice_kg").unwrap_or(0.0);
    let milled_rice_bags = i64_field(p, "milled_rice_bags").map(|v| v as i32);
    let completed_at = opt_ts(p, "completed_at")?;
    let completed_by = str_field(p, "completed_by");
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO custom_milling_run_orders (
            id, mill_id, run_id, order_id, scanned_bags, milled_rice_kg, milled_rice_bags,
            completed_at, completed_by, origin_device_id, created_at, synced_at
         ) VALUES ($1, $2, $3, $4, $5, $6::FLOAT8::NUMERIC, $7, $8, $9, $10, $11, now())
         ON CONFLICT (run_id, order_id) DO UPDATE SET
            scanned_bags = EXCLUDED.scanned_bags,
            milled_rice_kg = EXCLUDED.milled_rice_kg,
            milled_rice_bags = EXCLUDED.milled_rice_bags,
            completed_at = EXCLUDED.completed_at,
            completed_by = EXCLUDED.completed_by,
            synced_at = now()
         WHERE custom_milling_run_orders.mill_id = $2",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(run_id)
    .bind(order_id)
    .bind(scanned_bags)
    .bind(milled_rice_kg)
    .bind(milled_rice_bags)
    .bind(completed_at)
    .bind(completed_by)
    .bind(origin)
    .bind(created_at)
    .execute(&mut **tx)
    .await?;

    let seq = append_sync_event(
        tx,
        ev.event_id,
        mill_id,
        "custom_milling_run_orders",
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

async fn apply_cm_byproduct(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM custom_milling_byproducts WHERE id = $1 AND mill_id = $2)",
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
    let Some(run_id) =
        resolve_existing_fk(tx, "custom_milling_runs", mill_id, opt_uuid(p, "run_id")?).await?
    else {
        return Ok(PushEventResult::Rejected {
            event_id: ev.event_id,
            reason: "ไม่พบรอบสีข้าวอ้างอิงสำหรับผลพลอยได้".into(),
        });
    };
    let kind = str_field(p, "kind").unwrap_or_else(|| "other".into());
    let product_id = resolve_existing_fk(tx, "products", mill_id, opt_uuid(p, "product_id")?).await?;
    let product_name = str_field(p, "product_name_snapshot").unwrap_or_default();
    let warehouse_id =
        resolve_existing_fk(tx, "warehouses", mill_id, opt_uuid(p, "warehouse_id")?).await?;
    let warehouse_name = str_field(p, "warehouse_name_snapshot").unwrap_or_default();
    let quantity_kg = f64_field(p, "quantity_kg").unwrap_or(0.0);
    let belongs_to_mill = bool_field(p, "belongs_to_mill").unwrap_or(true);
    let note = str_field(p, "note").unwrap_or_default();
    let created_by = str_field(p, "created_by").unwrap_or_else(|| "sync".into());
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO custom_milling_byproducts (
            id, mill_id, run_id, kind, product_id, product_name_snapshot,
            warehouse_id, warehouse_name_snapshot, quantity_kg,
            belongs_to_mill, note, created_by, origin_device_id, created_at, synced_at
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::FLOAT8::NUMERIC, $10, $11, $12, $13, $14, now())
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(run_id)
    .bind(&kind)
    .bind(product_id)
    .bind(&product_name)
    .bind(warehouse_id)
    .bind(&warehouse_name)
    .bind(quantity_kg)
    .bind(belongs_to_mill)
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
        "custom_milling_byproducts",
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

async fn apply_cm_pickup(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    origin: &str,
    ev: &PushEvent,
) -> ServerResult<PushEventResult> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM custom_milling_pickups WHERE id = $1 AND mill_id = $2)",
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
    let Some(order_id) = resolve_existing_fk(
        tx,
        "custom_milling_orders",
        mill_id,
        opt_uuid(p, "order_id")?,
    )
    .await?
    else {
        return Ok(PushEventResult::Rejected {
            event_id: ev.event_id,
            reason: "ไม่พบใบฝากสีข้าวอ้างอิงสำหรับรายการรับคืน".into(),
        });
    };
    let pickup_kg = f64_field(p, "pickup_kg").unwrap_or(0.0);
    let pickup_bags = i64_field(p, "pickup_bags").unwrap_or(0) as i32;
    let receiver_name = str_field(p, "receiver_name").unwrap_or_default();
    let fee_paid = f64_field(p, "fee_paid").unwrap_or(0.0);
    let payment_method = str_field(p, "payment_method").unwrap_or_default();
    let payment_reference = str_field(p, "payment_reference").unwrap_or_default();
    let note = str_field(p, "note").unwrap_or_default();
    let created_by = str_field(p, "created_by").unwrap_or_else(|| "sync".into());
    let created_at = opt_ts(p, "created_at")?.unwrap_or_else(Utc::now);

    sqlx::query(
        "INSERT INTO custom_milling_pickups (
            id, mill_id, order_id, pickup_kg, pickup_bags, receiver_name,
            fee_paid, payment_method, payment_reference, note,
            created_by, origin_device_id, created_at, synced_at
         ) VALUES ($1, $2, $3, $4::FLOAT8::NUMERIC, $5, $6, $7::FLOAT8::NUMERIC, $8, $9, $10, $11, $12, $13, now())
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(ev.entity_uuid)
    .bind(mill_id)
    .bind(order_id)
    .bind(pickup_kg)
    .bind(pickup_bags)
    .bind(&receiver_name)
    .bind(fee_paid)
    .bind(&payment_method)
    .bind(&payment_reference)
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
        "custom_milling_pickups",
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

#[cfg(test)]
mod tests {
    use super::*;

    fn mock_auth(is_super_admin: bool, perms: &[&str]) -> AuthContext {
        AuthContext {
            user_id: Uuid::now_v7(),
            mill_id: Uuid::now_v7(),
            username: "staff1".into(),
            full_name: "พนักงานทดสอบ".into(),
            role: if is_super_admin { "admin".into() } else { "operator".into() },
            role_id: Some(Uuid::now_v7()),
            role_code: if is_super_admin { "super_admin".into() } else { "viewer".into() },
            role_name: "ทดสอบ".into(),
            is_super_admin,
            must_change_password: false,
            device_id: None,
            permissions: perms.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn make_push(table: &str, op: &str, payload: Value) -> PushEvent {
        PushEvent {
            event_id: Uuid::now_v7(),
            entity_table: table.into(),
            entity_uuid: Uuid::now_v7(),
            operation: op.into(),
            payload,
        }
    }

    #[test]
    fn test_authorize_push_event_blocks_privilege_escalation_and_cross_type() {
        let zero = mock_auth(false, &[]);
        assert!(authorize_push_event(&zero, &make_push("users", "update", json!({"role": "admin"}))).is_err());
        assert!(authorize_push_event(&zero, &make_push("roles", "insert", json!({"is_super_admin": true}))).is_err());
        assert!(authorize_push_event(&zero, &make_push("weigh_tickets", "insert", json!({"transaction_type": "buy"}))).is_err());

        // Non-super-admin with settings.roles cannot create super_admin role or escalate permissions
        let role_mgr = mock_auth(false, &["settings.roles", "buy.view"]);
        assert!(authorize_push_event(
            &role_mgr,
            &make_push("roles", "insert", json!({"is_super_admin": true, "permissions": ["buy.view"]}))
        ).is_err());
        assert!(authorize_push_event(
            &role_mgr,
            &make_push("roles", "insert", json!({"is_super_admin": false, "permissions": ["settings.reset"]}))
        ).is_err());
        assert!(authorize_push_event(
            &role_mgr,
            &make_push("roles", "insert", json!({"is_super_admin": false, "permissions": ["buy.view"]}))
        ).is_ok());

        // buy.create-only user cannot push sell ticket or void ticket
        let buyer = mock_auth(false, &["buy.create"]);
        assert!(authorize_push_event(
            &buyer,
            &make_push("weigh_tickets", "insert", json!({"transaction_type": "buy", "status": "pending_out"}))
        ).is_ok());
        assert!(authorize_push_event(
            &buyer,
            &make_push("weigh_tickets", "insert", json!({"transaction_type": "sell", "status": "pending_out"}))
        ).is_err());
        assert!(authorize_push_event(
            &buyer,
            &make_push("weigh_tickets", "update", json!({"transaction_type": "buy", "status": "voided"}))
        ).is_err());
        assert!(authorize_push_event(
            &buyer,
            &make_push("stock_movements", "insert", json!({"movement_type": "buy_in"}))
        ).is_ok());
        assert!(authorize_push_event(
            &buyer,
            &make_push("stock_movements", "insert", json!({"movement_type": "sell_out"}))
        ).is_err());
    }

    #[test]
    fn test_filter_pull_event_redacts_password_hash_and_scopes_tables() {
        let user_ev = PullEvent {
            seq: 1,
            event_id: Uuid::now_v7(),
            entity_table: "users".into(),
            entity_uuid: Uuid::now_v7(),
            operation: "insert".into(),
            payload: json!({"username": "u1", "password_hash": "$argon2id$secret"}),
            origin_device_id: "S1".into(),
            created_at: Utc::now(),
        };

        // Zero-permission non-device user cannot pull users
        let zero = mock_auth(false, &[]);
        assert!(filter_pull_event(&zero, false, user_ev.clone()).is_none());

        // User with settings.users (non-device) can pull users, but password_hash MUST be stripped
        let user_mgr = mock_auth(false, &["settings.users"]);
        let filtered = filter_pull_event(&user_mgr, false, user_ev.clone()).unwrap();
        assert!(filtered.payload.get("password_hash").is_none());
        assert_eq!(filtered.payload["username"], "u1");

        // Registered desktop station retains password_hash for offline authentication
        let station_ev = filter_pull_event(&zero, true, user_ev).unwrap();
        assert!(station_ev.payload.get("password_hash").is_some());

        // buy.view-only non-device user cannot pull sell tickets
        let buy_only = mock_auth(false, &["buy.view"]);
        let sell_ev = PullEvent {
            seq: 2,
            event_id: Uuid::now_v7(),
            entity_table: "weigh_tickets".into(),
            entity_uuid: Uuid::now_v7(),
            operation: "insert".into(),
            payload: json!({"transaction_type": "sell"}),
            origin_device_id: "S1".into(),
            created_at: Utc::now(),
        };
        assert!(filter_pull_event(&buy_only, false, sell_ev).is_none());
    }

    #[test]
    fn test_custom_milling_push_rbac_and_pull_filtering() {
        let counter = mock_auth(false, &["custom_milling.view", "custom_milling.intake", "custom_milling.pickup"]);
        assert!(authorize_push_event(
            &counter,
            &make_push("custom_milling_orders", "insert", json!({"status": "queued"}))
        ).is_ok());
        assert!(authorize_push_event(
            &counter,
            &make_push("custom_milling_orders", "update", json!({"status": "picked_up"}))
        ).is_ok());
        // Counter staff cannot void or mill
        assert!(authorize_push_event(
            &counter,
            &make_push("custom_milling_orders", "update", json!({"status": "voided"}))
        ).is_err());
        assert!(authorize_push_event(
            &counter,
            &make_push("custom_milling_runs", "insert", json!({"status": "open"}))
        ).is_err());

        let cm_ev = PullEvent {
            seq: 10,
            event_id: Uuid::now_v7(),
            entity_table: "custom_milling_orders".into(),
            entity_uuid: Uuid::now_v7(),
            operation: "insert".into(),
            payload: json!({"order_no": "CM-S1-256912-0001"}),
            origin_device_id: "S1".into(),
            created_at: Utc::now(),
        };
        assert!(filter_pull_event(&counter, false, cm_ev.clone()).is_some());
        let zero = mock_auth(false, &[]);
        assert!(filter_pull_event(&zero, false, cm_ev).is_none());
    }
}
