use chrono::Local;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct OnlineDeviceMeta {
    pub mill_id: String,
    pub device_id: String,
}

/// Returns `Some(OnlineDeviceMeta)` only when `device_config.mode == 'online'`.
pub fn online_device_meta(conn: &Connection) -> Option<OnlineDeviceMeta> {
    conn.query_row(
        "SELECT mode, mill_id, device_id FROM device_config WHERE id = 1",
        [],
        |r| {
            let mode: String = r.get(0)?;
            let mill_id: String = r.get(1)?;
            let device_id: String = r.get(2)?;
            Ok((mode, mill_id, device_id))
        },
    )
    .ok()
    .and_then(|(mode, mill_id, device_id)| {
        if mode == "online" {
            Some(OnlineDeviceMeta { mill_id, device_id })
        } else {
            None
        }
    })
}

/// Atomically record an outbox event inside the active SQLite transaction when
/// the device is in `online` mode. In `offline` mode this is a fast no-op.
pub fn enqueue_outbox_if_online(
    conn: &Connection,
    entity_table: &str,
    entity_uuid: &str,
    operation: &str,
    payload: &Value,
) -> AppResult<bool> {
    let Some(_meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    if entity_uuid.trim().is_empty() {
        return Ok(false);
    }

    let event_id = Uuid::now_v7().to_string();
    let now = Local::now().to_rfc3339();
    let payload_str = serde_json::to_string(payload).unwrap_or_else(|_| "{}".into());

    conn.execute(
        "INSERT INTO sync_outbox (event_id, entity_table, entity_uuid, operation, payload_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            event_id,
            entity_table,
            entity_uuid,
            operation,
            payload_str,
            now
        ],
    )?;
    Ok(true)
}

/// Helper to look up a row's UUID by integer `id` in a synced table.
pub fn lookup_uuid(conn: &Connection, table: &str, id: i64) -> AppResult<Option<String>> {
    let sql = format!("SELECT uuid FROM {table} WHERE id = ?1");
    let uuid: Option<String> = conn
        .query_row(&sql, params![id], |r| r.get(0))
        .optional()?;
    Ok(uuid.filter(|s| !s.trim().is_empty()))
}

fn stamp_sync_row(
    conn: &Connection,
    table: &str,
    id: i64,
    meta: &OnlineDeviceMeta,
    bump_version: bool,
) -> AppResult<(String, i64, String)> {
    let now = Local::now().to_rfc3339();
    if bump_version {
        conn.execute(
            &format!(
                "UPDATE {table}
                 SET mill_id = ?1, origin_device_id = ?2, updated_at = ?3, version = COALESCE(version, 1) + 1
                 WHERE id = ?4"
            ),
            params![meta.mill_id, meta.device_id, now, id],
        )?;
    } else {
        conn.execute(
            &format!(
                "UPDATE {table}
                 SET mill_id = ?1, origin_device_id = ?2, updated_at = COALESCE(updated_at, ?3)
                 WHERE id = ?4"
            ),
            params![meta.mill_id, meta.device_id, now, id],
        )?;
    }
    let (uuid, version, updated_at): (String, i64, String) = conn.query_row(
        &format!(
            "SELECT COALESCE(uuid, ''), COALESCE(version, 1), COALESCE(updated_at, ?1) FROM {table} WHERE id = ?2"
        ),
        params![now, id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    Ok((uuid, version, updated_at))
}

// ---------------------------------------------------------------------------
// Entity Snapshot Enqueue Helpers (called inside with_transaction)
// ---------------------------------------------------------------------------

pub fn enqueue_company(conn: &Connection, id: i64, op: &str) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, version, updated_at) = stamp_sync_row(conn, "companies", id, &meta, op == "update")?;
    let payload: Value = conn.query_row(
        "SELECT code, name, phone, address, tax_id, company_type, is_active, created_at
         FROM companies WHERE id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "code": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "phone": r.get::<_, String>(2)?,
                "address": r.get::<_, String>(3)?,
                "tax_id": r.get::<_, String>(4)?,
                "company_type": r.get::<_, String>(5)?,
                "is_active": r.get::<_, i64>(6)? != 0,
                "created_at": r.get::<_, String>(7)?,
                "version": version,
                "updated_at": updated_at,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "companies", &uuid, op, &payload)
}

