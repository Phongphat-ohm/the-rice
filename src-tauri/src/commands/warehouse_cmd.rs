use chrono::Local;
use rusqlite::{params, Connection};
use tauri::State;

use crate::db::{outbox, with_transaction, write_audit_log};
use crate::error::{AppError, AppResult};
use crate::security::rbac::{require_any_permission, require_permission};
use crate::state::AppState;

pub use the_rice_core::models::{
    AdjustStockRequest, StockMovement, TransferStockRequest, UpsertWarehouseRequest, Warehouse,
    WarehouseStockRow,
};

pub fn record_stock_movement(
    conn: &Connection,
    warehouse_id: i64,
    warehouse_name: &str,
    product_id: Option<i64>,
    product_name: &str,
    product_category: &str,
    movement_type: &str,
    quantity_kg: f64,
    reference_no: &str,
    note: &str,
    created_by: &str,
) -> AppResult<()> {
    let now = Local::now().to_rfc3339();
    conn.execute(
        "INSERT INTO stock_movements (
            warehouse_id, warehouse_name_snapshot, product_id, product_name_snapshot, product_category_snapshot,
            movement_type, quantity_kg, reference_no, note, created_by, created_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            warehouse_id,
            warehouse_name,
            product_id,
            product_name,
            product_category,
            movement_type,
            quantity_kg,
            reference_no,
            note,
            created_by,
            now
        ],
    )?;
    let mv_id = conn.last_insert_rowid();
    outbox::enqueue_stock_movement(conn, mv_id)?;
    Ok(())
}

fn get_warehouse_name(conn: &Connection, id: i64) -> AppResult<String> {
    conn.query_row(
        "SELECT name FROM warehouses WHERE id = ?1",
        params![id],
        |r| r.get(0),
    )
    .map_err(|_| AppError::NotFound(format!("ไม่พบโกดังรหัส {id}")))
}

#[tauri::command]
pub fn list_warehouses(state: State<AppState>, active_only: bool) -> AppResult<Vec<Warehouse>> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_any_permission(
            &conn,
            &session,
            &[
                "warehouse.view",
                "warehouse.manage",
                "warehouse.adjust",
                "warehouse.transfer",
                "buy.view",
                "buy.create",
                "sell.view",
                "sell.create",
                "milling.view",
                "milling.create",
                "milling.edit",
                "products.view",
                "products.manage",
            ],
        )?;
    }
    let sql = if active_only {
        "SELECT id, code, name, location, capacity_tons, is_active, created_at
         FROM warehouses WHERE is_active = 1 ORDER BY code ASC"
    } else {
        "SELECT id, code, name, location, capacity_tons, is_active, created_at
         FROM warehouses ORDER BY is_active DESC, code ASC"
    };
    let mut stmt = conn.prepare(sql)?;
    let list = stmt
        .query_map([], |r| {
            Ok(Warehouse {
                id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                location: r.get(3)?,
                capacity_tons: r.get(4)?,
                is_active: r.get::<_, i64>(5)? != 0,
                created_at: r.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(list)
}

#[tauri::command]
pub fn upsert_warehouse(state: State<AppState>, req: UpsertWarehouseRequest) -> AppResult<Warehouse> {
    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "warehouse.manage")?
    };

    let code = req.code.trim().to_uppercase();
    let name = req.name.trim().to_string();
    if code.is_empty() || name.is_empty() {
        return Err(AppError::Validation("กรุณากรอกรหัสและชื่อโกดัง".into()));
    }

    let now = Local::now().to_rfc3339();

    let wh = with_transaction(&mut conn, &state.paths.logs_dir, "UPSERT_WAREHOUSE", &user.username, |tx| {
        let id = if let Some(existing_id) = req.id {
            tx.execute(
                "UPDATE warehouses SET code = ?1, name = ?2, location = ?3, capacity_tons = ?4, is_active = ?5 WHERE id = ?6",
                params![
                    code,
                    name,
                    req.location.trim(),
                    req.capacity_tons.max(0.0),
                    if req.is_active { 1 } else { 0 },
                    existing_id
                ],
            )?;
            write_audit_log(tx, &user, "UPDATE_WAREHOUSE", "warehouse", &existing_id.to_string(), None, Some(name.clone()))?;
            existing_id
        } else {
            tx.execute(
                "INSERT INTO warehouses (code, name, location, capacity_tons, is_active, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    code,
                    name,
                    req.location.trim(),
                    req.capacity_tons.max(0.0),
                    if req.is_active { 1 } else { 0 },
                    now
                ],
            )
            .map_err(|e| {
                if e.to_string().contains("UNIQUE") {
                    AppError::Validation("รหัสโกดังนี้ซ้ำกับที่มีอยู่แล้ว".into())
                } else {
                    AppError::Database(e)
                }
            })?;
            let new_id = tx.last_insert_rowid();
            write_audit_log(tx, &user, "CREATE_WAREHOUSE", "warehouse", &new_id.to_string(), None, Some(name.clone()))?;
            new_id
        };

        let op = if req.id.is_some() { "update" } else { "insert" };
        outbox::enqueue_warehouse(tx, id, op)?;

        let wh = tx.query_row(
            "SELECT id, code, name, location, capacity_tons, is_active, created_at FROM warehouses WHERE id = ?1",
            params![id],
            |r| {
                Ok(Warehouse {
                    id: r.get(0)?,
                    code: r.get(1)?,
                    name: r.get(2)?,
                    location: r.get(3)?,
                    capacity_tons: r.get(4)?,
                    is_active: r.get::<_, i64>(5)? != 0,
                    created_at: r.get(6)?,
                })
            },
        )?;
        Ok(wh)
    })?;
    state.notify_sync();
    Ok(wh)
}

