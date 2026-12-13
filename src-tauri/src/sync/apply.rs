use std::collections::HashSet;
use std::path::Path;

use chrono::Local;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::Value;

use crate::db::with_transaction;
use crate::error::AppResult;
use crate::sync::client::CloudPullEvent;

/// Apply pulled Cloud sync events into local SQLite inside a single IMMEDIATE
/// transaction. Never writes to `sync_outbox` so pulled changes cannot echo back.
pub fn apply_pulled_events(
    conn: &mut Connection,
    logs_dir: &Path,
    events: &[CloudPullEvent],
    mill_id: &str,
) -> AppResult<Vec<String>> {
    if events.is_empty() {
        return Ok(Vec::new());
    }

    with_transaction(conn, logs_dir, "SYNC_APPLY_PULL", "sync_worker", |tx| {
        let mut touched = HashSet::new();
        for ev in events {
            let applied = match ev.entity_table.as_str() {
                "warehouses" => apply_warehouse(tx, ev, mill_id)?,
                "companies" => apply_company(tx, ev, mill_id)?,
                "products" => apply_product(tx, ev, mill_id)?,
                "weigh_tickets" => apply_weigh_ticket(tx, ev, mill_id)?,
                "stock_movements" => apply_stock_movement(tx, ev, mill_id)?,
                "milling_batches" => apply_milling_batch(tx, ev, mill_id)?,
                "app_settings" => apply_app_settings(tx, ev)?,
                "roles" => apply_role(tx, ev, mill_id)?,
                "users" => apply_user(tx, ev, mill_id)?,
                "audit_logs" => apply_audit_log(tx, ev, mill_id)?,
                _ => false,
            };
            if applied {
                touched.insert(ev.entity_table.clone());
            }
        }
        let mut list: Vec<String> = touched.into_iter().collect();
        list.sort();
        Ok(list)
    })
}

fn find_id_by_uuid(tx: &Transaction<'_>, table: &str, uuid: Option<&str>) -> AppResult<Option<i64>> {
    let Some(u) = uuid.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let sql = format!("SELECT id FROM {table} WHERE uuid = ?1 LIMIT 1");
    let id: Option<i64> = tx.query_row(&sql, params![u], |r| r.get(0)).optional()?;
    Ok(id)
}

fn apply_warehouse(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    let p = &ev.payload;
    let code = str_f(p, "code").unwrap_or_default().to_uppercase();
    let name = str_f(p, "name").unwrap_or_default();
    if code.is_empty() || name.is_empty() {
        return Ok(false);
    }
    let location = str_f(p, "location").unwrap_or_default();
    let capacity_tons = f64_f(p, "capacity_tons").unwrap_or(0.0);
    let is_active = if bool_f(p, "is_active").unwrap_or(true) { 1 } else { 0 };
    let version = i64_f(p, "version").unwrap_or(1);
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());
    let updated_at = str_f(p, "updated_at").unwrap_or_else(|| ev.created_at.clone());
    let now = Local::now().to_rfc3339();

    if let Some(id) = find_id_by_uuid(tx, "warehouses", Some(&ev.entity_uuid))? {
        tx.execute(
            "UPDATE warehouses
             SET code = ?1, name = ?2, location = ?3, capacity_tons = ?4, is_active = ?5,
                 mill_id = ?6, version = MAX(COALESCE(version, 1), ?7), updated_at = ?8,
                 synced_at = ?9, origin_device_id = ?10
             WHERE id = ?11",
            params![code, name, location, capacity_tons, is_active, mill_id, version, updated_at, now, ev.origin_device_id, id],
        )?;
    } else {
        tx.execute(
            "INSERT INTO warehouses (code, name, location, capacity_tons, is_active, created_at, uuid, mill_id, version, updated_at, synced_at, origin_device_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(code) DO UPDATE SET
                name = excluded.name, location = excluded.location, capacity_tons = excluded.capacity_tons,
                is_active = excluded.is_active, uuid = excluded.uuid, mill_id = excluded.mill_id,
                version = MAX(COALESCE(warehouses.version, 1), excluded.version),
                updated_at = excluded.updated_at, synced_at = excluded.synced_at,
                origin_device_id = excluded.origin_device_id",
            params![code, name, location, capacity_tons, is_active, created_at, ev.entity_uuid, mill_id, version, updated_at, now, ev.origin_device_id],
        )?;
    }
    Ok(true)
}