pub fn enqueue_warehouse(conn: &Connection, id: i64, op: &str) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, version, updated_at) =
        stamp_sync_row(conn, "warehouses", id, &meta, op == "update")?;
    let payload: Value = conn.query_row(
        "SELECT code, name, location, capacity_tons, COALESCE(warehouse_kind, 'mill'), is_active, created_at
         FROM warehouses WHERE id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "code": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "location": r.get::<_, String>(2)?,
                "capacity_tons": r.get::<_, f64>(3)?,
                "warehouse_kind": r.get::<_, String>(4)?,
                "is_active": r.get::<_, i64>(5)? != 0,
                "created_at": r.get::<_, String>(6)?,
                "version": version,
                "updated_at": updated_at,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "warehouses", &uuid, op, &payload)
}

pub fn enqueue_product(conn: &Connection, id: i64, op: &str) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, version, updated_at) = stamp_sync_row(conn, "products", id, &meta, op == "update")?;
    let payload: Value = conn.query_row(
        "SELECT p.code, p.name, p.category, p.default_price, p.default_price_unit,
                w.uuid, p.is_active, p.created_at
         FROM products p
         LEFT JOIN warehouses w ON w.id = p.default_warehouse_id
         WHERE p.id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "code": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "category": r.get::<_, String>(2)?,
                "default_price": r.get::<_, f64>(3)?,
                "default_price_unit": r.get::<_, String>(4)?,
                "default_warehouse_id": r.get::<_, Option<String>>(5)?,
                "is_active": r.get::<_, i64>(6)? != 0,
                "created_at": r.get::<_, String>(7)?,
                "version": version,
                "updated_at": updated_at,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "products", &uuid, op, &payload)
}

pub fn enqueue_weigh_ticket(conn: &Connection, id: i64, op: &str) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, version, updated_at) =
        stamp_sync_row(conn, "weigh_tickets", id, &meta, op == "update")?;
    let payload: Value = conn.query_row(
        "SELECT t.ticket_no, t.queue_code, t.transaction_type, t.status, t.license_plate,
                c.uuid, t.company_name_snapshot, p.uuid, t.product_name_snapshot,
                t.product_category_snapshot, w.uuid, t.warehouse_name_snapshot,
                t.time_in, t.time_out,
                t.weight_deduct_value, t.weight_deduct_mode, t.unit_price, t.price_unit,
                t.money_deduct_value, t.money_deduct_mode,
                t.weight_in, t.weight_out, t.net_weight, t.weight_deduct_amount, t.remaining_weight,
                t.gross_amount, t.money_deduct_amount, t.net_amount, t.remarks,
                t.payment_status, t.payment_method, t.payment_reference, t.paid_at, t.paid_by,
                t.void_reason, t.voided_by, t.voided_at, t.created_by, t.created_at
         FROM weigh_tickets t
         LEFT JOIN companies c ON c.id = t.company_id
         LEFT JOIN products p ON p.id = t.product_id
         LEFT JOIN warehouses w ON w.id = t.warehouse_id
         WHERE t.id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "ticket_no": r.get::<_, String>(0)?,
                "queue_code": r.get::<_, String>(1)?,
                "transaction_type": r.get::<_, String>(2)?,
                "status": r.get::<_, String>(3)?,
                "license_plate": r.get::<_, String>(4)?,
                "company_id": r.get::<_, Option<String>>(5)?,
                "company_name_snapshot": r.get::<_, String>(6)?,
                "product_id": r.get::<_, Option<String>>(7)?,
                "product_name_snapshot": r.get::<_, String>(8)?,
                "product_category_snapshot": r.get::<_, String>(9)?,
                "warehouse_id": r.get::<_, Option<String>>(10)?,
                "warehouse_name_snapshot": r.get::<_, String>(11)?,
                "time_in": r.get::<_, String>(12)?,
                "time_out": r.get::<_, Option<String>>(13)?,
                "weight_deduct_value": r.get::<_, f64>(14)?,
                "weight_deduct_mode": r.get::<_, String>(15)?,
                "unit_price": r.get::<_, f64>(16)?,
                "price_unit": r.get::<_, String>(17)?,
                "money_deduct_value": r.get::<_, f64>(18)?,
                "money_deduct_mode": r.get::<_, String>(19)?,
                "weight_in": r.get::<_, f64>(20)?,
                "weight_out": r.get::<_, f64>(21)?,
                "net_weight": r.get::<_, f64>(22)?,
                "weight_deduct_amount": r.get::<_, f64>(23)?,
                "remaining_weight": r.get::<_, f64>(24)?,
                "gross_amount": r.get::<_, f64>(25)?,
                "money_deduct_amount": r.get::<_, f64>(26)?,
                "net_amount": r.get::<_, f64>(27)?,
                "remarks": r.get::<_, String>(28)?,
                "payment_status": r.get::<_, String>(29)?,
                "payment_method": r.get::<_, String>(30)?,
                "payment_reference": r.get::<_, String>(31)?,
                "paid_at": r.get::<_, Option<String>>(32)?,
                "paid_by": r.get::<_, Option<String>>(33)?,
                "void_reason": r.get::<_, Option<String>>(34)?,
                "voided_by": r.get::<_, Option<String>>(35)?,
                "voided_at": r.get::<_, Option<String>>(36)?,
                "created_by": r.get::<_, String>(37)?,
                "created_at": r.get::<_, String>(38)?,
                "version": version,
                "updated_at": updated_at,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "weigh_tickets", &uuid, op, &payload)
}

