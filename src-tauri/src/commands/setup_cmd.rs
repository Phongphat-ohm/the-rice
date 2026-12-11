use chrono::Local;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::db::{with_transaction, write_audit_log};
use crate::error::{AppError, AppResult};
use crate::security::auth::{build_session_user, hash_password, SessionUser};
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct SetupStatus {
    pub is_initialized: bool,
}

#[derive(Debug, Deserialize)]
pub struct InitialSetupRequest {
    pub mill_name: String,
    pub mill_address: String,
    pub mill_phone: String,
    pub mill_tax_id: String,
    pub admin_username: String,
    pub admin_full_name: String,
    pub admin_password: String,
    pub buy_prefix: String,
    pub sell_prefix: String,
    pub rounding_mode: String,
    pub default_paper_size: String,
    pub queue_slip_width: String,
    pub warehouse_code: String,
    pub warehouse_name: String,
    pub warehouse_location: String,
    pub warehouse_capacity_tons: f64,
    pub include_starter_products: bool,
}

#[tauri::command]
pub fn get_setup_status(state: State<AppState>) -> AppResult<SetupStatus> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM users u
         LEFT JOIN roles r ON r.id = u.role_id
         WHERE r.is_super_admin = 1 OR u.role = 'admin'",
        [],
        |r| r.get(0),
    )?;
    Ok(SetupStatus {
        is_initialized: user_count > 0,
    })
}

#[tauri::command]
pub fn complete_initial_setup(
    state: State<AppState>,
    req: InitialSetupRequest,
) -> AppResult<SessionUser> {
    let mill_name = req.mill_name.trim().to_string();
    let admin_username = req.admin_username.trim().to_lowercase();
    let admin_full_name = req.admin_full_name.trim().to_string();
    let wh_code = req.warehouse_code.trim().to_uppercase();
    let wh_name = req.warehouse_name.trim().to_string();

    if mill_name.is_empty() {
        return Err(AppError::Validation("กรุณากรอกชื่อโรงสี".into()));
    }
    if admin_username.len() < 3 {
        return Err(AppError::Validation("ชื่อผู้ใช้ Admin ต้องมีอย่างน้อย 3 ตัวอักษร".into()));
    }
    if admin_full_name.is_empty() {
        return Err(AppError::Validation("กรุณากรอกชื่อ-นามสกุลผู้ดูแลระบบ".into()));
    }
    if wh_code.is_empty() || wh_name.is_empty() {
        return Err(AppError::Validation("กรุณากรอกรหัสและชื่อโกดังหลักแห่งแรก".into()));
    }

    let password_hash = hash_password(&req.admin_password)?;
    let now = Local::now().to_rfc3339();

    let buy_prefix = if req.buy_prefix.trim().is_empty() {
        "BUY".to_string()
    } else {
        req.buy_prefix.trim().to_uppercase()
    };
    let sell_prefix = if req.sell_prefix.trim().is_empty() {
        "SELL".to_string()
    } else {
        req.sell_prefix.trim().to_uppercase()
    };

    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = with_transaction(
        &mut conn,
        &state.paths.logs_dir,
        "COMPLETE_INITIAL_SETUP",
        &admin_username,
        |tx| {
            let existing_admins: i64 = tx.query_row(
                "SELECT COUNT(*) FROM users u
                 LEFT JOIN roles r ON r.id = u.role_id
                 WHERE r.is_super_admin = 1 OR u.role = 'admin'",
                [],
                |r| r.get(0),
            )?;
            if existing_admins > 0 {
                return Err(AppError::Validation("ระบบได้รับการตั้งค่าเริ่มต้นไปแล้ว".into()));
            }

            let super_admin_role_id: i64 = tx.query_row(
                "SELECT id FROM roles WHERE is_super_admin = 1 LIMIT 1",
                [],
                |r| r.get(0),
            )?;

            let settings_pairs = [
                ("mill_name", mill_name.as_str()),
                ("mill_address", req.mill_address.trim()),
                ("mill_phone", req.mill_phone.trim()),
                ("mill_tax_id", req.mill_tax_id.trim()),
                ("buy_prefix", buy_prefix.as_str()),
                ("sell_prefix", sell_prefix.as_str()),
                ("rounding_mode", req.rounding_mode.as_str()),
                ("default_paper_size", req.default_paper_size.as_str()),
                ("queue_slip_width", req.queue_slip_width.as_str()),
                ("auto_open_queue_slip", "true"),
                ("setup_completed", "1"),
            ];
            for (k, v) in settings_pairs {
                tx.execute(
                    "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![k, v],
                )?;
            }

            tx.execute(
                "INSERT INTO users (username, password_hash, full_name, role, role_id, is_active, must_change_password, created_at)
                 VALUES (?1, ?2, ?3, 'admin', ?4, 1, 0, ?5)",
                params![admin_username, password_hash, admin_full_name, super_admin_role_id, now],
            )?;
            let admin_id = tx.last_insert_rowid();

            tx.execute(
                "INSERT INTO warehouses (code, name, location, capacity_tons, is_active, created_at)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5)",
                params![
                    wh_code,
                    wh_name,
                    req.warehouse_location.trim(),
                    req.warehouse_capacity_tons.max(0.0),
                    now
                ],
            )?;
            let first_wh_id = tx.last_insert_rowid();

            if req.include_starter_products {
                let products = [
                    ("P001", "ข้าวเปลือกหอมมะลิ 105", "paddy", 15000.0, "ton"),
                    ("P002", "ข้าวเปลือกเจ้า กข.", "paddy", 10500.0, "ton"),
                    ("P003", "ข้าวเปลือกเหนียว กข.6", "paddy", 13000.0, "ton"),
                    ("M001", "ข้าวสารหอมมะลิ 100%", "milled_rice", 34.0, "kg"),
                    ("M002", "ข้าวสารขาว 5%", "milled_rice", 21.0, "kg"),
                    ("B001", "ปลายข้าวเอวันเลิศ", "broken_rice", 14.5, "kg"),
                    ("R001", "รำละเอียด", "bran", 10.5, "kg"),
                    ("R002", "รำหยาบ", "bran", 6.5, "kg"),
                    ("H001", "แกลบดิบ", "husk", 1.8, "kg"),
                ];
                for (code, name, cat, price, unit) in products {
                    tx.execute(
                        "INSERT INTO products (code, name, category, default_price, default_price_unit, default_warehouse_id, is_active, created_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7)",
                        params![code, name, cat, price, unit, first_wh_id, now],
                    )?;
                }
            }

            let created_user = build_session_user(tx, admin_id)?;

            write_audit_log(
                tx,
                &created_user,
                "INITIAL_SETUP_COMPLETED",
                "system",
                "wizard",
                None,
                Some(mill_name),
            )?;

            Ok(created_user)
        },
    )?;

    let mut session = state
        .session
        .lock()
        .map_err(|_| AppError::Internal("Session lock error".into()))?;
    *session = Some(user.clone());

    Ok(user)
}