fn apply_company(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    let p = &ev.payload;
    let code = str_f(p, "code").unwrap_or_default().to_uppercase();
    let name = str_f(p, "name").unwrap_or_default();
    if code.is_empty() || name.is_empty() {
        return Ok(false);
    }
    let phone = str_f(p, "phone").unwrap_or_default();
    let address = str_f(p, "address").unwrap_or_default();
    let tax_id = str_f(p, "tax_id").unwrap_or_default();
    let company_type = str_f(p, "company_type").unwrap_or_else(|| "both".into());
    let is_active = if bool_f(p, "is_active").unwrap_or(true) { 1 } else { 0 };
    let version = i64_f(p, "version").unwrap_or(1);
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());
    let updated_at = str_f(p, "updated_at").unwrap_or_else(|| ev.created_at.clone());
    let now = Local::now().to_rfc3339();

    if let Some(id) = find_id_by_uuid(tx, "companies", Some(&ev.entity_uuid))? {
        tx.execute(
            "UPDATE companies
             SET code = ?1, name = ?2, phone = ?3, address = ?4, tax_id = ?5, company_type = ?6,
                 is_active = ?7, mill_id = ?8, version = MAX(COALESCE(version, 1), ?9),
                 updated_at = ?10, synced_at = ?11, origin_device_id = ?12
             WHERE id = ?13",
            params![code, name, phone, address, tax_id, company_type, is_active, mill_id, version, updated_at, now, ev.origin_device_id, id],
        )?;
    } else {
        tx.execute(
            "INSERT INTO companies (code, name, phone, address, tax_id, company_type, is_active, created_at, uuid, mill_id, version, updated_at, synced_at, origin_device_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(code) DO UPDATE SET
                name = excluded.name, phone = excluded.phone, address = excluded.address,
                tax_id = excluded.tax_id, company_type = excluded.company_type, is_active = excluded.is_active,
                uuid = excluded.uuid, mill_id = excluded.mill_id,
                version = MAX(COALESCE(companies.version, 1), excluded.version),
                updated_at = excluded.updated_at, synced_at = excluded.synced_at,
                origin_device_id = excluded.origin_device_id",
            params![code, name, phone, address, tax_id, company_type, is_active, created_at, ev.entity_uuid, mill_id, version, updated_at, now, ev.origin_device_id],
        )?;
    }
    Ok(true)
}

fn apply_product(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    let p = &ev.payload;
    let code = str_f(p, "code").unwrap_or_default().to_uppercase();
    let name = str_f(p, "name").unwrap_or_default();
    if code.is_empty() || name.is_empty() {
        return Ok(false);
    }
    let category = str_f(p, "category").unwrap_or_else(|| "paddy".into());
    let default_price = f64_f(p, "default_price").unwrap_or(0.0);
    let default_price_unit = str_f(p, "default_price_unit").unwrap_or_else(|| "kg".into());
    let default_wh_id = find_id_by_uuid(tx, "warehouses", str_f(p, "default_warehouse_id").as_deref())?;
    let is_active = if bool_f(p, "is_active").unwrap_or(true) { 1 } else { 0 };
    let version = i64_f(p, "version").unwrap_or(1);
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());
    let updated_at = str_f(p, "updated_at").unwrap_or_else(|| ev.created_at.clone());
    let now = Local::now().to_rfc3339();

    if let Some(id) = find_id_by_uuid(tx, "products", Some(&ev.entity_uuid))? {
        tx.execute(
            "UPDATE products
             SET code = ?1, name = ?2, category = ?3, default_price = ?4, default_price_unit = ?5,
                 default_warehouse_id = ?6, is_active = ?7, mill_id = ?8,
                 version = MAX(COALESCE(version, 1), ?9), updated_at = ?10, synced_at = ?11,
                 origin_device_id = ?12
             WHERE id = ?13",
            params![code, name, category, default_price, default_price_unit, default_wh_id, is_active, mill_id, version, updated_at, now, ev.origin_device_id, id],
        )?;
    } else {
        tx.execute(
            "INSERT INTO products (code, name, category, default_price, default_price_unit, default_warehouse_id, is_active, created_at, uuid, mill_id, version, updated_at, synced_at, origin_device_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(code) DO UPDATE SET
                name = excluded.name, category = excluded.category, default_price = excluded.default_price,
                default_price_unit = excluded.default_price_unit, default_warehouse_id = excluded.default_warehouse_id,
                is_active = excluded.is_active, uuid = excluded.uuid, mill_id = excluded.mill_id,
                version = MAX(COALESCE(products.version, 1), excluded.version),
                updated_at = excluded.updated_at, synced_at = excluded.synced_at,
                origin_device_id = excluded.origin_device_id",
            params![code, name, category, default_price, default_price_unit, default_wh_id, is_active, created_at, ev.entity_uuid, mill_id, version, updated_at, now, ev.origin_device_id],
        )?;
    }
    Ok(true)
}