pub fn enqueue_stock_movement(conn: &Connection, id: i64) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, _, _) = stamp_sync_row(conn, "stock_movements", id, &meta, false)?;
    let payload: Value = conn.query_row(
        "SELECT w.uuid, sm.warehouse_name_snapshot, p.uuid, sm.product_name_snapshot,
                sm.product_category_snapshot, sm.movement_type, sm.quantity_kg,
                sm.reference_no, sm.note, sm.created_by, sm.created_at
         FROM stock_movements sm
         LEFT JOIN warehouses w ON w.id = sm.warehouse_id
         LEFT JOIN products p ON p.id = sm.product_id
         WHERE sm.id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "warehouse_id": r.get::<_, Option<String>>(0)?,
                "warehouse_name_snapshot": r.get::<_, String>(1)?,
                "product_id": r.get::<_, Option<String>>(2)?,
                "product_name_snapshot": r.get::<_, String>(3)?,
                "product_category_snapshot": r.get::<_, String>(4)?,
                "movement_type": r.get::<_, String>(5)?,
                "quantity_kg": r.get::<_, f64>(6)?,
                "reference_no": r.get::<_, String>(7)?,
                "note": r.get::<_, String>(8)?,
                "created_by": r.get::<_, String>(9)?,
                "created_at": r.get::<_, String>(10)?,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "stock_movements", &uuid, "insert", &payload)
}

pub fn enqueue_milling_batch(conn: &Connection, id: i64, op: &str) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, version, updated_at) =
        stamp_sync_row(conn, "milling_batches", id, &meta, op == "update")?;
    let payload: Value = conn.query_row(
        "SELECT m.batch_no, m.status, m.started_at, m.completed_at, m.total_input_kg, m.total_output_kg,
                m.milled_rice_kg, m.loss_kg, m.loss_percent, m.yield_percent, m.milled_rice_percent,
                m.remarks, m.void_reason, m.voided_by, m.voided_at, m.created_by, m.created_at,
                (SELECT r.uuid FROM custom_milling_runs r WHERE r.id = m.run_id)
         FROM milling_batches m WHERE m.id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "batch_no": r.get::<_, String>(0)?,
                "status": r.get::<_, String>(1)?,
                "started_at": r.get::<_, String>(2)?,
                "completed_at": r.get::<_, Option<String>>(3)?,
                "total_input_kg": r.get::<_, f64>(4)?,
                "total_output_kg": r.get::<_, f64>(5)?,
                "milled_rice_kg": r.get::<_, f64>(6)?,
                "loss_kg": r.get::<_, f64>(7)?,
                "loss_percent": r.get::<_, f64>(8)?,
                "yield_percent": r.get::<_, f64>(9)?,
                "milled_rice_percent": r.get::<_, f64>(10)?,
                "remarks": r.get::<_, String>(11)?,
                "void_reason": r.get::<_, Option<String>>(12)?,
                "voided_by": r.get::<_, Option<String>>(13)?,
                "voided_at": r.get::<_, Option<String>>(14)?,
                "created_by": r.get::<_, String>(15)?,
                "created_at": r.get::<_, String>(16)?,
                "run_id": r.get::<_, Option<String>>(17)?,
                "version": version,
                "updated_at": updated_at,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "milling_batches", &uuid, op, &payload)
}

