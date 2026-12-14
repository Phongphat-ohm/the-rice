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
                "custom_milling_customers" => apply_cm_customer(tx, ev, mill_id)?,
                "custom_milling_orders" => apply_cm_order(tx, ev, mill_id)?,
                "custom_milling_runs" => apply_cm_run(tx, ev, mill_id)?,
                "custom_milling_bags" => apply_cm_bag(tx, ev, mill_id)?,
                "custom_milling_run_orders" => apply_cm_run_order(tx, ev, mill_id)?,
                "custom_milling_byproducts" => apply_cm_byproduct(tx, ev, mill_id)?,
                "custom_milling_pickups" => apply_cm_pickup(tx, ev, mill_id)?,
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
    let run_id = find_id_by_uuid(tx, "custom_milling_runs", str_f(p, "run_id").as_deref())?;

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
                run_id = COALESCE(?1, run_id),
                status = ?2, completed_at = ?3, total_input_kg = ?4, total_output_kg = ?5,
                milled_rice_kg = ?6, loss_kg = ?7, loss_percent = ?8, yield_percent = ?9,
                milled_rice_percent = ?10, remarks = ?11, void_reason = ?12, voided_by = ?13,
                voided_at = ?14, uuid = ?15, mill_id = ?16, version = MAX(COALESCE(version, 1), ?17),
                updated_at = ?18, synced_at = ?19, origin_device_id = ?20
             WHERE id = ?21",
            params![
                run_id,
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
                run_id, batch_no, status, started_at, completed_at, total_input_kg, total_output_kg,
                milled_rice_kg, loss_kg, loss_percent, yield_percent, milled_rice_percent,
                remarks, void_reason, voided_by, voided_at, created_by, created_at, updated_at,
                uuid, mill_id, version, synced_at, origin_device_id
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24
             )",
            params![
                run_id,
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

fn apply_cm_customer(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    let p = &ev.payload;
    let full_name = str_f(p, "full_name").unwrap_or_default();
    if full_name.is_empty() {
        return Ok(false);
    }
    let phone = str_f(p, "phone").unwrap_or_default();
    let phone_norm = str_f(p, "phone_normalized")
        .unwrap_or_else(|| phone.chars().filter(|c| c.is_ascii_digit()).collect());
    let address = str_f(p, "address").unwrap_or_default();
    let note = str_f(p, "note").unwrap_or_default();
    let is_active = if bool_f(p, "is_active").unwrap_or(true) { 1 } else { 0 };
    let version = i64_f(p, "version").unwrap_or(1);
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());
    let updated_at = str_f(p, "updated_at").unwrap_or_else(|| ev.created_at.clone());
    let now = Local::now().to_rfc3339();

    if let Some(id) = find_id_by_uuid(tx, "custom_milling_customers", Some(&ev.entity_uuid))? {
        tx.execute(
            "UPDATE custom_milling_customers
             SET full_name = ?1, phone = ?2, phone_normalized = ?3, address = ?4, note = ?5,
                 is_active = ?6, mill_id = ?7, version = MAX(COALESCE(version, 1), ?8),
                 updated_at = ?9, synced_at = ?10, origin_device_id = ?11
             WHERE id = ?12",
            params![full_name, phone, phone_norm, address, note, is_active, mill_id, version, updated_at, now, ev.origin_device_id, id],
        )?;
    } else {
        tx.execute(
            "INSERT INTO custom_milling_customers (
                full_name, phone, phone_normalized, address, note, is_active, created_at,
                uuid, mill_id, version, updated_at, synced_at, origin_device_id
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![full_name, phone, phone_norm, address, note, is_active, created_at, ev.entity_uuid, mill_id, version, updated_at, now, ev.origin_device_id],
        )?;
    }
    Ok(true)
}