fn apply_weigh_ticket(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    let p = &ev.payload;
    let ticket_no = str_f(p, "ticket_no").unwrap_or_default();
    if ticket_no.is_empty() {
        return Ok(false);
    }
    let company_id = find_id_by_uuid(tx, "companies", str_f(p, "company_id").as_deref())?;
    let product_id = find_id_by_uuid(tx, "products", str_f(p, "product_id").as_deref())?;
    let warehouse_id = find_id_by_uuid(tx, "warehouses", str_f(p, "warehouse_id").as_deref())?;
    let now = Local::now().to_rfc3339();
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());
    let updated_at = str_f(p, "updated_at").unwrap_or_else(|| ev.created_at.clone());
    let version = i64_f(p, "version").unwrap_or(1);

    let existing_id = find_id_by_uuid(tx, "weigh_tickets", Some(&ev.entity_uuid))?.or_else(|| {
        tx.query_row(
            "SELECT id FROM weigh_tickets WHERE ticket_no = ?1 LIMIT 1",
            params![ticket_no],
            |r| r.get(0),
        )
        .ok()
    });

    if let Some(id) = existing_id {
        tx.execute(
            "UPDATE weigh_tickets SET
                queue_code = ?1, status = ?2, license_plate = ?3,
                company_id = ?4, company_name_snapshot = ?5,
                product_id = ?6, product_name_snapshot = ?7, product_category_snapshot = ?8,
                warehouse_id = ?9, warehouse_name_snapshot = ?10,
                time_in = ?11, time_out = ?12,
                weight_deduct_value = ?13, weight_deduct_mode = ?14,
                unit_price = ?15, price_unit = ?16,
                money_deduct_value = ?17, money_deduct_mode = ?18,
                weight_in = ?19, weight_out = ?20, net_weight = ?21,
                weight_deduct_amount = ?22, remaining_weight = ?23,
                gross_amount = ?24, money_deduct_amount = ?25, net_amount = ?26,
                remarks = ?27, payment_status = ?28, payment_method = ?29,
                payment_reference = ?30, paid_at = ?31, paid_by = ?32,
                void_reason = ?33, voided_by = ?34, voided_at = ?35,
                uuid = ?36, mill_id = ?37, version = MAX(COALESCE(version, 1), ?38),
                updated_at = ?39, synced_at = ?40, origin_device_id = ?41
             WHERE id = ?42",
            params![
                str_f(p, "queue_code").unwrap_or_default(),
                str_f(p, "status").unwrap_or_else(|| "pending_out".into()),
                str_f(p, "license_plate").unwrap_or_default(),
                company_id,
                str_f(p, "company_name_snapshot").unwrap_or_default(),
                product_id,
                str_f(p, "product_name_snapshot").unwrap_or_default(),
                str_f(p, "product_category_snapshot").unwrap_or_else(|| "paddy".into()),
                warehouse_id,
                str_f(p, "warehouse_name_snapshot").unwrap_or_default(),
                str_f(p, "time_in").unwrap_or_else(|| created_at.clone()),
                str_f(p, "time_out"),
                f64_f(p, "weight_deduct_value").unwrap_or(0.0),
                str_f(p, "weight_deduct_mode").unwrap_or_else(|| "percent".into()),
                f64_f(p, "unit_price").unwrap_or(0.0),
                str_f(p, "price_unit").unwrap_or_else(|| "kg".into()),
                f64_f(p, "money_deduct_value").unwrap_or(0.0),
                str_f(p, "money_deduct_mode").unwrap_or_else(|| "flat".into()),
                f64_f(p, "weight_in").unwrap_or(0.0),
                f64_f(p, "weight_out").unwrap_or(0.0),
                f64_f(p, "net_weight").unwrap_or(0.0),
                f64_f(p, "weight_deduct_amount").unwrap_or(0.0),
                f64_f(p, "remaining_weight").unwrap_or(0.0),
                f64_f(p, "gross_amount").unwrap_or(0.0),
                f64_f(p, "money_deduct_amount").unwrap_or(0.0),
                f64_f(p, "net_amount").unwrap_or(0.0),
                str_f(p, "remarks").unwrap_or_default(),
                str_f(p, "payment_status").unwrap_or_else(|| "unpaid".into()),
                str_f(p, "payment_method").unwrap_or_default(),
                str_f(p, "payment_reference").unwrap_or_default(),
                str_f(p, "paid_at"),
                str_f(p, "paid_by"),
                str_f(p, "void_reason"),
                str_f(p, "voided_by"),
                str_f(p, "voided_at"),
                ev.entity_uuid,
                mill_id,
                version,
                updated_at,
                now,
                ev.origin_device_id,
                id
            ],
        )?;
    } else {
        tx.execute(
            "INSERT INTO weigh_tickets (
                ticket_no, queue_code, transaction_type, status, license_plate,
                company_id, company_name_snapshot, product_id, product_name_snapshot, product_category_snapshot,
                warehouse_id, warehouse_name_snapshot, time_in, time_out,
                weight_deduct_value, weight_deduct_mode, unit_price, price_unit,
                money_deduct_value, money_deduct_mode,
                weight_in, weight_out, net_weight, weight_deduct_amount, remaining_weight,
                gross_amount, money_deduct_amount, net_amount, remarks,
                payment_status, payment_method, payment_reference, paid_at, paid_by,
                void_reason, voided_by, voided_at, created_by, created_at, updated_at,
                uuid, mill_id, version, synced_at, origin_device_id
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5,
                ?6, ?7, ?8, ?9, ?10,
                ?11, ?12, ?13, ?14,
                ?15, ?16, ?17, ?18,
                ?19, ?20,
                ?21, ?22, ?23, ?24, ?25,
                ?26, ?27, ?28, ?29,
                ?30, ?31, ?32, ?33, ?34,
                ?35, ?36, ?37, ?38, ?39, ?40,
                ?41, ?42, ?43, ?44, ?45
             )",
            params![
                ticket_no,
                str_f(p, "queue_code").unwrap_or_default(),
                str_f(p, "transaction_type").unwrap_or_else(|| "buy".into()),
                str_f(p, "status").unwrap_or_else(|| "pending_out".into()),
                str_f(p, "license_plate").unwrap_or_default(),
                company_id,
                str_f(p, "company_name_snapshot").unwrap_or_default(),
                product_id,
                str_f(p, "product_name_snapshot").unwrap_or_default(),
                str_f(p, "product_category_snapshot").unwrap_or_else(|| "paddy".into()),
                warehouse_id,
                str_f(p, "warehouse_name_snapshot").unwrap_or_default(),
                str_f(p, "time_in").unwrap_or_else(|| created_at.clone()),
                str_f(p, "time_out"),
                f64_f(p, "weight_deduct_value").unwrap_or(0.0),
                str_f(p, "weight_deduct_mode").unwrap_or_else(|| "percent".into()),
                f64_f(p, "unit_price").unwrap_or(0.0),
                str_f(p, "price_unit").unwrap_or_else(|| "kg".into()),
                f64_f(p, "money_deduct_value").unwrap_or(0.0),
                str_f(p, "money_deduct_mode").unwrap_or_else(|| "flat".into()),
                f64_f(p, "weight_in").unwrap_or(0.0),
                f64_f(p, "weight_out").unwrap_or(0.0),
                f64_f(p, "net_weight").unwrap_or(0.0),
                f64_f(p, "weight_deduct_amount").unwrap_or(0.0),
                f64_f(p, "remaining_weight").unwrap_or(0.0),
                f64_f(p, "gross_amount").unwrap_or(0.0),
                f64_f(p, "money_deduct_amount").unwrap_or(0.0),
                f64_f(p, "net_amount").unwrap_or(0.0),
                str_f(p, "remarks").unwrap_or_default(),
                str_f(p, "payment_status").unwrap_or_else(|| "unpaid".into()),
                str_f(p, "payment_method").unwrap_or_default(),
                str_f(p, "payment_reference").unwrap_or_default(),
                str_f(p, "paid_at"),
                str_f(p, "paid_by"),
                str_f(p, "void_reason"),
                str_f(p, "voided_by"),
                str_f(p, "voided_at"),
                str_f(p, "created_by").unwrap_or_else(|| "sync".into()),
                created_at,
                updated_at,
                ev.entity_uuid,
                mill_id,
                version,
                now,
                ev.origin_device_id
            ],
        )?;
    }
    Ok(true)
}