fn resolve_product_for_movement(
    conn: &Connection,
    product_id: Option<i64>,
    fallback_name: &str,
    fallback_category: &str,
) -> (Option<i64>, String, String) {
    if let Some(pid) = product_id {
        if let Ok((name, cat)) = conn.query_row(
            "SELECT name, category FROM products WHERE id = ?1",
            params![pid],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        ) {
            return (Some(pid), name, cat);
        }
    }
    let trimmed = fallback_name.trim();
    if !trimmed.is_empty() {
        if let Ok((pid, name, cat)) = conn.query_row(
            "SELECT id, name, category FROM products WHERE name = ?1 LIMIT 1",
            params![trimmed],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
        ) {
            return (Some(pid), name, cat);
        }
    }
    (product_id, trimmed.to_string(), fallback_category.trim().to_string())
}

pub(crate) fn query_warehouse_stock_summary(
    conn: &Connection,
    warehouse_id: Option<i64>,
) -> AppResult<Vec<WarehouseStockRow>> {
    let sql = if warehouse_id.is_some() {
        "SELECT m.warehouse_id, COALESCE(w.name, m.warehouse_name_snapshot),
                COALESCE(m.product_id, p_name.id) AS eff_product_id,
                COALESCE(p.name, p_name.name, MAX(m.product_name_snapshot)),
                COALESCE(p.category, p_name.category, MAX(m.product_category_snapshot)),
                ROUND(SUM(m.quantity_kg), 2) AS total_kg
         FROM stock_movements m
         LEFT JOIN warehouses w ON w.id = m.warehouse_id
         LEFT JOIN products p ON p.id = m.product_id
         LEFT JOIN products p_name ON m.product_id IS NULL AND p_name.name = m.product_name_snapshot
         WHERE m.warehouse_id = ?1
         GROUP BY m.warehouse_id, COALESCE(CAST(COALESCE(m.product_id, p_name.id) AS TEXT), 'name:' || m.product_name_snapshot)
         HAVING ABS(SUM(m.quantity_kg)) > 0.001
         ORDER BY m.warehouse_id ASC, total_kg DESC"
    } else {
        "SELECT m.warehouse_id, COALESCE(w.name, m.warehouse_name_snapshot),
                COALESCE(m.product_id, p_name.id) AS eff_product_id,
                COALESCE(p.name, p_name.name, MAX(m.product_name_snapshot)),
                COALESCE(p.category, p_name.category, MAX(m.product_category_snapshot)),
                ROUND(SUM(m.quantity_kg), 2) AS total_kg
         FROM stock_movements m
         LEFT JOIN warehouses w ON w.id = m.warehouse_id
         LEFT JOIN products p ON p.id = m.product_id
         LEFT JOIN products p_name ON m.product_id IS NULL AND p_name.name = m.product_name_snapshot
         GROUP BY m.warehouse_id, COALESCE(CAST(COALESCE(m.product_id, p_name.id) AS TEXT), 'name:' || m.product_name_snapshot)
         HAVING ABS(SUM(m.quantity_kg)) > 0.001
         ORDER BY m.warehouse_id ASC, total_kg DESC"
    };

    let mut stmt = conn.prepare(sql)?;
    let map_row = |r: &rusqlite::Row| -> rusqlite::Result<WarehouseStockRow> {
        let total_kg: f64 = r.get(5)?;
        Ok(WarehouseStockRow {
            warehouse_id: r.get(0)?,
            warehouse_name: r.get(1)?,
            product_id: r.get(2)?,
            product_name: r.get(3)?,
            product_category: r.get(4)?,
            total_kg,
            total_tons: (total_kg / 1000.0 * 1000.0).round() / 1000.0,
        })
    };

    let rows = if let Some(wh_id) = warehouse_id {
        stmt.query_map(params![wh_id], map_row)?
            .collect::<Result<Vec<_>, _>>()?
    } else {
        stmt.query_map([], map_row)?
            .collect::<Result<Vec<_>, _>>()?
    };

    Ok(rows)
}

