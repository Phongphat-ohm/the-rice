use chrono::Local;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

use crate::db::{with_transaction, write_audit_log};
use crate::error::{AppError, AppResult};
use crate::security::auth::{build_session_user, hash_password, SessionUser};
use crate::state::AppState;
use crate::sync::client::{CloudClient, CloudSettingsPayload};
use crate::sync::worker::{compute_sync_status, run_sync_cycle};

pub use the_rice_core::models::{InitialSetupRequest, SetupStatus};

#[derive(Debug, Clone, Deserialize)]
pub struct OnlineInitialSetupRequest {
    pub server_url: String,
    pub station_code: String,
    #[serde(default)]
    pub device_name: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub mill_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OnlineInitialSetupResult {
    pub user: SessionUser,
    pub mill_name: String,
    pub station_code: String,
    pub pulled_events: usize,
    pub sync_warning: Option<String>,
}

fn validate_station_code(raw: &str) -> AppResult<String> {
    let upper = raw.trim().to_uppercase();
    if upper.is_empty()
        || upper.len() > 8
        || !upper.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return Err(AppError::Validation(
            "รหัสสถานี (Station Code) ต้องเป็นตัวอักษรภาษาอังกฤษหรือตัวเลข 1-8 ตัวอักษร เช่น S1, S2".into(),
        ));
    }
    Ok(upper)
}

fn persist_cloud_settings(conn: &Connection, cs: &CloudSettingsPayload) -> AppResult<()> {
    let auto_open = if cs.auto_open_queue_slip { "true" } else { "false" };
    let allow_manual = if cs.allow_manual_signer_edit { "true" } else { "false" };
    let pairs = [
        ("mill_name", cs.mill_name.trim()),
        ("mill_address", cs.mill_address.trim()),
        ("mill_phone", cs.mill_phone.trim()),
        ("mill_tax_id", cs.mill_tax_id.trim()),
        ("buy_prefix", cs.buy_prefix.trim()),
        ("sell_prefix", cs.sell_prefix.trim()),
        ("rounding_mode", cs.rounding_mode.trim()),
        ("default_paper_size", cs.default_paper_size.trim()),
        ("queue_slip_width", cs.queue_slip_width.trim()),
        ("auto_open_queue_slip", auto_open),
        ("sig_weigher_name", cs.sig_weigher_name.trim()),
        ("sig_payer_name", cs.sig_payer_name.trim()),
        ("sig_receiver_name", cs.sig_receiver_name.trim()),
        ("allow_manual_signer_edit", allow_manual),
        ("setup_completed", "1"),
    ];
    for (k, v) in pairs {
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![k, v],
        )?;
    }
    Ok(())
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