pub fn enqueue_role(conn: &Connection, id: i64, op: &str) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, version, updated_at) = stamp_sync_row(conn, "roles", id, &meta, op == "update")?;
    let perms: Vec<String> = {
        let mut stmt = conn.prepare("SELECT permission_key FROM role_permissions WHERE role_id = ?1")?;
        let rows = stmt.query_map(params![id], |r| r.get(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let payload: Value = conn.query_row(
        "SELECT code, name, description, is_system, is_super_admin, created_at
         FROM roles WHERE id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "code": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "description": r.get::<_, String>(2)?,
                "is_system": r.get::<_, i64>(3)? != 0,
                "is_super_admin": r.get::<_, i64>(4)? != 0,
                "created_at": r.get::<_, String>(5)?,
                "permissions": perms,
                "version": version,
                "updated_at": updated_at,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "roles", &uuid, op, &payload)
}

pub fn enqueue_user(conn: &Connection, id: i64, op: &str) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, version, updated_at) = stamp_sync_row(conn, "users", id, &meta, op == "update")?;
    let payload: Value = conn.query_row(
        "SELECT u.username, u.password_hash, u.full_name, u.role, r.uuid,
                u.is_active, u.must_change_password, u.created_at
         FROM users u
         LEFT JOIN roles r ON r.id = u.role_id
         WHERE u.id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "username": r.get::<_, String>(0)?,
                "password_hash": r.get::<_, String>(1)?,
                "full_name": r.get::<_, String>(2)?,
                "role": r.get::<_, String>(3)?,
                "role_id": r.get::<_, Option<String>>(4)?,
                "is_active": r.get::<_, i64>(5)? != 0,
                "must_change_password": r.get::<_, i64>(6)? != 0,
                "created_at": r.get::<_, String>(7)?,
                "version": version,
                "updated_at": updated_at,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "users", &uuid, op, &payload)
}

pub fn enqueue_app_settings(conn: &Connection) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let get_val = |k: &str, default: &str| -> String {
        conn.query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            params![k],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| default.to_string())
    };
    let settings_uuid: String = conn
        .query_row(
            "SELECT uuid FROM app_settings WHERE key = 'mill_name' LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| Uuid::now_v7().to_string());
    let now = Local::now().to_rfc3339();

    let payload = json!({
        "mill_name": get_val("mill_name", ""),
        "mill_address": get_val("mill_address", ""),
        "mill_phone": get_val("mill_phone", ""),
        "mill_tax_id": get_val("mill_tax_id", ""),
        "buy_prefix": get_val("buy_prefix", "BUY"),
        "sell_prefix": get_val("sell_prefix", "SELL"),
        "rounding_mode": get_val("rounding_mode", "two_decimals"),
        "default_paper_size": get_val("default_paper_size", "a5_landscape"),
        "queue_slip_width": get_val("queue_slip_width", "80mm"),
        "auto_open_queue_slip": get_val("auto_open_queue_slip", "false") == "true",
        "sig_weigher_name": get_val("sig_weigher_name", ""),
        "sig_payer_name": get_val("sig_payer_name", ""),
        "sig_receiver_name": get_val("sig_receiver_name", ""),
        "allow_manual_signer_edit": get_val("allow_manual_signer_edit", "false") == "true",
        "updated_at": now,
        "origin_device_id": meta.device_id,
    });
    enqueue_outbox_if_online(conn, "app_settings", &settings_uuid, "update", &payload)
}