fn apply_stock_movement(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    if find_id_by_uuid(tx, "stock_movements", Some(&ev.entity_uuid))?.is_some() {
        return Ok(false);
    }
    let p = &ev.payload;
    let Some(wh_id) = find_id_by_uuid(tx, "warehouses", str_f(p, "warehouse_id").as_deref())?
        .or_else(|| tx.query_row("SELECT id FROM warehouses ORDER BY id ASC LIMIT 1", [], |r| r.get(0)).ok())
    else {
        return Ok(false);
    };
    let product_id = find_id_by_uuid(tx, "products", str_f(p, "product_id").as_deref())?;
    let now = Local::now().to_rfc3339();
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());

    tx.execute(
        "INSERT INTO stock_movements (
            warehouse_id, warehouse_name_snapshot, product_id, product_name_snapshot,
            product_category_snapshot, movement_type, quantity_kg, reference_no, note,
            created_by, created_at, uuid, mill_id, synced_at, origin_device_id
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            wh_id,
            str_f(p, "warehouse_name_snapshot").unwrap_or_default(),
            product_id,
            str_f(p, "product_name_snapshot").unwrap_or_default(),
            str_f(p, "product_category_snapshot").unwrap_or_else(|| "paddy".into()),
            str_f(p, "movement_type").unwrap_or_else(|| "adjust".into()),
            f64_f(p, "quantity_kg").unwrap_or(0.0),
            str_f(p, "reference_no").unwrap_or_default(),
            str_f(p, "note").unwrap_or_default(),
            str_f(p, "created_by").unwrap_or_else(|| "sync".into()),
            created_at,
            ev.entity_uuid,
            mill_id,
            now,
            ev.origin_device_id
        ],
    )?;
    Ok(true)
}