fn apply_cm_order(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    let p = &ev.payload;
    let order_no = str_f(p, "order_no").unwrap_or_default();
    let public_token = str_f(p, "public_token").unwrap_or_default();
    if order_no.is_empty() || public_token.is_empty() {
        return Ok(false);
    }
    let queue_code = str_f(p, "queue_code").unwrap_or_default();
    let customer_id = find_id_by_uuid(tx, "custom_milling_customers", str_f(p, "customer_id").as_deref())?;
    let customer_name = str_f(p, "customer_name_snapshot").unwrap_or_default();
    let customer_phone = str_f(p, "customer_phone_snapshot").unwrap_or_default();
    let product_id = find_id_by_uuid(tx, "products", str_f(p, "product_id").as_deref())?;
    let rice_variety = str_f(p, "rice_variety_snapshot").unwrap_or_default();
    let custody_wh_id = find_id_by_uuid(tx, "warehouses", str_f(p, "custody_warehouse_id").as_deref())?;
    let custody_wh_name = str_f(p, "custody_warehouse_name_snapshot").unwrap_or_default();
    let paddy_bags = i64_f(p, "paddy_bags").unwrap_or(1).max(1);
    let paddy_weight_kg = f64_f(p, "paddy_weight_kg");
    let milled_rice_kg = f64_f(p, "milled_rice_kg").unwrap_or(0.0);
    let milled_rice_bags = i64_f(p, "milled_rice_bags");
    let yield_percent = f64_f(p, "yield_percent");
    let picked_up_kg = f64_f(p, "picked_up_kg").unwrap_or(0.0);
    let picked_up_bags = i64_f(p, "picked_up_bags").unwrap_or(0);
    let fee_mode = str_f(p, "fee_mode").unwrap_or_else(|| "byproduct_exchange".into());
    let fee_unit = str_f(p, "fee_unit").unwrap_or_else(|| "per_bag".into());
    let fee_rate = f64_f(p, "fee_rate").unwrap_or(0.0);
    let service_fee = f64_f(p, "service_fee").unwrap_or(0.0);
    let payment_status = str_f(p, "payment_status").unwrap_or_else(|| "unpaid".into());
    let payment_method = str_f(p, "payment_method").unwrap_or_default();
    let payment_reference = str_f(p, "payment_reference").unwrap_or_default();
    let paid_at = str_f(p, "paid_at");
    let paid_by = str_f(p, "paid_by");
    let status = str_f(p, "status").unwrap_or_else(|| "queued".into());
    let remarks = str_f(p, "remarks").unwrap_or_default();
    let void_reason = str_f(p, "void_reason");
    let voided_by = str_f(p, "voided_by");
    let voided_at = str_f(p, "voided_at");
    let created_by = str_f(p, "created_by").unwrap_or_else(|| "sync".into());
    let version = i64_f(p, "version").unwrap_or(1);
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());
    let updated_at = str_f(p, "updated_at").unwrap_or_else(|| ev.created_at.clone());
    let now = Local::now().to_rfc3339();

    if let Some(id) = find_id_by_uuid(tx, "custom_milling_orders", Some(&ev.entity_uuid))? {
        tx.execute(
            "UPDATE custom_milling_orders
             SET order_no = ?1, queue_code = ?2, public_token = ?3, customer_id = ?4,
                 customer_name_snapshot = ?5, customer_phone_snapshot = ?6,
                 product_id = ?7, rice_variety_snapshot = ?8,
                 custody_warehouse_id = ?9, custody_warehouse_name_snapshot = ?10,
                 paddy_bags = ?11, paddy_weight_kg = ?12, milled_rice_kg = ?13, milled_rice_bags = ?14,
                 yield_percent = ?15, picked_up_kg = ?16, picked_up_bags = ?17,
                 fee_mode = ?18, fee_unit = ?19, fee_rate = ?20, service_fee = ?21,
                 payment_status = ?22, payment_method = ?23, payment_reference = ?24,
                 paid_at = ?25, paid_by = ?26, status = ?27, remarks = ?28,
                 void_reason = ?29, voided_by = ?30, voided_at = ?31,
                 mill_id = ?32, version = MAX(COALESCE(version, 1), ?33),
                 updated_at = ?34, synced_at = ?35, origin_device_id = ?36
             WHERE id = ?37",
            params![
                order_no, queue_code, public_token, customer_id,
                customer_name, customer_phone,
                product_id, rice_variety,
                custody_wh_id, custody_wh_name,
                paddy_bags, paddy_weight_kg, milled_rice_kg, milled_rice_bags,
                yield_percent, picked_up_kg, picked_up_bags,
                fee_mode, fee_unit, fee_rate, service_fee,
                payment_status, payment_method, payment_reference,
                paid_at, paid_by, status, remarks,
                void_reason, voided_by, voided_at,
                mill_id, version, updated_at, now, ev.origin_device_id, id
            ],
        )?;
    } else {
        tx.execute(
            "INSERT INTO custom_milling_orders (
                order_no, queue_code, public_token, customer_id,
                customer_name_snapshot, customer_phone_snapshot,
                product_id, rice_variety_snapshot,
                custody_warehouse_id, custody_warehouse_name_snapshot,
                paddy_bags, paddy_weight_kg, milled_rice_kg, milled_rice_bags,
                yield_percent, picked_up_kg, picked_up_bags,
                fee_mode, fee_unit, fee_rate, service_fee,
                payment_status, payment_method, payment_reference,
                paid_at, paid_by, status, remarks,
                void_reason, voided_by, voided_at, created_by, created_at,
                uuid, mill_id, version, updated_at, synced_at, origin_device_id
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
                ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20,
                ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30,
                ?31, ?32, ?33, ?34, ?35, ?36, ?37, ?38, ?39
             )
             ON CONFLICT(order_no) DO UPDATE SET
                status = excluded.status, milled_rice_kg = excluded.milled_rice_kg,
                milled_rice_bags = excluded.milled_rice_bags, yield_percent = excluded.yield_percent,
                picked_up_kg = excluded.picked_up_kg, picked_up_bags = excluded.picked_up_bags,
                payment_status = excluded.payment_status, payment_method = excluded.payment_method,
                payment_reference = excluded.payment_reference, paid_at = excluded.paid_at,
                paid_by = excluded.paid_by, void_reason = excluded.void_reason,
                voided_by = excluded.voided_by, voided_at = excluded.voided_at,
                uuid = excluded.uuid, mill_id = excluded.mill_id,
                version = MAX(COALESCE(custom_milling_orders.version, 1), excluded.version),
                updated_at = excluded.updated_at, synced_at = excluded.synced_at,
                origin_device_id = excluded.origin_device_id",
            params![
                order_no, queue_code, public_token, customer_id,
                customer_name, customer_phone,
                product_id, rice_variety,
                custody_wh_id, custody_wh_name,
                paddy_bags, paddy_weight_kg, milled_rice_kg, milled_rice_bags,
                yield_percent, picked_up_kg, picked_up_bags,
                fee_mode, fee_unit, fee_rate, service_fee,
                payment_status, payment_method, payment_reference,
                paid_at, paid_by, status, remarks,
                void_reason, voided_by, voided_at, created_by, created_at,
                ev.entity_uuid, mill_id, version, updated_at, now, ev.origin_device_id
            ],
        )?;
    }
    Ok(true)
}