pub fn enqueue_audit_log(conn: &Connection, id: i64) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, _, _) = stamp_sync_row(conn, "audit_logs", id, &meta, false)?;
    let payload: Value = conn.query_row(
        "SELECT u.uuid, a.username, a.action, a.entity_type, a.entity_id,
                a.before_json, a.after_json, a.created_at
         FROM audit_logs a
         LEFT JOIN users u ON u.id = a.user_id
         WHERE a.id = ?1",
        params![id],
        |r| {
            let before_raw: Option<String> = r.get(5)?;
            let after_raw: Option<String> = r.get(6)?;
            let before_val = before_raw
                .as_deref()
                .and_then(|s| serde_json::from_str::<Value>(s).ok());
            let after_val = after_raw
                .as_deref()
                .and_then(|s| serde_json::from_str::<Value>(s).ok());
            Ok(json!({
                "user_id": r.get::<_, Option<String>>(0)?,
                "username": r.get::<_, String>(1)?,
                "action": r.get::<_, String>(2)?,
                "entity_type": r.get::<_, String>(3)?,
                "entity_id": r.get::<_, String>(4)?,
                "before_json": before_val,
                "after_json": after_val,
                "created_at": r.get::<_, String>(7)?,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "audit_logs", &uuid, "insert", &payload)
}

// ---------------------------------------------------------------------------
// Custom Rice Milling (v2.1 Phase 3) Outbox Snapshot Enqueue Helpers
// ---------------------------------------------------------------------------

pub fn enqueue_cm_customer(conn: &Connection, id: i64, op: &str) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, version, updated_at) =
        stamp_sync_row(conn, "custom_milling_customers", id, &meta, op == "update")?;
    let payload: Value = conn.query_row(
        "SELECT full_name, phone, phone_normalized, address, note, is_active, created_at
         FROM custom_milling_customers WHERE id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "full_name": r.get::<_, String>(0)?,
                "phone": r.get::<_, String>(1)?,
                "phone_normalized": r.get::<_, String>(2)?,
                "address": r.get::<_, String>(3)?,
                "note": r.get::<_, String>(4)?,
                "is_active": r.get::<_, i64>(5)? != 0,
                "created_at": r.get::<_, String>(6)?,
                "version": version,
                "updated_at": updated_at,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "custom_milling_customers", &uuid, op, &payload)
}

pub fn enqueue_cm_order(conn: &Connection, id: i64, op: &str) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, version, updated_at) =
        stamp_sync_row(conn, "custom_milling_orders", id, &meta, op == "update")?;
    let payload: Value = conn.query_row(
        "SELECT o.order_no, o.queue_code, o.public_token,
                c.uuid, o.customer_name_snapshot, o.customer_phone_snapshot,
                p.uuid, o.rice_variety_snapshot,
                w.uuid, o.custody_warehouse_name_snapshot,
                o.paddy_bags, o.paddy_weight_kg, o.milled_rice_kg, o.milled_rice_bags,
                o.yield_percent, o.picked_up_kg, o.picked_up_bags,
                o.fee_mode, o.fee_unit, o.fee_rate, o.service_fee,
                o.payment_status, o.payment_method, o.payment_reference,
                o.paid_at, o.paid_by, o.status, o.remarks,
                o.void_reason, o.voided_by, o.voided_at, o.created_by, o.created_at
         FROM custom_milling_orders o
         LEFT JOIN custom_milling_customers c ON c.id = o.customer_id
         LEFT JOIN products p ON p.id = o.product_id
         LEFT JOIN warehouses w ON w.id = o.custody_warehouse_id
         WHERE o.id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "order_no": r.get::<_, String>(0)?,
                "queue_code": r.get::<_, String>(1)?,
                "public_token": r.get::<_, String>(2)?,
                "customer_id": r.get::<_, Option<String>>(3)?,
                "customer_name_snapshot": r.get::<_, String>(4)?,
                "customer_phone_snapshot": r.get::<_, String>(5)?,
                "product_id": r.get::<_, Option<String>>(6)?,
                "rice_variety_snapshot": r.get::<_, String>(7)?,
                "custody_warehouse_id": r.get::<_, Option<String>>(8)?,
                "custody_warehouse_name_snapshot": r.get::<_, String>(9)?,
                "paddy_bags": r.get::<_, i64>(10)?,
                "paddy_weight_kg": r.get::<_, Option<f64>>(11)?,
                "milled_rice_kg": r.get::<_, f64>(12)?,
                "milled_rice_bags": r.get::<_, Option<i64>>(13)?,
                "yield_percent": r.get::<_, Option<f64>>(14)?,
                "picked_up_kg": r.get::<_, f64>(15)?,
                "picked_up_bags": r.get::<_, i64>(16)?,
                "fee_mode": r.get::<_, String>(17)?,
                "fee_unit": r.get::<_, String>(18)?,
                "fee_rate": r.get::<_, f64>(19)?,
                "service_fee": r.get::<_, f64>(20)?,
                "payment_status": r.get::<_, String>(21)?,
                "payment_method": r.get::<_, String>(22)?,
                "payment_reference": r.get::<_, String>(23)?,
                "paid_at": r.get::<_, Option<String>>(24)?,
                "paid_by": r.get::<_, Option<String>>(25)?,
                "status": r.get::<_, String>(26)?,
                "remarks": r.get::<_, String>(27)?,
                "void_reason": r.get::<_, Option<String>>(28)?,
                "voided_by": r.get::<_, Option<String>>(29)?,
                "voided_at": r.get::<_, Option<String>>(30)?,
                "created_by": r.get::<_, String>(31)?,
                "created_at": r.get::<_, String>(32)?,
                "version": version,
                "updated_at": updated_at,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "custom_milling_orders", &uuid, op, &payload)
}