fn apply_milling_batch(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    let p = &ev.payload;
    let batch_no = str_f(p, "batch_no").unwrap_or_default();
    if batch_no.is_empty() {
        return Ok(false);
    }
    let now = Local::now().to_rfc3339();
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());
    let updated_at = str_f(p, "updated_at").unwrap_or_else(|| ev.created_at.clone());
    let version = i64_f(p, "version").unwrap_or(1);

    let existing_id = find_id_by_uuid(tx, "milling_batches", Some(&ev.entity_uuid))?.or_else(|| {
        tx.query_row(
            "SELECT id FROM milling_batches WHERE batch_no = ?1 LIMIT 1",
            params![batch_no],
            |r| r.get(0),
        )
        .ok()
    });

    if let Some(id) = existing_id {
        tx.execute(
            "UPDATE milling_batches SET
                status = ?1, completed_at = ?2, total_input_kg = ?3, total_output_kg = ?4,
                milled_rice_kg = ?5, loss_kg = ?6, loss_percent = ?7, yield_percent = ?8,
                milled_rice_percent = ?9, remarks = ?10, void_reason = ?11, voided_by = ?12,
                voided_at = ?13, uuid = ?14, mill_id = ?15, version = MAX(COALESCE(version, 1), ?16),
                updated_at = ?17, synced_at = ?18, origin_device_id = ?19
             WHERE id = ?20",
            params![
                str_f(p, "status").unwrap_or_else(|| "in_progress".into()),
                str_f(p, "completed_at"),
                f64_f(p, "total_input_kg").unwrap_or(0.0),
                f64_f(p, "total_output_kg").unwrap_or(0.0),
                f64_f(p, "milled_rice_kg").unwrap_or(0.0),
                f64_f(p, "loss_kg").unwrap_or(0.0),
                f64_f(p, "loss_percent").unwrap_or(0.0),
                f64_f(p, "yield_percent").unwrap_or(0.0),
                f64_f(p, "milled_rice_percent").unwrap_or(0.0),
                str_f(p, "remarks").unwrap_or_default(),
                str_f(p, "void_reason"),
                str_f(p, "voided_by"),
                str_f(p, "voided_at"),
                ev.entity_uuid,
                mill_id,
                version,
                updated_at,
                now,
                ev.origin_device_id,
                id
            ],
        )?;
    } else {
        tx.execute(
            "INSERT INTO milling_batches (
                batch_no, status, started_at, completed_at, total_input_kg, total_output_kg,
                milled_rice_kg, loss_kg, loss_percent, yield_percent, milled_rice_percent,
                remarks, void_reason, voided_by, voided_at, created_by, created_at, updated_at,
                uuid, mill_id, version, synced_at, origin_device_id
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11,
                ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23
             )",
            params![
                batch_no,
                str_f(p, "status").unwrap_or_else(|| "in_progress".into()),
                str_f(p, "started_at").unwrap_or_else(|| created_at.clone()),
                str_f(p, "completed_at"),
                f64_f(p, "total_input_kg").unwrap_or(0.0),
                f64_f(p, "total_output_kg").unwrap_or(0.0),
                f64_f(p, "milled_rice_kg").unwrap_or(0.0),
                f64_f(p, "loss_kg").unwrap_or(0.0),
                f64_f(p, "loss_percent").unwrap_or(0.0),
                f64_f(p, "yield_percent").unwrap_or(0.0),
                f64_f(p, "milled_rice_percent").unwrap_or(0.0),
                str_f(p, "remarks").unwrap_or_default(),
                str_f(p, "void_reason"),
                str_f(p, "voided_by"),
                str_f(p, "voided_at"),
                str_f(p, "created_by").unwrap_or_else(|| "sync".into()),
                created_at,
                updated_at,
                ev.entity_uuid,
                mill_id,
                version,
                now,
                ev.origin_device_id
            ],
        )?;
    }
    Ok(true)
}