#[tauri::command]
pub fn get_warehouse_stock_summary(
    state: State<AppState>,
    warehouse_id: Option<i64>,
) -> AppResult<Vec<WarehouseStockRow>> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_any_permission(
            &conn,
            &session,
            &[
                "warehouse.view",
                "warehouse.adjust",
                "warehouse.transfer",
                "milling.view",
                "milling.create",
                "milling.edit",
            ],
        )?;
    }
    query_warehouse_stock_summary(&conn, warehouse_id)
}

#[tauri::command]
pub fn list_stock_movements(
    state: State<AppState>,
    warehouse_id: Option<i64>,
    limit: Option<i64>,
) -> AppResult<Vec<StockMovement>> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "warehouse.view")?;
    }
    let lim = limit.unwrap_or(300).clamp(1, 2000);
    let map_row = |r: &rusqlite::Row| -> rusqlite::Result<StockMovement> {
        Ok(StockMovement {
            id: r.get(0)?,
            warehouse_id: r.get(1)?,
            warehouse_name_snapshot: r.get(2)?,
            product_id: r.get(3)?,
            product_name_snapshot: r.get(4)?,
            product_category_snapshot: r.get(5)?,
            movement_type: r.get(6)?,
            quantity_kg: r.get(7)?,
            reference_no: r.get(8)?,
            note: r.get(9)?,
            created_by: r.get(10)?,
            created_at: r.get(11)?,
        })
    };

    let rows = if let Some(wh_id) = warehouse_id {
        let mut stmt = conn.prepare(
            "SELECT id, warehouse_id, warehouse_name_snapshot, product_id, product_name_snapshot,
                    product_category_snapshot, movement_type, quantity_kg, reference_no, note, created_by, created_at
             FROM stock_movements WHERE warehouse_id = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let res = stmt.query_map(params![wh_id, lim], map_row)?
            .collect::<Result<Vec<_>, _>>()?;
        res
    } else {
        let mut stmt = conn.prepare(
            "SELECT id, warehouse_id, warehouse_name_snapshot, product_id, product_name_snapshot,
                    product_category_snapshot, movement_type, quantity_kg, reference_no, note, created_by, created_at
             FROM stock_movements ORDER BY id DESC LIMIT ?1",
        )?;
        let res = stmt.query_map(params![lim], map_row)?
            .collect::<Result<Vec<_>, _>>()?;
        res
    };

    Ok(rows)
}