fn apply_cm_run(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    let p = &ev.payload;
    let run_no = str_f(p, "run_no").unwrap_or_default();
    if run_no.is_empty() {
        return Ok(false);
    }
    let status = str_f(p, "status").unwrap_or_else(|| "open".into());
    let started_at = str_f(p, "started_at").unwrap_or_else(|| ev.created_at.clone());
    let completed_at = str_f(p, "completed_at");
    let total_orders = i64_f(p, "total_orders").unwrap_or(0);
    let total_paddy_bags = i64_f(p, "total_paddy_bags").unwrap_or(0);
    let weighed_paddy_kg = f64_f(p, "weighed_paddy_kg").unwrap_or(0.0);
    let total_milled_rice_kg = f64_f(p, "total_milled_rice_kg").unwrap_or(0.0);
    let total_milled_rice_bags = i64_f(p, "total_milled_rice_bags").unwrap_or(0);
    let total_byproducts_kg = f64_f(p, "total_byproducts_kg").unwrap_or(0.0);
    let yield_pct = f64_f(p, "milled_rice_yield_percent");
    let remarks = str_f(p, "remarks").unwrap_or_default();
    let void_reason = str_f(p, "void_reason");
    let voided_by = str_f(p, "voided_by");
    let voided_at = str_f(p, "voided_at");
    let created_by = str_f(p, "created_by").unwrap_or_else(|| "sync".into());
    let version = i64_f(p, "version").unwrap_or(1);
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());
    let updated_at = str_f(p, "updated_at").unwrap_or_else(|| ev.created_at.clone());
    let now = Local::now().to_rfc3339();

    if let Some(id) = find_id_by_uuid(tx, "custom_milling_runs", Some(&ev.entity_uuid))? {
        tx.execute(
            "UPDATE custom_milling_runs
             SET run_no = ?1, status = ?2, started_at = ?3, completed_at = ?4,
                 total_orders = ?5, total_paddy_bags = ?6, weighed_paddy_kg = ?7,
                 total_milled_rice_kg = ?8, total_milled_rice_bags = ?9,
                 total_byproducts_kg = ?10, milled_rice_yield_percent = ?11,
                 remarks = ?12, void_reason = ?13, voided_by = ?14, voided_at = ?15,
                 mill_id = ?16, version = MAX(COALESCE(version, 1), ?17),
                 updated_at = ?18, synced_at = ?19, origin_device_id = ?20
             WHERE id = ?21",
            params![
                run_no, status, started_at, completed_at,
                total_orders, total_paddy_bags, weighed_paddy_kg,
                total_milled_rice_kg, total_milled_rice_bags,
                total_byproducts_kg, yield_pct,
                remarks, void_reason, voided_by, voided_at,
                mill_id, version, updated_at, now, ev.origin_device_id, id
            ],
        )?;
    } else {
        tx.execute(
            "INSERT INTO custom_milling_runs (
                run_no, status, started_at, completed_at,
                total_orders, total_paddy_bags, weighed_paddy_kg,
                total_milled_rice_kg, total_milled_rice_bags,
                total_byproducts_kg, milled_rice_yield_percent,
                remarks, void_reason, voided_by, voided_at, created_by, created_at,
                uuid, mill_id, version, updated_at, synced_at, origin_device_id
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                ?18, ?19, ?20, ?21, ?22, ?23
             )
             ON CONFLICT(run_no) DO UPDATE SET
                status = excluded.status, completed_at = excluded.completed_at,
                total_orders = excluded.total_orders, total_paddy_bags = excluded.total_paddy_bags,
                weighed_paddy_kg = excluded.weighed_paddy_kg, total_milled_rice_kg = excluded.total_milled_rice_kg,
                total_milled_rice_bags = excluded.total_milled_rice_bags,
                total_byproducts_kg = excluded.total_byproducts_kg,
                milled_rice_yield_percent = excluded.milled_rice_yield_percent,
                remarks = excluded.remarks, void_reason = excluded.void_reason,
                voided_by = excluded.voided_by, voided_at = excluded.voided_at,
                uuid = excluded.uuid, mill_id = excluded.mill_id,
                version = MAX(COALESCE(custom_milling_runs.version, 1), excluded.version),
                updated_at = excluded.updated_at, synced_at = excluded.synced_at,
                origin_device_id = excluded.origin_device_id",
            params![
                run_no, status, started_at, completed_at,
                total_orders, total_paddy_bags, weighed_paddy_kg,
                total_milled_rice_kg, total_milled_rice_bags,
                total_byproducts_kg, yield_pct,
                remarks, void_reason, voided_by, voided_at, created_by, created_at,
                ev.entity_uuid, mill_id, version, updated_at, now, ev.origin_device_id
            ],
        )?;
    }
    Ok(true)
}