fn apply_app_settings(tx: &Transaction<'_>, ev: &CloudPullEvent) -> AppResult<bool> {
    let p = &ev.payload;
    let keys = [
        "mill_name",
        "mill_address",
        "mill_phone",
        "mill_tax_id",
        "buy_prefix",
        "sell_prefix",
        "rounding_mode",
        "default_paper_size",
        "queue_slip_width",
        "sig_weigher_name",
        "sig_payer_name",
        "sig_receiver_name",
    ];
    for k in keys {
        if let Some(v) = str_f(p, k) {
            tx.execute(
                "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![k, v],
            )?;
        }
    }
    for bk in ["auto_open_queue_slip", "allow_manual_signer_edit"] {
        if let Some(b) = bool_f(p, bk) {
            tx.execute(
                "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![bk, if b { "true" } else { "false" }],
            )?;
        }
    }
    Ok(true)
}

fn apply_role(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    let p = &ev.payload;
    let code = str_f(p, "code").unwrap_or_default();
    let name = str_f(p, "name").unwrap_or_default();
    if code.is_empty() || name.is_empty() {
        return Ok(false);
    }
    let description = str_f(p, "description").unwrap_or_default();
    let is_system = if bool_f(p, "is_system").unwrap_or(false) { 1 } else { 0 };
    let is_super_admin = if bool_f(p, "is_super_admin").unwrap_or(false) { 1 } else { 0 };
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());
    let updated_at = str_f(p, "updated_at").unwrap_or_else(|| ev.created_at.clone());
    let now = Local::now().to_rfc3339();

    tx.execute(
        "INSERT INTO roles (code, name, description, is_system, is_super_admin, created_at, updated_at, uuid, mill_id, synced_at, origin_device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(code) DO UPDATE SET
            name = excluded.name, description = excluded.description,
            updated_at = excluded.updated_at, uuid = excluded.uuid, mill_id = excluded.mill_id,
            synced_at = excluded.synced_at, origin_device_id = excluded.origin_device_id",
        params![code, name, description, is_system, is_super_admin, created_at, updated_at, ev.entity_uuid, mill_id, now, ev.origin_device_id],
    )?;

    if let Some(perms) = p.get("permissions").and_then(|v| v.as_array()) {
        if let Ok(role_id) = tx.query_row::<i64, _, _>(
            "SELECT id FROM roles WHERE code = ?1",
            params![code],
            |r| r.get(0),
        ) {
            tx.execute("DELETE FROM role_permissions WHERE role_id = ?1", params![role_id])?;
            for perm in perms.iter().filter_map(|v| v.as_str()) {
                tx.execute(
                    "INSERT OR IGNORE INTO role_permissions (role_id, permission_key) VALUES (?1, ?2)",
                    params![role_id, perm],
                )?;
            }
        }
    }
    Ok(true)
}

