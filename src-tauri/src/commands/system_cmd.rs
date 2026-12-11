use chrono::Local;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use tauri::State;

use crate::db::migrations::run_migrations;
use crate::db::{
    open_connection, perform_online_backup, validate_backup_file, with_transaction, write_audit_log,
};
use crate::domain::scale::ScaleReading;
use crate::error::{AppError, AppResult};
use crate::security::auth::{require_auth, verify_password};
use crate::security::rbac::{require_any_permission, require_permission};
use crate::state::AppState;

#[derive(Debug, Serialize, Deserialize)]
pub struct AppSettings {
    pub mill_name: String,
    pub mill_address: String,
    pub mill_phone: String,
    pub mill_tax_id: String,
    pub buy_prefix: String,
    pub sell_prefix: String,
    pub rounding_mode: String,
    pub default_paper_size: String,
    pub queue_slip_width: String,
    pub auto_open_queue_slip: bool,
    pub sig_weigher_name: String,
    pub sig_payer_name: String,
    pub sig_receiver_name: String,
    pub allow_manual_signer_edit: bool,
    pub data_dir: String,
    pub backups_dir: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateSettingsRequest {
    pub mill_name: String,
    pub mill_address: String,
    pub mill_phone: String,
    pub mill_tax_id: String,
    pub buy_prefix: String,
    pub sell_prefix: String,
    pub rounding_mode: String,
    pub default_paper_size: String,
    pub queue_slip_width: String,
    pub auto_open_queue_slip: bool,
    pub sig_weigher_name: String,
    pub sig_payer_name: String,
    pub sig_receiver_name: String,
    pub allow_manual_signer_edit: bool,
}

#[derive(Debug, Serialize)]
pub struct AuditLogEntry {
    pub id: i64,
    pub user_id: i64,
    pub username: String,
    pub action: String,
    pub entity_type: String,
    pub entity_id: String,
    pub before_json: Option<String>,
    pub after_json: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct ErrorLogEntry {
    pub id: i64,
    pub operation: String,
    pub username: String,
    pub error_message: String,
    pub context: String,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct BackupFileInfo {
    pub filename: String,
    pub full_path: String,
    pub size_bytes: u64,
    pub modified_at: String,
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> AppResult<AppSettings> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let mut stmt = conn.prepare("SELECT key, value FROM app_settings")?;
    let map: HashMap<String, String> = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .filter_map(|r| r.ok())
        .collect();

    Ok(AppSettings {
        mill_name: map
            .get("mill_name")
            .cloned()
            .unwrap_or_else(|| "โรงสีข้าว เดอะไรซ์".into()),
        mill_address: map.get("mill_address").cloned().unwrap_or_default(),
        mill_phone: map.get("mill_phone").cloned().unwrap_or_default(),
        mill_tax_id: map.get("mill_tax_id").cloned().unwrap_or_default(),
        buy_prefix: map.get("buy_prefix").cloned().unwrap_or_else(|| "BUY".into()),
        sell_prefix: map.get("sell_prefix").cloned().unwrap_or_else(|| "SELL".into()),
        rounding_mode: map
            .get("rounding_mode")
            .cloned()
            .unwrap_or_else(|| "two_decimals".into()),
        default_paper_size: map
            .get("default_paper_size")
            .cloned()
            .unwrap_or_else(|| "a5_landscape".into()),
        queue_slip_width: map
            .get("queue_slip_width")
            .cloned()
            .unwrap_or_else(|| "80mm".into()),
        auto_open_queue_slip: map
            .get("auto_open_queue_slip")
            .map(|v| v != "false")
            .unwrap_or(true),
        sig_weigher_name: map.get("sig_weigher_name").cloned().unwrap_or_default(),
        sig_payer_name: map.get("sig_payer_name").cloned().unwrap_or_default(),
        sig_receiver_name: map.get("sig_receiver_name").cloned().unwrap_or_default(),
        allow_manual_signer_edit: map
            .get("allow_manual_signer_edit")
            .map(|v| v == "true")
            .unwrap_or(false),
        data_dir: state.paths.data_dir.to_string_lossy().to_string(),
        backups_dir: state.paths.backups_dir.to_string_lossy().to_string(),
    })
}

#[tauri::command]
pub fn update_settings(
    state: State<AppState>,
    req: UpdateSettingsRequest,
) -> AppResult<AppSettings> {
    let buy_prefix = req.buy_prefix.trim().to_uppercase();
    let sell_prefix = req.sell_prefix.trim().to_uppercase();
    if buy_prefix.is_empty() || sell_prefix.is_empty() {
        return Err(AppError::Validation("Prefix เอกสารต้องไม่เป็นค่าว่าง".into()));
    }

    {
        let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
        let admin = {
            let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
            require_permission(&conn, &session, "settings.general")?
        };
        let auto_open_str = if req.auto_open_queue_slip { "true" } else { "false" };
        let manual_sig_str = if req.allow_manual_signer_edit { "true" } else { "false" };
        let pairs = [
            ("mill_name", req.mill_name.trim()),
            ("mill_address", req.mill_address.trim()),
            ("mill_phone", req.mill_phone.trim()),
            ("mill_tax_id", req.mill_tax_id.trim()),
            ("buy_prefix", buy_prefix.as_str()),
            ("sell_prefix", sell_prefix.as_str()),
            ("rounding_mode", req.rounding_mode.as_str()),
            ("default_paper_size", req.default_paper_size.as_str()),
            ("queue_slip_width", req.queue_slip_width.as_str()),
            ("auto_open_queue_slip", auto_open_str),
            ("sig_weigher_name", req.sig_weigher_name.trim()),
            ("sig_payer_name", req.sig_payer_name.trim()),
            ("sig_receiver_name", req.sig_receiver_name.trim()),
            ("allow_manual_signer_edit", manual_sig_str),
        ];

        with_transaction(&mut conn, &state.paths.logs_dir, "UPDATE_SETTINGS", &admin.username, |tx| {
            for (k, v) in pairs {
                tx.execute(
                    "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![k, v],
                )?;
            }
            write_audit_log(tx, &admin, "UPDATE_SETTINGS", "settings", "global", None, None)?;
            Ok(())
        })?;
    }

    get_settings(state)
}

#[tauri::command]
pub fn list_audit_logs(state: State<AppState>, limit: Option<i64>) -> AppResult<Vec<AuditLogEntry>> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "settings.audit")?;
    }
    let lim = limit.unwrap_or(200).clamp(1, 1000);
    let mut stmt = conn.prepare(
        "SELECT id, user_id, username, action, entity_type, entity_id, before_json, after_json, created_at
         FROM audit_logs ORDER BY id DESC LIMIT ?1",
    )?;
    let rows = stmt
        .query_map(params![lim], |r| {
            Ok(AuditLogEntry {
                id: r.get(0)?,
                user_id: r.get(1)?,
                username: r.get(2)?,
                action: r.get(3)?,
                entity_type: r.get(4)?,
                entity_id: r.get(5)?,
                before_json: r.get(6)?,
                after_json: r.get(7)?,
                created_at: r.get(8)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(rows)
}

#[tauri::command]
pub fn list_error_logs(state: State<AppState>, limit: Option<i64>) -> AppResult<Vec<ErrorLogEntry>> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "settings.errors")?;
    }
    let lim = limit.unwrap_or(200).clamp(1, 1000);
    let mut stmt = conn.prepare(
        "SELECT id, operation, username, error_message, context, created_at
         FROM error_logs ORDER BY id DESC LIMIT ?1",
    )?;
    let rows = stmt
        .query_map(params![lim], |r| {
            Ok(ErrorLogEntry {
                id: r.get(0)?,
                operation: r.get(1)?,
                username: r.get(2)?,
                error_message: r.get(3)?,
                context: r.get(4)?,
                created_at: r.get(5)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(rows)
}

#[tauri::command]
pub fn create_backup(state: State<AppState>) -> AppResult<BackupFileInfo> {
    let filename = format!("therice_manual_{}.db", Local::now().format("%Y%m%d_%H%M%S"));
    let dest = state.paths.backups_dir.join(&filename);

    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let admin = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "settings.backup")?
    };
    perform_online_backup(&conn, &dest)?;
    write_audit_log(
        &conn,
        &admin,
        "CREATE_BACKUP",
        "database",
        &filename,
        None,
        None,
    )?;

    let meta = fs::metadata(&dest)?;
    Ok(BackupFileInfo {
        filename,
        full_path: dest.to_string_lossy().to_string(),
        size_bytes: meta.len(),
        modified_at: Local::now().to_rfc3339(),
    })
}

#[tauri::command]
pub fn list_backups(state: State<AppState>) -> AppResult<Vec<BackupFileInfo>> {
    {
        let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "settings.backup")?;
    }

    let mut list = Vec::new();
    for entry in fs::read_dir(&state.paths.backups_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("db") {
            let meta = entry.metadata()?;
            let modified = meta
                .modified()
                .ok()
                .map(|t| chrono::DateTime::<Local>::from(t).to_rfc3339())
                .unwrap_or_default();
            list.push(BackupFileInfo {
                filename: entry.file_name().to_string_lossy().to_string(),
                full_path: path.to_string_lossy().to_string(),
                size_bytes: meta.len(),
                modified_at: modified,
            });
        }
    }

    list.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));
    Ok(list)
}

