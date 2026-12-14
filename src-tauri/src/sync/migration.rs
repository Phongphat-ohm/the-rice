use std::collections::HashMap;

use chrono::Local;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::db::migrations::run_migrations;
use crate::error::AppResult;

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
    #[serde(default)]
    pub latest_seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreflightReport {
    pub ready: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub snapshot: MigrationParitySnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationUploadRequest {
    pub server_url: String,
    pub station_code: String,
    pub device_name: String,
    pub username: String,
    pub password: String,
    pub bootstrap_if_empty: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationProgressPayload {
    pub table: String,
    pub step_index: usize,
    pub total_steps: usize,
    pub uploaded_rows: usize,
    pub total_rows: usize,
    pub percent: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationUploadResult {
    pub backup_filename: String,
    pub mill_id: String,
    pub station_code: String,
    pub total_uploaded: usize,
    pub total_skipped: usize,
    pub latest_seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParityDiff {
    pub field: String,
    pub label: String,
    pub local_value: String,
    pub cloud_value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParityComparisonResult {
    pub matched: bool,
    pub local: MigrationParitySnapshot,
    pub cloud: MigrationParitySnapshot,
    pub diffs: Vec<ParityDiff>,
}

/// Ordered tables respecting Foreign Key dependencies.
pub const MIGRATION_TABLES_ORDER: &[&str] = &[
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

fn count_local(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
        .unwrap_or(0)
}

pub fn compute_local_parity(conn: &Connection) -> AppResult<MigrationParitySnapshot> {
    let counts = MigrationTableCounts {
        warehouses: count_local(conn, "warehouses"),
        companies: count_local(conn, "companies"),
        products: count_local(conn, "products"),
        weigh_tickets: count_local(conn, "weigh_tickets"),
        stock_movements: count_local(conn, "stock_movements"),
        milling_batches: count_local(conn, "milling_batches"),
        milling_revisions: count_local(conn, "milling_revisions"),
        roles: count_local(conn, "roles"),
        users: count_local(conn, "users"),
        audit_logs: count_local(conn, "audit_logs"),
    };

    let (buy_count, buy_net_amount): (i64, f64) = conn
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(net_amount), 0.0)
             FROM weigh_tickets WHERE status = 'completed' AND transaction_type = 'buy'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((0, 0.0));

    let (sell_count, sell_net_amount): (i64, f64) = conn
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(net_amount), 0.0)
             FROM weigh_tickets WHERE status = 'completed' AND transaction_type = 'sell'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((0, 0.0));

    let mut stmt = conn.prepare(
        "SELECT COALESCE(w.uuid, ''), COALESCE(w.code, ''), COALESCE(w.name, MAX(sm.warehouse_name_snapshot)),
                COALESCE(SUM(sm.quantity_kg), 0.0)
         FROM stock_movements sm
         LEFT JOIN warehouses w ON w.id = sm.warehouse_id
         GROUP BY w.id, w.uuid, w.code, w.name
         ORDER BY w.code ASC",
    )?;
    let warehouses_stock = stmt
        .query_map([], |r| {
            Ok(WarehouseStockParity {
                warehouse_uuid: r.get(0)?,
                warehouse_code: r.get(1)?,
                warehouse_name: r.get(2)?,
                total_kg: r.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(MigrationParitySnapshot {
        counts,
        buy_count,
        buy_net_amount,
        sell_count,
        sell_net_amount,
        warehouses_stock,
        latest_seq: 0,
    })
}

/// Task 5.1: Pre-Flight Validator on local SQLite before uploading to Cloud.
pub fn run_preflight_check(conn: &Connection) -> AppResult<PreflightReport> {
    // Ensure latest migrations & UUIDv7 backfills are applied cleanly
    run_migrations(conn)?;

    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    // 1. Foreign key integrity check
    let mut fk_stmt = conn.prepare("PRAGMA foreign_key_check")?;
    let fk_issues: Vec<String> = fk_stmt
        .query_map([], |r| {
            let tbl: String = r.get(0)?;
            let rowid: i64 = r.get(1)?;
            let parent: String = r.get(2)?;
            Ok(format!("ตาราง {tbl} (rowid={rowid}) อ้างอิง {parent} ที่ไม่พบในระบบ"))
        })?
        .filter_map(|r| r.ok())
        .take(10)
        .collect();
    if !fk_issues.is_empty() {
        errors.extend(fk_issues);
    }

    // 2. Check missing UUIDs on synced tables
    for table in [
        "warehouses",
        "companies",
        "products",
        "weigh_tickets",
        "stock_movements",
        "milling_batches",
        "milling_revisions",
        "audit_logs",
    ] {
        let missing: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM {table} WHERE uuid IS NULL OR TRIM(uuid) = ''"),
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if missing > 0 {
            errors.push(format!("ตาราง {table} มี {missing} แถวที่ยังไม่มี UUID"));
        }
    }

    // 3. Warn if there are pending trucks waiting weigh-out
    let pending_trucks: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM weigh_tickets WHERE status = 'pending_out'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if pending_trucks > 0 {
        warnings.push(format!(
            "มีรถรอชั่งออกค้างอยู่ {pending_trucks} คัน (ระบบจะย้ายสถานะ pending_out ขึ้น Cloud ไปด้วย)"
        ));
    }

    let snapshot = compute_local_parity(conn)?;
    let ready = errors.is_empty();

    Ok(PreflightReport {
        ready,
        errors,
        warnings,
        snapshot,
    })
}

/// Task 5.3: Compare Local SQLite parity snapshot against Cloud PostgreSQL parity snapshot.
pub fn compare_parity(
    local: &MigrationParitySnapshot,
    cloud: &MigrationParitySnapshot,
) -> ParityComparisonResult {
    let mut diffs = Vec::new();
    let check_i64 = |diffs: &mut Vec<ParityDiff>, field: &str, label: &str, l: i64, c: i64| {
        if l != c {
            diffs.push(ParityDiff {
                field: field.into(),
                label: label.into(),
                local_value: l.to_string(),
                cloud_value: c.to_string(),
            });
        }
    };
    let check_f64 = |diffs: &mut Vec<ParityDiff>, field: &str, label: &str, l: f64, c: f64| {
        if (l - c).abs() > 0.01 {
            diffs.push(ParityDiff {
                field: field.into(),
                label: label.into(),
                local_value: format!("{l:.2}"),
                cloud_value: format!("{c:.2}"),
            });
        }
    };

    check_i64(&mut diffs, "warehouses", "จำนวนโกดัง", local.counts.warehouses, cloud.counts.warehouses);
    check_i64(&mut diffs, "companies", "จำนวนคู่ค้า", local.counts.companies, cloud.counts.companies);
    check_i64(&mut diffs, "products", "จำนวนสินค้า", local.counts.products, cloud.counts.products);
    check_i64(&mut diffs, "weigh_tickets", "จำนวนใบชั่งทั้งหมด", local.counts.weigh_tickets, cloud.counts.weigh_tickets);
    check_i64(&mut diffs, "stock_movements", "จำนวนความเคลื่อนไหวสต็อก", local.counts.stock_movements, cloud.counts.stock_movements);
    check_i64(&mut diffs, "milling_batches", "จำนวนรอบสีข้าว", local.counts.milling_batches, cloud.counts.milling_batches);
    check_i64(&mut diffs, "buy_count", "จำนวนบิลรับซื้อสำเร็จ", local.buy_count, cloud.buy_count);
    check_f64(&mut diffs, "buy_net_amount", "ยอดเงินรับซื้อรวม (บาท)", local.buy_net_amount, cloud.buy_net_amount);
    check_i64(&mut diffs, "sell_count", "จำนวนบิลขายออกสำเร็จ", local.sell_count, cloud.sell_count);
    check_f64(&mut diffs, "sell_net_amount", "ยอดเงินขายออกรวม (บาท)", local.sell_net_amount, cloud.sell_net_amount);

    let cloud_wh_map: HashMap<&str, f64> = cloud
        .warehouses_stock
        .iter()
        .map(|w| (w.warehouse_uuid.as_str(), w.total_kg))
        .collect();
    for lw in &local.warehouses_stock {
        let c_kg = cloud_wh_map.get(lw.warehouse_uuid.as_str()).copied().unwrap_or(0.0);
        if (lw.total_kg - c_kg).abs() > 0.01 {
            diffs.push(ParityDiff {
                field: format!("stock:{}", lw.warehouse_code),
                label: format!("ยอดสต็อกโกดัง {} (กก.)", lw.warehouse_name),
                local_value: format!("{:.2}", lw.total_kg),
                cloud_value: format!("{:.2}", c_kg),
            });
        }
    }

    ParityComparisonResult {
        matched: diffs.is_empty(),
        local: local.clone(),
        cloud: cloud.clone(),
        diffs,
    }
}

/// Extract all rows of a given SQLite table formatted for `POST /api/v1/migration/import`.
pub fn extract_migration_rows(
    conn: &Connection,
    table: &str,
    device_id: &str,
) -> AppResult<Vec<Value>> {
    let mut rows = Vec::new();
    match table {
        "app_settings" => {
            let get_v = |k: &str, d: &str| -> String {
                conn.query_row("SELECT value FROM app_settings WHERE key = ?1", params![k], |r| r.get(0))
                    .unwrap_or_else(|_| d.to_string())
            };
            let uuid: String = conn
                .query_row("SELECT uuid FROM app_settings WHERE key = 'mill_name' LIMIT 1", [], |r| r.get(0))
                .unwrap_or_else(|_| Uuid::now_v7().to_string());
            rows.push(json!({
                "uuid": uuid,
                "payload": {
                    "mill_name": get_v("mill_name", ""),
                    "mill_address": get_v("mill_address", ""),
                    "mill_phone": get_v("mill_phone", ""),
                    "mill_tax_id": get_v("mill_tax_id", ""),
                    "buy_prefix": get_v("buy_prefix", "BUY"),
                    "sell_prefix": get_v("sell_prefix", "SELL"),
                    "rounding_mode": get_v("rounding_mode", "two_decimals"),
                    "default_paper_size": get_v("default_paper_size", "a5_landscape"),
                    "queue_slip_width": get_v("queue_slip_width", "80mm"),
                    "auto_open_queue_slip": get_v("auto_open_queue_slip", "false") == "true",
                    "sig_weigher_name": get_v("sig_weigher_name", ""),
                    "sig_payer_name": get_v("sig_payer_name", ""),
                    "sig_receiver_name": get_v("sig_receiver_name", ""),
                    "allow_manual_signer_edit": get_v("allow_manual_signer_edit", "false") == "true",
                    "updated_at": Local::now().to_rfc3339(),
                    "origin_device_id": device_id,
                }
            }));
        }
        "warehouses" => {
            let mut stmt = conn.prepare(
                "SELECT uuid, code, name, location, capacity_tons, is_active, created_at, COALESCE(updated_at, created_at), COALESCE(version, 1)
                 FROM warehouses ORDER BY id ASC",
            )?;
            let iter = stmt.query_map([], |r| {
                let uuid: String = r.get(0)?;
                Ok(json!({
                    "uuid": uuid,
                    "payload": {
                        "code": r.get::<_, String>(1)?,
                        "name": r.get::<_, String>(2)?,
                        "location": r.get::<_, String>(3)?,
                        "capacity_tons": r.get::<_, f64>(4)?,
                        "is_active": r.get::<_, i64>(5)? != 0,
                        "created_at": r.get::<_, String>(6)?,
                        "updated_at": r.get::<_, String>(7)?,
                        "version": r.get::<_, i64>(8)?,
                        "origin_device_id": device_id,
                    }
                }))
            })?;
            for item in iter {
                rows.push(item?);
            }
        }
        "companies" => {
            let mut stmt = conn.prepare(
                "SELECT uuid, code, name, phone, address, tax_id, company_type, is_active, created_at, COALESCE(updated_at, created_at), COALESCE(version, 1)
                 FROM companies ORDER BY id ASC",
            )?;
            let iter = stmt.query_map([], |r| {
                let uuid: String = r.get(0)?;
                Ok(json!({
                    "uuid": uuid,
                    "payload": {
                        "code": r.get::<_, String>(1)?,
                        "name": r.get::<_, String>(2)?,
                        "phone": r.get::<_, String>(3)?,
                        "address": r.get::<_, String>(4)?,
                        "tax_id": r.get::<_, String>(5)?,
                        "company_type": r.get::<_, String>(6)?,
                        "is_active": r.get::<_, i64>(7)? != 0,
                        "created_at": r.get::<_, String>(8)?,
                        "updated_at": r.get::<_, String>(9)?,
                        "version": r.get::<_, i64>(10)?,
                        "origin_device_id": device_id,
                    }
                }))
            })?;
            for item in iter {
                rows.push(item?);
            }
        }
        "products" => {
            let mut stmt = conn.prepare(
                "SELECT p.uuid, p.code, p.name, p.category, p.default_price, p.default_price_unit,
                        w.uuid, p.is_active, p.created_at, COALESCE(p.updated_at, p.created_at), COALESCE(p.version, 1)
                 FROM products p LEFT JOIN warehouses w ON w.id = p.default_warehouse_id ORDER BY p.id ASC",
            )?;
            let iter = stmt.query_map([], |r| {
                let uuid: String = r.get(0)?;
                Ok(json!({
                    "uuid": uuid,
                    "payload": {
                        "code": r.get::<_, String>(1)?,
                        "name": r.get::<_, String>(2)?,
                        "category": r.get::<_, String>(3)?,
                        "default_price": r.get::<_, f64>(4)?,
                        "default_price_unit": r.get::<_, String>(5)?,
                        "default_warehouse_id": r.get::<_, Option<String>>(6)?,
                        "is_active": r.get::<_, i64>(7)? != 0,
                        "created_at": r.get::<_, String>(8)?,
                        "updated_at": r.get::<_, String>(9)?,
                        "version": r.get::<_, i64>(10)?,
                        "origin_device_id": device_id,
                    }
                }))
            })?;
            for item in iter {
                rows.push(item?);
            }
        }
        "weigh_tickets" => {
            let mut stmt = conn.prepare(
                "SELECT t.uuid, t.ticket_no, t.queue_code, t.transaction_type, t.status, t.license_plate,
                        c.uuid, t.company_name_snapshot, p.uuid, t.product_name_snapshot,
                        t.product_category_snapshot, w.uuid, t.warehouse_name_snapshot,
                        t.time_in, t.time_out,
                        t.weight_deduct_value, t.weight_deduct_mode, t.unit_price, t.price_unit,
                        t.money_deduct_value, t.money_deduct_mode,
                        t.weight_in, t.weight_out, t.net_weight, t.weight_deduct_amount, t.remaining_weight,
                        t.gross_amount, t.money_deduct_amount, t.net_amount, t.remarks,
                        t.payment_status, t.payment_method, t.payment_reference, t.paid_at, t.paid_by,
                        t.void_reason, t.voided_by, t.voided_at, t.created_by, t.created_at,
                        COALESCE(t.updated_at, t.created_at), COALESCE(t.version, 1)
                 FROM weigh_tickets t
                 LEFT JOIN companies c ON c.id = t.company_id
                 LEFT JOIN products p ON p.id = t.product_id
                 LEFT JOIN warehouses w ON w.id = t.warehouse_id
                 ORDER BY t.id ASC",
            )?;
            let iter = stmt.query_map([], |r| {
                let uuid: String = r.get(0)?;
                Ok(json!({
                    "uuid": uuid,
                    "payload": {
                        "ticket_no": r.get::<_, String>(1)?,
                        "queue_code": r.get::<_, String>(2)?,
                        "transaction_type": r.get::<_, String>(3)?,
                        "status": r.get::<_, String>(4)?,
                        "license_plate": r.get::<_, String>(5)?,
                        "company_id": r.get::<_, Option<String>>(6)?,
                        "company_name_snapshot": r.get::<_, String>(7)?,
                        "product_id": r.get::<_, Option<String>>(8)?,
                        "product_name_snapshot": r.get::<_, String>(9)?,
                        "product_category_snapshot": r.get::<_, String>(10)?,
                        "warehouse_id": r.get::<_, Option<String>>(11)?,
                        "warehouse_name_snapshot": r.get::<_, String>(12)?,
                        "time_in": r.get::<_, String>(13)?,
                        "time_out": r.get::<_, Option<String>>(14)?,
                        "weight_deduct_value": r.get::<_, f64>(15)?,
                        "weight_deduct_mode": r.get::<_, String>(16)?,
                        "unit_price": r.get::<_, f64>(17)?,
                        "price_unit": r.get::<_, String>(18)?,
                        "money_deduct_value": r.get::<_, f64>(19)?,
                        "money_deduct_mode": r.get::<_, String>(20)?,
                        "weight_in": r.get::<_, f64>(21)?,
                        "weight_out": r.get::<_, f64>(22)?,
                        "net_weight": r.get::<_, f64>(23)?,
                        "weight_deduct_amount": r.get::<_, f64>(24)?,
                        "remaining_weight": r.get::<_, f64>(25)?,
                        "gross_amount": r.get::<_, f64>(26)?,
                        "money_deduct_amount": r.get::<_, f64>(27)?,
                        "net_amount": r.get::<_, f64>(28)?,
                        "remarks": r.get::<_, String>(29)?,
                        "payment_status": r.get::<_, String>(30)?,
                        "payment_method": r.get::<_, String>(31)?,
                        "payment_reference": r.get::<_, String>(32)?,
                        "paid_at": r.get::<_, Option<String>>(33)?,
                        "paid_by": r.get::<_, Option<String>>(34)?,
                        "void_reason": r.get::<_, Option<String>>(35)?,
                        "voided_by": r.get::<_, Option<String>>(36)?,
                        "voided_at": r.get::<_, Option<String>>(37)?,
                        "created_by": r.get::<_, String>(38)?,
                        "created_at": r.get::<_, String>(39)?,
                        "updated_at": r.get::<_, String>(40)?,
                        "version": r.get::<_, i64>(41)?,
                        "origin_device_id": device_id,
                    }
                }))
            })?;
            for item in iter {
                rows.push(item?);
            }
        }
        "stock_movements" => {
            let mut stmt = conn.prepare(
                "SELECT sm.uuid, w.uuid, sm.warehouse_name_snapshot, p.uuid, sm.product_name_snapshot,
                        sm.product_category_snapshot, sm.movement_type, sm.quantity_kg,
                        sm.reference_no, sm.note, sm.created_by, sm.created_at
                 FROM stock_movements sm
                 LEFT JOIN warehouses w ON w.id = sm.warehouse_id
                 LEFT JOIN products p ON p.id = sm.product_id
                 ORDER BY sm.id ASC",
            )?;
            let iter = stmt.query_map([], |r| {
                let uuid: String = r.get(0)?;
                Ok(json!({
                    "uuid": uuid,
                    "payload": {
                        "warehouse_id": r.get::<_, Option<String>>(1)?,
                        "warehouse_name_snapshot": r.get::<_, String>(2)?,
                        "product_id": r.get::<_, Option<String>>(3)?,
                        "product_name_snapshot": r.get::<_, String>(4)?,
                        "product_category_snapshot": r.get::<_, String>(5)?,
                        "movement_type": r.get::<_, String>(6)?,
                        "quantity_kg": r.get::<_, f64>(7)?,
                        "reference_no": r.get::<_, String>(8)?,
                        "note": r.get::<_, String>(9)?,
                        "created_by": r.get::<_, String>(10)?,
                        "created_at": r.get::<_, String>(11)?,
                        "origin_device_id": device_id,
                    }
                }))
            })?;
            for item in iter {
                rows.push(item?);
            }
        }
        "milling_batches" => {
            let mut stmt = conn.prepare(
                "SELECT uuid, batch_no, status, started_at, completed_at, total_input_kg, total_output_kg,
                        milled_rice_kg, loss_kg, loss_percent, yield_percent, milled_rice_percent,
                        remarks, void_reason, voided_by, voided_at, created_by, created_at,
                        COALESCE(updated_at, created_at), COALESCE(version, 1)
                 FROM milling_batches ORDER BY id ASC",
            )?;
            let iter = stmt.query_map([], |r| {
                let uuid: String = r.get(0)?;
                Ok(json!({
                    "uuid": uuid,
                    "payload": {
                        "batch_no": r.get::<_, String>(1)?,
                        "status": r.get::<_, String>(2)?,
                        "started_at": r.get::<_, String>(3)?,
                        "completed_at": r.get::<_, Option<String>>(4)?,
                        "total_input_kg": r.get::<_, f64>(5)?,
                        "total_output_kg": r.get::<_, f64>(6)?,
                        "milled_rice_kg": r.get::<_, f64>(7)?,
                        "loss_kg": r.get::<_, f64>(8)?,
                        "loss_percent": r.get::<_, f64>(9)?,
                        "yield_percent": r.get::<_, f64>(10)?,
                        "milled_rice_percent": r.get::<_, f64>(11)?,
                        "remarks": r.get::<_, String>(12)?,
                        "void_reason": r.get::<_, Option<String>>(13)?,
                        "voided_by": r.get::<_, Option<String>>(14)?,
                        "voided_at": r.get::<_, Option<String>>(15)?,
                        "created_by": r.get::<_, String>(16)?,
                        "created_at": r.get::<_, String>(17)?,
                        "updated_at": r.get::<_, String>(18)?,
                        "version": r.get::<_, i64>(19)?,
                        "origin_device_id": device_id,
                    }
                }))
            })?;
            for item in iter {
                rows.push(item?);
            }
        }
        "milling_revisions" => {
            let mut stmt = conn.prepare(
                "SELECT r.uuid, b.uuid, r.revision_no, r.reason, r.summary_note,
                        r.before_json, r.after_json, r.edited_by, r.edited_at
                 FROM milling_revisions r
                 JOIN milling_batches b ON b.id = r.batch_id
                 ORDER BY r.id ASC",
            )?;
            let iter = stmt.query_map([], |r| {
                let uuid: String = r.get(0)?;
                let b_str: String = r.get(5)?;
                let a_str: String = r.get(6)?;
                Ok(json!({
                    "uuid": uuid,
                    "payload": {
                        "batch_id": r.get::<_, String>(1)?,
                        "revision_no": r.get::<_, i64>(2)?,
                        "reason": r.get::<_, String>(3)?,
                        "summary_note": r.get::<_, String>(4)?,
                        "before_json": serde_json::from_str::<Value>(&b_str).unwrap_or(json!({})),
                        "after_json": serde_json::from_str::<Value>(&a_str).unwrap_or(json!({})),
                        "edited_by": r.get::<_, String>(7)?,
                        "edited_at": r.get::<_, String>(8)?,
                        "origin_device_id": device_id,
                    }
                }))
            })?;
            for item in iter {
                rows.push(item?);
            }
        }
        "audit_logs" => {
            let mut stmt = conn.prepare(
                "SELECT a.uuid, u.uuid, a.username, a.action, a.entity_type, a.entity_id,
                        a.before_json, a.after_json, a.created_at
                 FROM audit_logs a LEFT JOIN users u ON u.id = a.user_id ORDER BY a.id ASC",
            )?;
            let iter = stmt.query_map([], |r| {
                let uuid: String = r.get(0)?;
                let before_raw: Option<String> = r.get(6)?;
                let after_raw: Option<String> = r.get(7)?;
                Ok(json!({
                    "uuid": uuid,
                    "payload": {
                        "user_id": r.get::<_, Option<String>>(1)?,
                        "username": r.get::<_, String>(2)?,
                        "action": r.get::<_, String>(3)?,
                        "entity_type": r.get::<_, String>(4)?,
                        "entity_id": r.get::<_, String>(5)?,
                        "before_json": before_raw.as_deref().and_then(|s| serde_json::from_str::<Value>(s).ok()),
                        "after_json": after_raw.as_deref().and_then(|s| serde_json::from_str::<Value>(s).ok()),
                        "created_at": r.get::<_, String>(8)?,
                        "origin_device_id": device_id,
                    }
                }))
            })?;
            for item in iter {
                rows.push(item?);
            }
        }
        _ => {}
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{open_connection, AppPaths};
    use std::env;

    #[test]
    fn test_preflight_validator_and_parity_comparison() {
        let tmp = env::temp_dir().join(format!("therice_mig_{}", Uuid::now_v7().simple()));
        let paths = AppPaths::initialize(tmp.clone()).unwrap();
        let conn = open_connection(&paths.db_path).unwrap();

        conn.execute(
            "INSERT INTO warehouses (code, name, location, capacity_tons, is_active, created_at)
             VALUES ('WH01', 'โกดัง 1', '', 500, 1, '2026-12-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO companies (code, name, phone, address, tax_id, company_type, is_active, created_at)
             VALUES ('C01', 'ชาวนา ก.', '', '', '', 'supplier', 1, '2026-12-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO weigh_tickets (
                ticket_no, queue_code, transaction_type, status, license_plate,
                company_id, company_name_snapshot, product_name_snapshot,
                warehouse_id, warehouse_name_snapshot, time_in, net_weight, remaining_weight,
                net_amount, created_by, created_at, updated_at
             ) VALUES (
                'BUY-256912-0001', 'Q001', 'buy', 'completed', '80-1234',
                1, 'ชาวนา ก.', 'ข้าวเปลือก', 1, 'โกดัง 1', '2026-12-01T08:00:00Z',
                10000.0, 10000.0, 150000.0, 'admin', '2026-12-01T08:00:00Z', '2026-12-01T08:00:00Z'
             )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO stock_movements (
                warehouse_id, warehouse_name_snapshot, product_name_snapshot,
                movement_type, quantity_kg, reference_no, note, created_by, created_at
             ) VALUES (1, 'โกดัง 1', 'ข้าวเปลือก', 'in', 10000.0, 'BUY-256912-0001', '', 'admin', '2026-12-01T08:00:00Z')",
            [],
        )
        .unwrap();

        let report = run_preflight_check(&conn).unwrap();
        assert!(report.ready, "preflight errors: {:?}", report.errors);
        // 2 warehouses: default auto-seeded CUSTODY warehouse + WH01 inserted above
        assert_eq!(report.snapshot.counts.warehouses, 2);
        assert_eq!(report.snapshot.counts.weigh_tickets, 1);
        assert_eq!(report.snapshot.buy_count, 1);
        assert!((report.snapshot.buy_net_amount - 150000.0).abs() < 0.01);
        assert_eq!(report.snapshot.warehouses_stock.len(), 1);
        assert!((report.snapshot.warehouses_stock[0].total_kg - 10000.0).abs() < 0.01);

        // Exact parity match
        let matched = compare_parity(&report.snapshot, &report.snapshot);
        assert!(matched.matched);
        assert!(matched.diffs.is_empty());

        // Detect mismatch
        let mut drifted = report.snapshot.clone();
        drifted.buy_net_amount = 140000.0;
        let mismatched = compare_parity(&report.snapshot, &drifted);
        assert!(!mismatched.matched);
        assert_eq!(mismatched.diffs.len(), 1);

        drop(conn);
        let _ = std::fs::remove_dir_all(tmp);
    }
}