fn apply_user(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    let p = &ev.payload;
    let username = str_f(p, "username").unwrap_or_default().to_lowercase();
    let password_hash = str_f(p, "password_hash").unwrap_or_default();
    let full_name = str_f(p, "full_name").unwrap_or_default();
    if username.is_empty() || password_hash.is_empty() {
        return Ok(false);
    }
    let role = str_f(p, "role").unwrap_or_else(|| "operator".into());
    let role_id = find_id_by_uuid(tx, "roles", str_f(p, "role_id").as_deref())?;
    let is_active = if bool_f(p, "is_active").unwrap_or(true) { 1 } else { 0 };
    let must_change = if bool_f(p, "must_change_password").unwrap_or(false) { 1 } else { 0 };
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());
    let updated_at = str_f(p, "updated_at").unwrap_or_else(|| ev.created_at.clone());
    let now = Local::now().to_rfc3339();

    tx.execute(
        "INSERT INTO users (username, password_hash, full_name, role, role_id, is_active, must_change_password, created_at, uuid, mill_id, updated_at, synced_at, origin_device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
         ON CONFLICT(username) DO UPDATE SET
            password_hash = excluded.password_hash, full_name = excluded.full_name,
            role = excluded.role, role_id = COALESCE(excluded.role_id, users.role_id),
            is_active = excluded.is_active, must_change_password = excluded.must_change_password,
            uuid = excluded.uuid, mill_id = excluded.mill_id, updated_at = excluded.updated_at,
            synced_at = excluded.synced_at, origin_device_id = excluded.origin_device_id",
        params![username, password_hash, full_name, role, role_id, is_active, must_change, created_at, ev.entity_uuid, mill_id, updated_at, now, ev.origin_device_id],
    )?;
    Ok(true)
}

fn apply_audit_log(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    if find_id_by_uuid(tx, "audit_logs", Some(&ev.entity_uuid))?.is_some() {
        return Ok(false);
    }
    let p = &ev.payload;
    let user_id = find_id_by_uuid(tx, "users", str_f(p, "user_id").as_deref())?.unwrap_or(0);
    let before_json = p.get("before_json").filter(|v| !v.is_null()).map(|v| v.to_string());
    let after_json = p.get("after_json").filter(|v| !v.is_null()).map(|v| v.to_string());
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());
    let now = Local::now().to_rfc3339();

    tx.execute(
        "INSERT INTO audit_logs (user_id, username, action, entity_type, entity_id, before_json, after_json, created_at, uuid, mill_id, synced_at, origin_device_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            user_id,
            str_f(p, "username").unwrap_or_else(|| "sync".into()),
            str_f(p, "action").unwrap_or_else(|| "SYNC".into()),
            str_f(p, "entity_type").unwrap_or_default(),
            str_f(p, "entity_id").unwrap_or_default(),
            before_json,
            after_json,
            created_at,
            ev.entity_uuid,
            mill_id,
            now,
            ev.origin_device_id
        ],
    )?;
    Ok(true)
}