pub fn enqueue_cm_bag(conn: &Connection, id: i64, op: &str) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, version, updated_at) =
        stamp_sync_row(conn, "custom_milling_bags", id, &meta, op == "update")?;
    let payload: Value = conn.query_row(
        "SELECT o.uuid, b.bag_index, b.bag_total, b.bag_tag_code, b.status,
                r.uuid, b.scanned_at, b.scanned_by, b.milled_at, b.created_at
         FROM custom_milling_bags b
         LEFT JOIN custom_milling_orders o ON o.id = b.order_id
         LEFT JOIN custom_milling_runs r ON r.id = b.run_id
         WHERE b.id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "order_id": r.get::<_, Option<String>>(0)?,
                "bag_index": r.get::<_, i64>(1)?,
                "bag_total": r.get::<_, i64>(2)?,
                "bag_tag_code": r.get::<_, String>(3)?,
                "status": r.get::<_, String>(4)?,
                "run_id": r.get::<_, Option<String>>(5)?,
                "scanned_at": r.get::<_, Option<String>>(6)?,
                "scanned_by": r.get::<_, Option<String>>(7)?,
                "milled_at": r.get::<_, Option<String>>(8)?,
                "created_at": r.get::<_, String>(9)?,
                "version": version,
                "updated_at": updated_at,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "custom_milling_bags", &uuid, op, &payload)
}

pub fn enqueue_cm_run(conn: &Connection, id: i64, op: &str) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, version, updated_at) =
        stamp_sync_row(conn, "custom_milling_runs", id, &meta, op == "update")?;
    let payload: Value = conn.query_row(
        "SELECT run_no, status, started_at, completed_at, total_orders, total_paddy_bags,
                weighed_paddy_kg, total_milled_rice_kg, total_milled_rice_bags,
                total_byproducts_kg, milled_rice_yield_percent, remarks,
                void_reason, voided_by, voided_at, created_by, created_at
         FROM custom_milling_runs WHERE id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "run_no": r.get::<_, String>(0)?,
                "status": r.get::<_, String>(1)?,
                "started_at": r.get::<_, String>(2)?,
                "completed_at": r.get::<_, Option<String>>(3)?,
                "total_orders": r.get::<_, i64>(4)?,
                "total_paddy_bags": r.get::<_, i64>(5)?,
                "weighed_paddy_kg": r.get::<_, f64>(6)?,
                "total_milled_rice_kg": r.get::<_, f64>(7)?,
                "total_milled_rice_bags": r.get::<_, i64>(8)?,
                "total_byproducts_kg": r.get::<_, f64>(9)?,
                "milled_rice_yield_percent": r.get::<_, Option<f64>>(10)?,
                "remarks": r.get::<_, String>(11)?,
                "void_reason": r.get::<_, Option<String>>(12)?,
                "voided_by": r.get::<_, Option<String>>(13)?,
                "voided_at": r.get::<_, Option<String>>(14)?,
                "created_by": r.get::<_, String>(15)?,
                "created_at": r.get::<_, String>(16)?,
                "version": version,
                "updated_at": updated_at,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "custom_milling_runs", &uuid, op, &payload)
}