#[tauri::command]
pub fn restore_backup(state: State<AppState>, backup_path: String) -> AppResult<String> {
    let mut conn_guard = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let admin = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn_guard, &session, "settings.backup")?
    };

    let src_path = PathBuf::from(&backup_path);
    validate_backup_file(&src_path)?;

    let safety_name = format!(
        "therice_prerestore_{}.db",
        Local::now().format("%Y%m%d_%H%M%S")
    );
    let safety_path = state.paths.backups_dir.join(&safety_name);
    perform_online_backup(&conn_guard, &safety_path)?;

    let src_conn = rusqlite::Connection::open(&src_path)?;
    {
        let backup = rusqlite::backup::Backup::new(&src_conn, &mut conn_guard)?;
        backup.run_to_completion(100, std::time::Duration::from_millis(10), None)?;
    }
    drop(src_conn);

    // Re-run migrations in case the backup comes from an older schema version.
    let reopened = open_connection(&state.paths.db_path)?;
    *conn_guard = reopened;

    write_audit_log(
        &conn_guard,
        &admin,
        "RESTORE_BACKUP",
        "database",
        &backup_path,
        None,
        Some(format!("safety_snapshot={safety_name}")),
    )?;

    Ok(safety_name)
}

#[tauri::command]
pub fn read_scale_status(state: State<AppState>) -> AppResult<ScaleReading> {
    let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
    require_auth(&session)?;
    let mut reading = state.scale.read_weight();
    reading.source = state.scale.provider_name().to_string();
    Ok(reading)
}