fn str_f(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(|x| x.as_str()).map(|s| s.to_string())
}
fn f64_f(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(|x| {
        x.as_f64()
            .or_else(|| x.as_str().and_then(|s| s.parse::<f64>().ok()))
    })
}
fn i64_f(v: &Value, k: &str) -> Option<i64> {
    v.get(k).and_then(|x| x.as_i64())
}
fn bool_f(v: &Value, k: &str) -> Option<bool> {
    v.get(k)
        .and_then(|x| x.as_bool().or_else(|| x.as_i64().map(|n| n != 0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{open_connection, AppPaths};
    use serde_json::json;
    use std::env;
    use uuid::Uuid;

    #[test]
    fn test_apply_pulled_events_upserts_without_echoing_outbox() {
        let tmp = env::temp_dir().join(format!("therice_pull_{}", Uuid::now_v7().simple()));
        let paths = AppPaths::initialize(tmp.clone()).unwrap();
        let mut conn = open_connection(&paths.db_path).unwrap();

        let mill_id = Uuid::now_v7().to_string();
        conn.execute(
            "UPDATE device_config SET mode = 'online', mill_id = ?1, device_id = 'dev-s2', station_code = 'S2' WHERE id = 1",
            params![mill_id],
        )
        .unwrap();

        let wh_uuid = Uuid::now_v7().to_string();
        let comp_uuid = Uuid::now_v7().to_string();
        let prod_uuid = Uuid::now_v7().to_string();
        let ticket_uuid = Uuid::now_v7().to_string();

        let events = vec![
            CloudPullEvent {
                seq: 1,
                event_id: Uuid::now_v7().to_string(),
                entity_table: "warehouses".into(),
                entity_uuid: wh_uuid.clone(),
                operation: "insert".into(),
                payload: json!({ "code": "WH01", "name": "โกดัง 1", "capacity_tons": 500.0 }),
                origin_device_id: "dev-s1".into(),
                created_at: "2026-12-13T08:00:00Z".into(),
            },
            CloudPullEvent {
                seq: 2,
                event_id: Uuid::now_v7().to_string(),
                entity_table: "companies".into(),
                entity_uuid: comp_uuid.clone(),
                operation: "insert".into(),
                payload: json!({ "code": "C001", "name": "ชาวนา ก.", "company_type": "supplier" }),
                origin_device_id: "dev-s1".into(),
                created_at: "2026-12-13T08:00:00Z".into(),
            },
            CloudPullEvent {
                seq: 3,
                event_id: Uuid::now_v7().to_string(),
                entity_table: "products".into(),
                entity_uuid: prod_uuid.clone(),
                operation: "insert".into(),
                payload: json!({ "code": "P001", "name": "ข้าวเปลือก", "category": "paddy", "default_warehouse_id": wh_uuid }),
                origin_device_id: "dev-s1".into(),
                created_at: "2026-12-13T08:00:00Z".into(),
            },
            CloudPullEvent {
                seq: 4,
                event_id: Uuid::now_v7().to_string(),
                entity_table: "weigh_tickets".into(),
                entity_uuid: ticket_uuid.clone(),
                operation: "insert".into(),
                payload: json!({
                    "ticket_no": "BUY-S1-256912-0001",
                    "queue_code": "S1-Q001",
                    "transaction_type": "buy",
                    "status": "completed",
                    "license_plate": "80-1234",
                    "company_id": comp_uuid,
                    "company_name_snapshot": "ชาวนา ก.",
                    "product_id": prod_uuid,
                    "product_name_snapshot": "ข้าวเปลือก",
                    "warehouse_id": wh_uuid,
                    "warehouse_name_snapshot": "โกดัง 1",
                    "net_weight": 10000.0,
                    "remaining_weight": 10000.0,
                    "net_amount": 150000.0,
                    "payment_status": "unpaid",
                    "created_by": "admin",
                    "version": 2
                }),
                origin_device_id: "dev-s1".into(),
                created_at: "2026-12-13T08:05:00Z".into(),
            },
        ];

        let touched = apply_pulled_events(&mut conn, &paths.logs_dir, &events, &mill_id).unwrap();
        assert_eq!(touched.len(), 4);

        let ticket_no: String = conn
            .query_row(
                "SELECT ticket_no FROM weigh_tickets WHERE uuid = ?1",
                params![ticket_uuid],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(ticket_no, "BUY-S1-256912-0001");

        // Must NOT re-enqueue into sync_outbox!
        let outbox_cnt: i64 = conn
            .query_row("SELECT COUNT(*) FROM sync_outbox", [], |r| r.get(0))
            .unwrap();
        assert_eq!(outbox_cnt, 0);

        drop(conn);
        let _ = std::fs::remove_dir_all(tmp);
    }
}