pub fn enqueue_cm_run_order(conn: &Connection, id: i64, op: &str) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, _version, _updated_at) =
        stamp_sync_row(conn, "custom_milling_run_orders", id, &meta, false)?;
    let payload: Value = conn.query_row(
        "SELECT r.uuid, o.uuid, ro.scanned_bags, ro.milled_rice_kg, ro.milled_rice_bags,
                ro.completed_at, ro.completed_by, ro.created_at
         FROM custom_milling_run_orders ro
         LEFT JOIN custom_milling_runs r ON r.id = ro.run_id
         LEFT JOIN custom_milling_orders o ON o.id = ro.order_id
         WHERE ro.id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "run_id": r.get::<_, Option<String>>(0)?,
                "order_id": r.get::<_, Option<String>>(1)?,
                "scanned_bags": r.get::<_, i64>(2)?,
                "milled_rice_kg": r.get::<_, f64>(3)?,
                "milled_rice_bags": r.get::<_, Option<i64>>(4)?,
                "completed_at": r.get::<_, Option<String>>(5)?,
                "completed_by": r.get::<_, Option<String>>(6)?,
                "created_at": r.get::<_, String>(7)?,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "custom_milling_run_orders", &uuid, op, &payload)
}

pub fn enqueue_cm_byproduct(conn: &Connection, id: i64) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, _version, _updated_at) =
        stamp_sync_row(conn, "custom_milling_byproducts", id, &meta, false)?;
    let payload: Value = conn.query_row(
        "SELECT r.uuid, bp.kind, p.uuid, bp.product_name_snapshot,
                w.uuid, bp.warehouse_name_snapshot, bp.quantity_kg,
                bp.belongs_to_mill, bp.note, bp.created_by, bp.created_at
         FROM custom_milling_byproducts bp
         LEFT JOIN custom_milling_runs r ON r.id = bp.run_id
         LEFT JOIN products p ON p.id = bp.product_id
         LEFT JOIN warehouses w ON w.id = bp.warehouse_id
         WHERE bp.id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "run_id": r.get::<_, Option<String>>(0)?,
                "kind": r.get::<_, String>(1)?,
                "product_id": r.get::<_, Option<String>>(2)?,
                "product_name_snapshot": r.get::<_, String>(3)?,
                "warehouse_id": r.get::<_, Option<String>>(4)?,
                "warehouse_name_snapshot": r.get::<_, String>(5)?,
                "quantity_kg": r.get::<_, f64>(6)?,
                "belongs_to_mill": r.get::<_, i64>(7)? != 0,
                "note": r.get::<_, String>(8)?,
                "created_by": r.get::<_, String>(9)?,
                "created_at": r.get::<_, String>(10)?,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "custom_milling_byproducts", &uuid, "insert", &payload)
}