fn apply_cm_bag(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    let p = &ev.payload;
    let bag_tag_code = str_f(p, "bag_tag_code").unwrap_or_default();
    let Some(order_id) = find_id_by_uuid(tx, "custom_milling_orders", str_f(p, "order_id").as_deref())? else {
        return Ok(false);
    };
    if bag_tag_code.is_empty() {
        return Ok(false);
    }
    let bag_index = i64_f(p, "bag_index").unwrap_or(1).max(1);
    let bag_total = i64_f(p, "bag_total").unwrap_or(1).max(1);
    let status = str_f(p, "status").unwrap_or_else(|| "waiting".into());
    let run_id = find_id_by_uuid(tx, "custom_milling_runs", str_f(p, "run_id").as_deref())?;
    let scanned_at = str_f(p, "scanned_at");
    let scanned_by = str_f(p, "scanned_by");
    let milled_at = str_f(p, "milled_at");
    let version = i64_f(p, "version").unwrap_or(1);
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());
    let updated_at = str_f(p, "updated_at").unwrap_or_else(|| ev.created_at.clone());
    let now = Local::now().to_rfc3339();

    if let Some(id) = find_id_by_uuid(tx, "custom_milling_bags", Some(&ev.entity_uuid))? {
        tx.execute(
            "UPDATE custom_milling_bags
             SET status = ?1, run_id = ?2, scanned_at = ?3, scanned_by = ?4, milled_at = ?5,
                 mill_id = ?6, version = MAX(COALESCE(version, 1), ?7),
                 updated_at = ?8, synced_at = ?9, origin_device_id = ?10
             WHERE id = ?11",
            params![status, run_id, scanned_at, scanned_by, milled_at, mill_id, version, updated_at, now, ev.origin_device_id, id],
        )?;
    } else {
        tx.execute(
            "INSERT INTO custom_milling_bags (
                order_id, bag_index, bag_total, bag_tag_code, status, run_id,
                scanned_at, scanned_by, milled_at, created_at,
                uuid, mill_id, version, updated_at, synced_at, origin_device_id
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
             ON CONFLICT(bag_tag_code) DO UPDATE SET
                status = excluded.status, run_id = excluded.run_id,
                scanned_at = excluded.scanned_at, scanned_by = excluded.scanned_by,
                milled_at = excluded.milled_at, uuid = excluded.uuid, mill_id = excluded.mill_id,
                version = MAX(COALESCE(custom_milling_bags.version, 1), excluded.version),
                updated_at = excluded.updated_at, synced_at = excluded.synced_at,
                origin_device_id = excluded.origin_device_id",
            params![
                order_id, bag_index, bag_total, bag_tag_code, status, run_id,
                scanned_at, scanned_by, milled_at, created_at,
                ev.entity_uuid, mill_id, version, updated_at, now, ev.origin_device_id
            ],
        )?;
    }
    Ok(true)
}