#[tauri::command]
pub fn save_export_file(
    state: State<AppState>,
    filename: String,
    bytes: Vec<u8>,
) -> AppResult<String> {
    {
        let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_any_permission(
            &conn,
            &session,
            &[
                "dashboard.view",
                "buy.view",
                "sell.view",
                "payments.view",
                "milling.view",
                "reports.export",
            ],
        )?;
    }

    // Sanitize filename to prevent path traversal
    let safe_name = std::path::Path::new(&filename)
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| AppError::Validation("ชื่อไฟล์ไม่ถูกต้อง".into()))?;

    let dest = state.paths.exports_dir.join(safe_name);
    fs::write(&dest, bytes)?;
    Ok(dest.to_string_lossy().to_string())
}

#[tauri::command]
pub fn open_file_in_os(state: State<AppState>, path: String) -> AppResult<()> {
    let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
    require_auth(&session)?;

    let target = PathBuf::from(&path);
    if !target.exists() {
        return Err(AppError::NotFound("ไม่พบไฟล์ที่ต้องการเปิด".into()));
    }
    let ext = target
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    if ext != "pdf" && ext != "xlsx" && ext != "csv" {
        return Err(AppError::Validation("อนุญาตให้เปิดเฉพาะไฟล์ .pdf, .xlsx หรือ .csv เท่านั้น".into()));
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &path])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
    }
    Ok(())
}

#[tauri::command]
pub fn reset_system(
    state: State<AppState>,
    mode: String,
    admin_password: String,
) -> AppResult<String> {
    if mode != "transactions_only" && mode != "factory_reset" {
        return Err(AppError::Validation("โหมดการคืนค่าไม่ถูกต้อง".into()));
    }

    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;

    let admin = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "settings.reset")?
    };

    let current_hash: String = conn.query_row(
        "SELECT password_hash FROM users WHERE id = ?1",
        params![admin.id],
        |r| r.get(0),
    )?;
    if !verify_password(&admin_password, &current_hash) {
        return Err(AppError::Validation("รหัสผ่านผู้ดูแลระบบไม่ถูกต้อง".into()));
    }

    let safety_name = format!(
        "therice_prereset_{}.db",
        Local::now().format("%Y%m%d_%H%M%S")
    );
    let safety_path = state.paths.backups_dir.join(&safety_name);
    perform_online_backup(&conn, &safety_path)?;

    with_transaction(&mut conn, &state.paths.logs_dir, "RESET_SYSTEM", &admin.username, |tx| {
        if mode == "transactions_only" {
            tx.execute_batch(
                "
                DELETE FROM milling_revisions;
                DELETE FROM milling_outputs;
                DELETE FROM milling_inputs;
                DELETE FROM milling_batches;
                DELETE FROM stock_movements;
                DELETE FROM weigh_tickets;
                DELETE FROM doc_sequences;
                DELETE FROM queue_sequences;
                ",
            )?;
            write_audit_log(
                tx,
                &admin,
                "RESET_TRANSACTIONS",
                "system",
                "transactions_only",
                None,
                Some(format!("safety_backup={safety_name}")),
            )?;
        } else {
            tx.execute_batch(
                "
                DELETE FROM milling_revisions;
                DELETE FROM milling_outputs;
                DELETE FROM milling_inputs;
                DELETE FROM milling_batches;
                DELETE FROM stock_movements;
                DELETE FROM weigh_tickets;
                DELETE FROM doc_sequences;
                DELETE FROM queue_sequences;
                DELETE FROM products;
                DELETE FROM companies;
                DELETE FROM warehouses;
                DELETE FROM audit_logs;
                DELETE FROM error_logs;
                DELETE FROM user_permission_overrides;
                DELETE FROM users;
                DELETE FROM role_permissions;
                DELETE FROM roles;
                DELETE FROM app_settings;
                ",
            )?;
        }
        Ok(())
    })?;

    if mode == "factory_reset" {
        // Re-seed default system roles so SetupWizardPage can create the initial super_admin
        run_migrations(&conn)?;
        let mut session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        *session = None;
    }

    Ok(safety_name)
}