pub fn enqueue_cm_pickup(conn: &Connection, id: i64) -> AppResult<bool> {
    let Some(meta) = online_device_meta(conn) else {
        return Ok(false);
    };
    let (uuid, _version, _updated_at) =
        stamp_sync_row(conn, "custom_milling_pickups", id, &meta, false)?;
    let payload: Value = conn.query_row(
        "SELECT o.uuid, pk.pickup_kg, pk.pickup_bags, pk.receiver_name,
                pk.fee_paid, pk.payment_method, pk.payment_reference,
                pk.note, pk.created_by, pk.created_at
         FROM custom_milling_pickups pk
         LEFT JOIN custom_milling_orders o ON o.id = pk.order_id
         WHERE pk.id = ?1",
        params![id],
        |r| {
            Ok(json!({
                "order_id": r.get::<_, Option<String>>(0)?,
                "pickup_kg": r.get::<_, f64>(1)?,
                "pickup_bags": r.get::<_, i64>(2)?,
                "receiver_name": r.get::<_, String>(3)?,
                "fee_paid": r.get::<_, f64>(4)?,
                "payment_method": r.get::<_, String>(5)?,
                "payment_reference": r.get::<_, String>(6)?,
                "note": r.get::<_, String>(7)?,
                "created_by": r.get::<_, String>(8)?,
                "created_at": r.get::<_, String>(9)?,
                "origin_device_id": meta.device_id,
            }))
        },
    )?;
    enqueue_outbox_if_online(conn, "custom_milling_pickups", &uuid, "insert", &payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{open_connection, with_transaction, AppPaths};
    use crate::error::AppError;
    use std::env;

    #[test]
    fn test_outbox_offline_noop_and_online_atomic_rollback() {
        let tmp = env::temp_dir().join(format!("therice_outbox_{}", Uuid::now_v7().simple()));
        let paths = AppPaths::initialize(tmp.clone()).unwrap();
        let mut conn = open_connection(&paths.db_path).unwrap();

        // 1. Offline mode: no outbox rows enqueued
        let res = with_transaction(&mut conn, &paths.logs_dir, "TEST_OFFLINE", "admin", |tx| {
            tx.execute(
                "INSERT INTO companies (code, name, phone, address, tax_id, company_type, is_active, created_at)
                 VALUES ('C01', 'Offline Co', '', '', '', 'both', 1, '2026-12-13T00:00:00Z')",
                [],
            )?;
            let id = tx.last_insert_rowid();
            let queued = enqueue_company(tx, id, "insert")?;
            assert!(!queued);
            Ok(())
        });
        assert!(res.is_ok());
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM sync_outbox", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);

        // Switch to online mode
        conn.execute(
            "UPDATE device_config SET mode = 'online', mill_id = ?1, device_id = 'dev-s1', station_code = 'S1' WHERE id = 1",
            params![Uuid::now_v7().to_string()],
        )
        .unwrap();

        // 2. Online mode + rollback -> 0 outbox rows left behind
        let rolled = with_transaction(&mut conn, &paths.logs_dir, "TEST_ROLLBACK", "admin", |tx| {
            tx.execute(
                "INSERT INTO companies (code, name, phone, address, tax_id, company_type, is_active, created_at)
                 VALUES ('C02', 'Rollback Co', '', '', '', 'both', 1, '2026-12-13T00:00:00Z')",
                [],
            )?;
            let id = tx.last_insert_rowid();
            let queued = enqueue_company(tx, id, "insert")?;
            assert!(queued);
            Err::<(), _>(AppError::Validation("force rollback".into()))
        });
        assert!(rolled.is_err());
        let count_after_rb: i64 = conn
            .query_row("SELECT COUNT(*) FROM sync_outbox", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count_after_rb, 0, "rolled-back tx must leave zero outbox rows");

        // 3. Online mode + commit -> 1 pending outbox row
        let committed = with_transaction(&mut conn, &paths.logs_dir, "TEST_COMMIT", "admin", |tx| {
            tx.execute(
                "INSERT INTO companies (code, name, phone, address, tax_id, company_type, is_active, created_at)
                 VALUES ('C03', 'Online Co', '', '', '', 'both', 1, '2026-12-13T00:00:00Z')",
                [],
            )?;
            let id = tx.last_insert_rowid();
            enqueue_company(tx, id, "insert")?;
            Ok(())
        });
        assert!(committed.is_ok());
        let count_after_commit: i64 = conn
            .query_row("SELECT COUNT(*) FROM sync_outbox WHERE pushed_at IS NULL", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count_after_commit, 1);

        drop(conn);
        let _ = std::fs::remove_dir_all(tmp);
    }
}