fn apply_cm_run_order(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    let p = &ev.payload;
    let Some(run_id) = find_id_by_uuid(tx, "custom_milling_runs", str_f(p, "run_id").as_deref())? else {
        return Ok(false);
    };
    let Some(order_id) = find_id_by_uuid(tx, "custom_milling_orders", str_f(p, "order_id").as_deref())? else {
        return Ok(false);
    };
    let scanned_bags = i64_f(p, "scanned_bags").unwrap_or(0);
    let milled_rice_kg = f64_f(p, "milled_rice_kg").unwrap_or(0.0);
    let milled_rice_bags = i64_f(p, "milled_rice_bags");
    let completed_at = str_f(p, "completed_at");
    let completed_by = str_f(p, "completed_by");
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());
    let now = Local::now().to_rfc3339();

    tx.execute(
        "INSERT INTO custom_milling_run_orders (
            run_id, order_id, scanned_bags, milled_rice_kg, milled_rice_bags,
            completed_at, completed_by, created_at,
            uuid, mill_id, synced_at, origin_device_id
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(run_id, order_id) DO UPDATE SET
            scanned_bags = excluded.scanned_bags,
            milled_rice_kg = excluded.milled_rice_kg,
            milled_rice_bags = excluded.milled_rice_bags,
            completed_at = excluded.completed_at,
            completed_by = excluded.completed_by,
            uuid = excluded.uuid,
            synced_at = excluded.synced_at",
        params![
            run_id, order_id, scanned_bags, milled_rice_kg, milled_rice_bags,
            completed_at, completed_by, created_at,
            ev.entity_uuid, mill_id, now, ev.origin_device_id
        ],
    )?;
    Ok(true)
}

fn apply_cm_byproduct(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    if find_id_by_uuid(tx, "custom_milling_byproducts", Some(&ev.entity_uuid))?.is_some() {
        return Ok(false);
    }
    let p = &ev.payload;
    let Some(run_id) = find_id_by_uuid(tx, "custom_milling_runs", str_f(p, "run_id").as_deref())? else {
        return Ok(false);
    };
    let kind = str_f(p, "kind").unwrap_or_else(|| "other".into());
    let product_id = find_id_by_uuid(tx, "products", str_f(p, "product_id").as_deref())?;
    let product_name = str_f(p, "product_name_snapshot").unwrap_or_default();
    let wh_id = find_id_by_uuid(tx, "warehouses", str_f(p, "warehouse_id").as_deref())?;
    let wh_name = str_f(p, "warehouse_name_snapshot").unwrap_or_default();
    let quantity_kg = f64_f(p, "quantity_kg").unwrap_or(0.0);
    if quantity_kg <= 0.0 {
        return Ok(false);
    }
    let belongs_to_mill = if bool_f(p, "belongs_to_mill").unwrap_or(true) { 1 } else { 0 };
    let note = str_f(p, "note").unwrap_or_default();
    let created_by = str_f(p, "created_by").unwrap_or_else(|| "sync".into());
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());
    let now = Local::now().to_rfc3339();

    tx.execute(
        "INSERT INTO custom_milling_byproducts (
            run_id, kind, product_id, product_name_snapshot, warehouse_id, warehouse_name_snapshot,
            quantity_kg, belongs_to_mill, note, created_by, created_at,
            uuid, mill_id, synced_at, origin_device_id
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            run_id, kind, product_id, product_name, wh_id, wh_name,
            quantity_kg, belongs_to_mill, note, created_by, created_at,
            ev.entity_uuid, mill_id, now, ev.origin_device_id
        ],
    )?;
    Ok(true)
}