#[tauri::command]
pub fn adjust_stock(state: State<AppState>, req: AdjustStockRequest) -> AppResult<()> {
    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "warehouse.adjust")?
    };

    if req.quantity_kg.abs() < 0.01 {
        return Err(AppError::Validation("จำนวนน้ำหนักที่ปรับต้องไม่เป็น 0".into()));
    }
    if req.product_name.trim().is_empty() {
        return Err(AppError::Validation("กรุณาเลือกสินค้า".into()));
    }

    with_transaction(&mut conn, &state.paths.logs_dir, "ADJUST_STOCK", &user.username, |tx| {
        let wh_name = get_warehouse_name(tx, req.warehouse_id)?;
        let (pid, prod_name, prod_cat) = resolve_product_for_movement(
            tx,
            req.product_id,
            &req.product_name,
            &req.product_category,
        );
        let ref_no = format!("ADJ-{}", Local::now().format("%Y%m%d%H%M%S"));

        record_stock_movement(
            tx,
            req.warehouse_id,
            &wh_name,
            pid,
            &prod_name,
            &prod_cat,
            "adjust",
            req.quantity_kg,
            &ref_no,
            req.note.trim(),
            &user.full_name,
        )?;

        write_audit_log(
            tx,
            &user,
            "ADJUST_STOCK",
            "warehouse",
            &req.warehouse_id.to_string(),
            None,
            Some(format!("{} {} kg ({})", req.product_name, req.quantity_kg, req.note)),
        )?;
        Ok(())
    })?;
    state.notify_sync();
    Ok(())
}