/// First-run Online Setup: authenticates against an existing Cloud Server,
/// registers this station, pulls authoritative mill settings via `GET /api/v1/settings`,
/// initializes the local SQLite database, and immediately pulls all synced data from Cloud.
#[tauri::command]
pub async fn complete_online_initial_setup(
    app: AppHandle,
    state: State<'_, AppState>,
    req: OnlineInitialSetupRequest,
) -> AppResult<OnlineInitialSetupResult> {
    {
        let conn = state
            .db
            .lock()
            .map_err(|_| AppError::Internal("DB lock error".into()))?;
        let existing_admins: i64 = conn.query_row(
            "SELECT COUNT(*) FROM users u
             LEFT JOIN roles r ON r.id = u.role_id
             WHERE r.is_super_admin = 1 OR u.role = 'admin'",
            [],
            |r| r.get(0),
        )?;
        if existing_admins > 0 {
            return Err(AppError::Validation(
                "ระบบได้รับการตั้งค่าเริ่มต้นไปแล้ว".into(),
            ));
        }
    }

    let base_url = CloudClient::normalize_base_url(&req.server_url)?;
    let station_code = validate_station_code(&req.station_code)?;
    let username = req.username.trim().to_lowercase();
    if username.is_empty() || req.password.is_empty() {
        return Err(AppError::Validation(
            "กรุณากรอกชื่อผู้ใช้และรหัสผ่านของเซิร์ฟเวอร์".into(),
        ));
    }

    let device_id = format!("dev-{}", Uuid::now_v7().simple());
    let device_name = if req.device_name.trim().is_empty() {
        format!("Station {station_code}")
    } else {
        req.device_name.trim().to_string()
    };

    let client = CloudClient::new();
    let token_res = client
        .login(
            &base_url,
            &username,
            &req.password,
            &device_id,
            req.mill_id.as_deref(),
        )
        .await?;

    let is_authorized = token_res.user.is_super_admin
        || token_res.user.role == "admin"
        || token_res
            .user
            .permissions
            .iter()
            .any(|p| p == "settings.general");
    if !is_authorized {
        return Err(AppError::Forbidden(
            "บัญชีนี้ไม่มีสิทธิ์ตั้งค่าระบบเริ่มต้น (ต้องใช้บัญชีผู้ดูแลระบบ)".into(),
        ));
    }

    client
        .register_device(
            &base_url,
            &token_res.access_token,
            &device_id,
            &station_code,
            &device_name,
        )
        .await?;

    let cloud_settings = client
        .get_settings(&base_url, &token_res.access_token)
        .await?;

    let local_password_hash = hash_password(&req.password)?;
    let now = Local::now().to_rfc3339();
    let resolved_username = if token_res.user.username.trim().is_empty() {
        username.clone()
    } else {
        token_res.user.username.trim().to_lowercase()
    };
    let resolved_full_name = if token_res.user.full_name.trim().is_empty() {
        resolved_username.clone()
    } else {
        token_res.user.full_name.trim().to_string()
    };
    let user_uuid = if token_res.user.id.trim().is_empty() {
        Uuid::now_v7().to_string()
    } else {
        token_res.user.id.trim().to_string()
    };
    let must_change_pw = if token_res.user.must_change_password {
        1
    } else {
        0
    };

    {
        let mut conn = state
            .db
            .lock()
            .map_err(|_| AppError::Internal("DB lock error".into()))?;
        with_transaction(
            &mut conn,
            &state.paths.logs_dir,
            "COMPLETE_ONLINE_INITIAL_SETUP",
            &resolved_username,
            |tx| {
                let existing_admins: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM users u
                     LEFT JOIN roles r ON r.id = u.role_id
                     WHERE r.is_super_admin = 1 OR u.role = 'admin'",
                    [],
                    |r| r.get(0),
                )?;
                if existing_admins > 0 {
                    return Err(AppError::Validation(
                        "ระบบได้รับการตั้งค่าเริ่มต้นไปแล้ว".into(),
                    ));
                }

                persist_cloud_settings(tx, &cloud_settings)?;

                tx.execute(
                    "UPDATE device_config
                     SET mode = 'online',
                         server_url = ?1,
                         mill_id = ?2,
                         station_code = ?3,
                         device_id = ?4,
                         access_token = ?5,
                         refresh_token = ?6,
                         last_pulled_cursor = 0,
                         updated_at = ?7
                     WHERE id = 1",
                    params![
                        base_url,
                        token_res.user.mill_id,
                        station_code,
                        device_id,
                        token_res.access_token,
                        token_res.refresh_token,
                        now
                    ],
                )?;

                let super_admin_role_id: i64 = tx.query_row(
                    "SELECT id FROM roles WHERE is_super_admin = 1 LIMIT 1",
                    [],
                    |r| r.get(0),
                )?;

                tx.execute(
                    "INSERT INTO users (
                        username, password_hash, full_name, role, role_id, is_active,
                        must_change_password, created_at, uuid, mill_id, updated_at, synced_at
                     ) VALUES (?1, ?2, ?3, 'admin', ?4, 1, ?5, ?6, ?7, ?8, ?6, ?6)",
                    params![
                        resolved_username,
                        local_password_hash,
                        resolved_full_name,
                        super_admin_role_id,
                        must_change_pw,
                        now,
                        user_uuid,
                        token_res.user.mill_id
                    ],
                )?;
                let local_user_id = tx.last_insert_rowid();
                let created_user = build_session_user(tx, local_user_id)?;

                write_audit_log(
                    tx,
                    &created_user,
                    "ONLINE_INITIAL_SETUP_COMPLETED",
                    "system",
                    &station_code,
                    None,
                    Some(format!(
                        "server_url={base_url}, mill_name={}",
                        cloud_settings.mill_name
                    )),
                )?;

                Ok(())
            },
        )?;
    }

    // Immediately pull all existing mill data (warehouses, products, companies, tickets, roles, users, etc.)
    let db_path = state.paths.db_path.clone();
    let logs_dir = state.paths.logs_dir.clone();
    let (pulled_events, sync_warning) = match run_sync_cycle(&db_path, &logs_dir, &client).await {
        Ok(outcome) => (outcome.pulled_count, None),
        Err(err) => (0, Some(err.to_string())),
    };

    let (session_user, final_mill_name, sync_status) = {
        let conn = state
            .db
            .lock()
            .map_err(|_| AppError::Internal("DB lock error".into()))?;
        // Ensure setup_completed stays '1' even after sync pull
        let _ = conn.execute(
            "INSERT INTO app_settings (key, value) VALUES ('setup_completed', '1')
             ON CONFLICT(key) DO UPDATE SET value = '1'",
            [],
        );

        let user_id: i64 = conn.query_row(
            "SELECT id FROM users WHERE LOWER(username) = LOWER(?1) LIMIT 1",
            params![resolved_username],
            |r| r.get(0),
        )?;
        let session_user = build_session_user(&conn, user_id)?;
        let mill_name: String = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'mill_name'",
                [],
                |r| r.get(0),
            )
            .unwrap_or_else(|_| cloud_settings.mill_name.clone());
        let status = match &sync_warning {
            None => compute_sync_status(&conn, "idle", Some(Local::now().to_rfc3339()), None),
            Some(msg) => compute_sync_status(&conn, "error", None, Some(msg.clone())),
        };
        (session_user, mill_name, status)
    };

    if let Ok(mut g) = state.sync_status.lock() {
        *g = sync_status.clone();
    }
    let _ = app.emit("sync:status", &sync_status);

    {
        let mut session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        *session = Some(session_user.clone());
    }
    state.notify_sync();

    Ok(OnlineInitialSetupResult {
        user: session_user,
        mill_name: final_mill_name,
        station_code,
        pulled_events,
        sync_warning,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{open_connection, AppPaths};
    use std::env;
    use std::fs;

    #[test]
    fn test_persist_cloud_settings_writes_all_fields() {
        let tmp = env::temp_dir().join(format!(
            "therice_online_setup_test_{}",
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let paths = AppPaths::initialize(tmp.clone()).unwrap();
        let conn = open_connection(&paths.db_path).unwrap();

        let payload = CloudSettingsPayload {
            mill_name: "โรงสีข้าวออนไลน์ จำกัด".into(),
            mill_address: "99 หมู่ 1 จ.สุรินทร์".into(),
            mill_phone: "044-999-888".into(),
            mill_tax_id: "0123456789012".into(),
            buy_prefix: "B".into(),
            sell_prefix: "S".into(),
            rounding_mode: "whole_baht".into(),
            default_paper_size: "a4_full".into(),
            queue_slip_width: "58mm".into(),
            auto_open_queue_slip: false,
            sig_weigher_name: "นายชั่ง".into(),
            sig_payer_name: "นางจ่าย".into(),
            sig_receiver_name: "นายรับ".into(),
            allow_manual_signer_edit: true,
        };

        persist_cloud_settings(&conn, &payload).unwrap();

        let get_val = |k: &str| -> String {
            conn.query_row("SELECT value FROM app_settings WHERE key = ?1", params![k], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(get_val("mill_name"), "โรงสีข้าวออนไลน์ จำกัด");
        assert_eq!(get_val("mill_tax_id"), "0123456789012");
        assert_eq!(get_val("buy_prefix"), "B");
        assert_eq!(get_val("rounding_mode"), "whole_baht");
        assert_eq!(get_val("auto_open_queue_slip"), "false");
        assert_eq!(get_val("allow_manual_signer_edit"), "true");
        assert_eq!(get_val("setup_completed"), "1");

        drop(conn);
        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn test_validate_station_code() {
        assert_eq!(validate_station_code(" s1 ").unwrap(), "S1");
        assert_eq!(validate_station_code("gate02").unwrap(), "GATE02");
        assert!(validate_station_code("").is_err());
        assert!(validate_station_code("S-1").is_err());
        assert!(validate_station_code("TOOLONG99").is_err());
    }
}