fn apply_cm_pickup(tx: &Transaction<'_>, ev: &CloudPullEvent, mill_id: &str) -> AppResult<bool> {
    if find_id_by_uuid(tx, "custom_milling_pickups", Some(&ev.entity_uuid))?.is_some() {
        return Ok(false);
    }
    let p = &ev.payload;
    let Some(order_id) = find_id_by_uuid(tx, "custom_milling_orders", str_f(p, "order_id").as_deref())? else {
        return Ok(false);
    };
    let pickup_kg = f64_f(p, "pickup_kg").unwrap_or(0.0);
    let pickup_bags = i64_f(p, "pickup_bags").unwrap_or(0);
    let receiver_name = str_f(p, "receiver_name").unwrap_or_default();
    let fee_paid = f64_f(p, "fee_paid").unwrap_or(0.0);
    let payment_method = str_f(p, "payment_method").unwrap_or_default();
    let payment_reference = str_f(p, "payment_reference").unwrap_or_default();
    let note = str_f(p, "note").unwrap_or_default();
    let created_by = str_f(p, "created_by").unwrap_or_else(|| "sync".into());
    let created_at = str_f(p, "created_at").unwrap_or_else(|| ev.created_at.clone());
    let now = Local::now().to_rfc3339();

    tx.execute(
        "INSERT INTO custom_milling_pickups (
            order_id, pickup_kg, pickup_bags, receiver_name, fee_paid,
            payment_method, payment_reference, note, created_by, created_at,
            uuid, mill_id, synced_at, origin_device_id
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            order_id, pickup_kg, pickup_bags, receiver_name, fee_paid,
            payment_method, payment_reference, note, created_by, created_at,
            ev.entity_uuid, mill_id, now, ev.origin_device_id
        ],
    )?;
    Ok(true)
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

    #[test]
    fn test_apply_pulled_custom_milling_events_without_outbox_echo() {
        let tmp = std::env::temp_dir().join(format!(
            "therice_apply_cm_test_{}",
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let paths = AppPaths::initialize(tmp.clone()).unwrap();
        let mut conn = open_connection(&paths.db_path).unwrap();
        let mill_id = Uuid::now_v7().to_string();
        conn.execute(
            "UPDATE device_config SET mode = 'online', mill_id = ?1, device_id = 'dev-s2', station_code = 'S2' WHERE id = 1",
            params![mill_id],
        )
        .unwrap();

        let cust_uuid = Uuid::now_v7().to_string();
        let ord_uuid = Uuid::now_v7().to_string();
        let run_uuid = Uuid::now_v7().to_string();
        let bag_uuid = Uuid::now_v7().to_string();
        let ro_uuid = Uuid::now_v7().to_string();
        let bp_uuid = Uuid::now_v7().to_string();
        let pk_uuid = Uuid::now_v7().to_string();

        let events = vec![
            CloudPullEvent {
                seq: 1,
                event_id: Uuid::now_v7().to_string(),
                entity_table: "custom_milling_customers".into(),
                entity_uuid: cust_uuid.clone(),
                operation: "insert".into(),
                payload: json!({ "full_name": "สมชาย", "phone": "081-234-5678", "phone_normalized": "0812345678" }),
                origin_device_id: "cloud".into(),
                created_at: "2026-12-14T08:00:00Z".into(),
            },
            CloudPullEvent {
                seq: 2,
                event_id: Uuid::now_v7().to_string(),
                entity_table: "custom_milling_orders".into(),
                entity_uuid: ord_uuid.clone(),
                operation: "insert".into(),
                payload: json!({
                    "order_no": "CM-S1-256912-0001",
                    "queue_code": "S1-Q001",
                    "public_token": "tok_sync_test_01",
                    "customer_id": cust_uuid,
                    "customer_name_snapshot": "สมชาย",
                    "customer_phone_snapshot": "081-234-5678",
                    "rice_variety_snapshot": "หอมมะลิ",
                    "paddy_bags": 3,
                    "paddy_weight_kg": 150.0,
                    "milled_rice_kg": 95.0,
                    "picked_up_kg": 95.0,
                    "status": "picked_up",
                    "created_by": "admin"
                }),
                origin_device_id: "cloud".into(),
                created_at: "2026-12-14T08:01:00Z".into(),
            },
            CloudPullEvent {
                seq: 3,
                event_id: Uuid::now_v7().to_string(),
                entity_table: "custom_milling_runs".into(),
                entity_uuid: run_uuid.clone(),
                operation: "insert".into(),
                payload: json!({
                    "run_no": "CMR-S1-256912-0001",
                    "status": "completed",
                    "total_orders": 1,
                    "total_paddy_bags": 3,
                    "total_milled_rice_kg": 95.0,
                    "total_byproducts_kg": 25.0,
                    "created_by": "admin"
                }),
                origin_device_id: "cloud".into(),
                created_at: "2026-12-14T08:02:00Z".into(),
            },
            CloudPullEvent {
                seq: 4,
                event_id: Uuid::now_v7().to_string(),
                entity_table: "custom_milling_bags".into(),
                entity_uuid: bag_uuid,
                operation: "insert".into(),
                payload: json!({
                    "order_id": ord_uuid,
                    "bag_index": 1,
                    "bag_total": 3,
                    "bag_tag_code": "CM-S1-256912-0001-01/03",
                    "status": "milled",
                    "run_id": run_uuid
                }),
                origin_device_id: "cloud".into(),
                created_at: "2026-12-14T08:03:00Z".into(),
            },
            CloudPullEvent {
                seq: 5,
                event_id: Uuid::now_v7().to_string(),
                entity_table: "custom_milling_run_orders".into(),
                entity_uuid: ro_uuid,
                operation: "insert".into(),
                payload: json!({
                    "run_id": run_uuid,
                    "order_id": ord_uuid,
                    "scanned_bags": 3,
                    "milled_rice_kg": 95.0
                }),
                origin_device_id: "cloud".into(),
                created_at: "2026-12-14T08:04:00Z".into(),
            },
            CloudPullEvent {
                seq: 6,
                event_id: Uuid::now_v7().to_string(),
                entity_table: "custom_milling_byproducts".into(),
                entity_uuid: bp_uuid,
                operation: "insert".into(),
                payload: json!({
                    "run_id": run_uuid,
                    "kind": "fine_bran",
                    "product_name_snapshot": "รำละเอียด",
                    "quantity_kg": 25.0,
                    "belongs_to_mill": true,
                    "created_by": "admin"
                }),
                origin_device_id: "cloud".into(),
                created_at: "2026-12-14T08:05:00Z".into(),
            },
            CloudPullEvent {
                seq: 7,
                event_id: Uuid::now_v7().to_string(),
                entity_table: "custom_milling_pickups".into(),
                entity_uuid: pk_uuid,
                operation: "insert".into(),
                payload: json!({
                    "order_id": ord_uuid,
                    "pickup_kg": 95.0,
                    "pickup_bags": 2,
                    "receiver_name": "สมชาย",
                    "created_by": "admin"
                }),
                origin_device_id: "cloud".into(),
                created_at: "2026-12-14T08:06:00Z".into(),
            },
        ];

        let touched = apply_pulled_events(&mut conn, &paths.logs_dir, &events, &mill_id).unwrap();
        assert_eq!(touched.len(), 7);

        let outbox_cnt: i64 = conn
            .query_row("SELECT COUNT(*) FROM sync_outbox", [], |r| r.get(0))
            .unwrap();
        assert_eq!(outbox_cnt, 0, "pulled custom milling events must not echo to outbox");

        drop(conn);
        let _ = std::fs::remove_dir_all(tmp);
    }
}