#[tauri::command]
pub fn transfer_stock(state: State<AppState>, req: TransferStockRequest) -> AppResult<()> {
    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "warehouse.transfer")?
    };

    if req.from_warehouse_id == req.to_warehouse_id {
        return Err(AppError::Validation("โกดังต้นทางและปลายทางต้องไม่ซ้ำกัน".into()));
    }
    if req.quantity_kg <= 0.0 {
        return Err(AppError::Validation("น้ำหนักที่โอนย้ายต้องมากกว่า 0 กก.".into()));
    }
    if req.product_name.trim().is_empty() {
        return Err(AppError::Validation("กรุณาเลือกสินค้า".into()));
    }

    with_transaction(&mut conn, &state.paths.logs_dir, "TRANSFER_STOCK", &user.username, |tx| {
        let from_name = get_warehouse_name(tx, req.from_warehouse_id)?;
        let to_name = get_warehouse_name(tx, req.to_warehouse_id)?;
        let (pid, prod_name, prod_cat) = resolve_product_for_movement(
            tx,
            req.product_id,
            &req.product_name,
            &req.product_category,
        );
        let ref_no = format!("TRF-{}", Local::now().format("%Y%m%d%H%M%S"));

        record_stock_movement(
            tx,
            req.from_warehouse_id,
            &from_name,
            pid,
            &prod_name,
            &prod_cat,
            "transfer_out",
            -req.quantity_kg,
            &ref_no,
            &format!("โอนไป {to_name}: {}", req.note.trim()),
            &user.full_name,
        )?;

        record_stock_movement(
            tx,
            req.to_warehouse_id,
            &to_name,
            pid,
            &prod_name,
            &prod_cat,
            "transfer_in",
            req.quantity_kg,
            &ref_no,
            &format!("รับโอนจาก {from_name}: {}", req.note.trim()),
            &user.full_name,
        )?;

        write_audit_log(
            tx,
            &user,
            "TRANSFER_STOCK",
            "warehouse",
            &ref_no,
            None,
            Some(format!("{} {} kg: {} -> {}", req.product_name, req.quantity_kg, from_name, to_name)),
        )?;
        Ok(())
    })?;
    state.notify_sync();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{open_connection, AppPaths};
    use std::env;
    use std::fs;

    #[test]
    fn test_warehouse_stock_ledger_math() {
        let tmp = env::temp_dir().join(format!(
            "therice_wh_test_{}",
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let paths = AppPaths::initialize(tmp.clone()).unwrap();
        let conn = open_connection(&paths.db_path).unwrap();
        conn.execute(
            "INSERT INTO warehouses (code, name, location, capacity_tons, is_active, created_at)
             VALUES ('WH01', 'โกดัง 1', '', 500, 1, '2026-01-01')",
            [],
        )
        .unwrap();

        record_stock_movement(&conn, 1, "โกดัง 1", None, "ข้าวเปลือกหอมมะลิ 105", "paddy", "in", 10000.0, "BUY-1", "", "admin").unwrap();
        record_stock_movement(&conn, 1, "โกดัง 1", None, "ข้าวเปลือกหอมมะลิ 105", "paddy", "out", -2500.0, "SELL-1", "", "admin").unwrap();

        let sum: f64 = conn
            .query_row(
                "SELECT SUM(quantity_kg) FROM stock_movements WHERE warehouse_id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(sum, 7500.0);

        drop(conn);
        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn test_warehouse_stock_summary_groups_by_product_id_after_rename() {
        let tmp = env::temp_dir().join(format!(
            "therice_wh_rename_test_{}",
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let paths = AppPaths::initialize(tmp.clone()).unwrap();
        let conn = open_connection(&paths.db_path).unwrap();

        conn.execute(
            "INSERT INTO warehouses (code, name, location, capacity_tons, is_active, created_at)
             VALUES ('WH01', 'โกดัง 1', '', 500, 1, '2026-01-01')",
            [],
        )
        .unwrap();
        let wh_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO products (code, name, category, default_price, default_price_unit, default_warehouse_id, is_active, created_at)
             VALUES ('P001', 'ข้าวเปลือกหอมมะลิ 105', 'paddy', 15.0, 'kg', ?1, 1, '2026-01-01')",
            params![wh_id],
        )
        .unwrap();
        let prod_id = conn.last_insert_rowid();

        record_stock_movement(
            &conn,
            wh_id,
            "โกดัง 1",
            Some(prod_id),
            "ข้าวเปลือกหอมมะลิ 105",
            "paddy",
            "in",
            10000.0,
            "BUY-1",
            "",
            "admin",
        )
        .unwrap();

        // Rename product in master table
        conn.execute(
            "UPDATE products SET name = 'ข้าวเปลือกหอมมะลิ 105 (คัดพิเศษ)' WHERE id = ?1",
            params![prod_id],
        )
        .unwrap();

        record_stock_movement(
            &conn,
            wh_id,
            "โกดัง 1",
            Some(prod_id),
            "ข้าวเปลือกหอมมะลิ 105 (คัดพิเศษ)",
            "paddy",
            "out",
            -2500.0,
            "SELL-1",
            "",
            "admin",
        )
        .unwrap();

        let rows = query_warehouse_stock_summary(&conn, Some(wh_id)).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].product_id, Some(prod_id));
        assert_eq!(rows[0].product_name, "ข้าวเปลือกหอมมะลิ 105 (คัดพิเศษ)");
        assert_eq!(rows[0].total_kg, 7500.0);

        drop(conn);
        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn test_legacy_null_product_id_backfill_and_rename_stays_merged() {
        let tmp = env::temp_dir().join(format!(
            "therice_wh_legacy_null_test_{}",
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let paths = AppPaths::initialize(tmp.clone()).unwrap();
        let conn = open_connection(&paths.db_path).unwrap();

        conn.execute(
            "INSERT INTO warehouses (code, name, location, capacity_tons, is_active, created_at)
             VALUES ('WH01', 'โกดัง 1', '', 500, 1, '2026-01-01')",
            [],
        )
        .unwrap();
        let wh_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO products (code, name, category, default_price, default_price_unit, default_warehouse_id, is_active, created_at)
             VALUES ('P001', 'ข้าวเปลือก กข6', 'paddy', 14.0, 'kg', ?1, 1, '2026-01-01')",
            params![wh_id],
        )
        .unwrap();
        let prod_id = conn.last_insert_rowid();

        // Simulate legacy stock_movements row with product_id = NULL
        record_stock_movement(
            &conn,
            wh_id,
            "โกดัง 1",
            None,
            "ข้าวเปลือก กข6",
            "paddy",
            "in",
            8000.0,
            "BUY-OLD-1",
            "",
            "admin",
        )
        .unwrap();

        // Re-running migrations backfills product_id from products.name
        crate::db::migrations::run_migrations(&conn).unwrap();

        // Rename product in master table
        conn.execute(
            "UPDATE products SET name = 'ข้าวเปลือก กข6 (ใหม่)' WHERE id = ?1",
            params![prod_id],
        )
        .unwrap();

        record_stock_movement(
            &conn,
            wh_id,
            "โกดัง 1",
            Some(prod_id),
            "ข้าวเปลือก กข6 (ใหม่)",
            "paddy",
            "out",
            -1500.0,
            "SELL-NEW-1",
            "",
            "admin",
        )
        .unwrap();

        let rows = query_warehouse_stock_summary(&conn, Some(wh_id)).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].product_id, Some(prod_id));
        assert_eq!(rows[0].product_name, "ข้าวเปลือก กข6 (ใหม่)");
        assert_eq!(rows[0].total_kg, 6500.0);

        drop(conn);
        let _ = fs::remove_dir_all(tmp);
    }
}
