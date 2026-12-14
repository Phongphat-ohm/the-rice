use chrono::Local;
use rusqlite::params;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::State;

use crate::db::migrations::run_migrations;
use crate::db::{
    open_connection, outbox, perform_online_backup, validate_backup_file, with_transaction,
    write_audit_log,
};
use crate::domain::scale::ScaleReading;
use crate::error::{AppError, AppResult};
use crate::security::auth::verify_password;
use crate::security::rbac::{
    permission_label, require_active_auth, require_any_permission, require_permission,
    ResolvedAccess,
};
use crate::state::AppState;

pub use the_rice_core::models::{
    AppSettings, AuditLogEntry, BackupFileInfo, ErrorLogEntry, PublicBranding,
    UpdateSettingsRequest,
};

#[tauri::command]
pub fn get_public_branding(state: State<AppState>) -> AppResult<PublicBranding> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let mill_name = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'mill_name'",
            [],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "โรงสีข้าว เดอะไรซ์".into());

    Ok(PublicBranding { mill_name })
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> AppResult<AppSettings> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let can_see_paths = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        let (_, access) = require_active_auth(&conn, &session)?;
        access.has_any_permission(&["settings.general", "settings.backup"])
    };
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
        data_dir: if can_see_paths {
            state.paths.data_dir.to_string_lossy().to_string()
        } else {
            String::new()
        },
        backups_dir: if can_see_paths {
            state.paths.backups_dir.to_string_lossy().to_string()
        } else {
            String::new()
        },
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
            outbox::enqueue_app_settings(tx)?;
            Ok(())
        })?;
    }

    state.notify_sync();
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

    ensure_offline_for_destructive_db_op(&conn_guard, "กู้คืนไฟล์สำรอง .db")?;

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
    {
        let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_any_permission(
            &conn,
            &session,
            &["buy.view", "buy.create", "sell.view", "sell.create"],
        )?;
    }
    let mut reading = state.scale.read_weight();
    reading.source = state.scale.provider_name().to_string();
    Ok(reading)
}

pub(crate) fn authorize_export_extension(ext: &str, access: &ResolvedAccess) -> AppResult<()> {
    match ext {
        "pdf" => {
            if !access.has_any_permission(&[
                "dashboard.view",
                "buy.view",
                "sell.view",
                "payments.view",
                "milling.view",
                "reports.view",
                "reports.export",
            ]) {
                return Err(AppError::Forbidden(permission_label("buy.view").to_string()));
            }
            Ok(())
        }
        "xlsx" | "csv" => {
            if !access.has_permission("reports.export") {
                return Err(AppError::Forbidden(
                    permission_label("reports.export").to_string(),
                ));
            }
            Ok(())
        }
        _ => Err(AppError::Validation(
            "อนุญาตเฉพาะไฟล์ .pdf, .xlsx หรือ .csv เท่านั้น".into(),
        )),
    }
}

#[tauri::command]
pub fn save_export_file(
    state: State<AppState>,
    filename: String,
    bytes: Vec<u8>,
) -> AppResult<String> {
    // Sanitize filename to prevent path traversal
    let safe_name = std::path::Path::new(&filename)
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| AppError::Validation("ชื่อไฟล์ไม่ถูกต้อง".into()))?;

    let ext = std::path::Path::new(safe_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    {
        let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        let (_, access) = require_active_auth(&conn, &session)?;
        authorize_export_extension(&ext, &access)?;
    }

    let dest = state.paths.exports_dir.join(safe_name);
    fs::write(&dest, bytes)?;
    Ok(dest.to_string_lossy().to_string())
}

pub(crate) fn validate_export_open_path(exports_dir: &Path, raw_path: &str) -> AppResult<PathBuf> {
    let target = PathBuf::from(raw_path);
    if !target.exists() {
        return Err(AppError::NotFound("ไม่พบไฟล์ที่ต้องการเปิด".into()));
    }
    let canonical_exports = fs::canonicalize(exports_dir)?;
    let canonical_target = fs::canonicalize(&target)?;
    if !canonical_target.starts_with(&canonical_exports) {
        return Err(AppError::Forbidden(
            "ไม่อนุญาตให้เปิดไฟล์นอกโฟลเดอร์ส่งออกข้อมูล".into(),
        ));
    }
    if !canonical_target.is_file() {
        return Err(AppError::Validation("เส้นทางที่เลือกไม่ใช่ไฟล์".into()));
    }
    let ext = canonical_target
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    if ext != "pdf" && ext != "xlsx" && ext != "csv" {
        return Err(AppError::Validation(
            "อนุญาตให้เปิดเฉพาะไฟล์ .pdf, .xlsx หรือ .csv เท่านั้น".into(),
        ));
    }
    Ok(canonical_target)
}

#[tauri::command]
pub fn open_file_in_os(state: State<AppState>, path: String) -> AppResult<()> {
    let access = {
        let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        let (_, access) = require_active_auth(&conn, &session)?;
        access
    };

    let canonical_target = validate_export_open_path(&state.paths.exports_dir, &path)?;
    let ext = canonical_target
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    authorize_export_extension(&ext, &access)?;

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        std::process::Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(&canonical_target)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&canonical_target)
            .spawn()?;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&canonical_target)
            .spawn()?;
    }

    Ok(())
}

/// Clears transactional data (and, for `factory_reset`, master data and device
/// configuration). Station counters and the sync outbox/conflict queue are
/// always cleared so numbering restarts and no stale events stay queued.
/// Phase 4.5 guard: while the device is paired in `online` mode, destructive local
/// database operations (`restore_backup`, `reset_system`) are forbidden so stale
/// local snapshots can never overwrite Cloud data.
pub(crate) fn ensure_offline_for_destructive_db_op(
    conn: &rusqlite::Connection,
    action_label: &str,
) -> AppResult<()> {
    if outbox::online_device_meta(conn).is_some() {
        return Err(AppError::Validation(format!(
            "ไม่อนุญาตให้{action_label}ขณะอยู่ในโหมด Online Sync เพื่อป้องกันข้อมูลเก่าทับ Cloud กรุณาใช้ 'Re-sync จาก Cloud' หรือสลับเป็นโหมดออฟไลน์ก่อน"
        )));
    }
    Ok(())
}

pub(crate) fn apply_reset(tx: &rusqlite::Connection, mode: &str) -> AppResult<()> {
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
        DELETE FROM station_sequences;
        DELETE FROM sync_outbox;
        DELETE FROM sync_conflicts;
        ",
    )?;
    if mode == "factory_reset" {
        tx.execute_batch(
            "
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
            DELETE FROM device_config;
            ",
        )?;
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

    ensure_offline_for_destructive_db_op(&conn, "ล้างข้อมูลหรือรีเซ็ตระบบบนเครื่อง")?;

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
        apply_reset(tx, &mode)?;
        if mode == "transactions_only" {
            write_audit_log(
                tx,
                &admin,
                "RESET_TRANSACTIONS",
                "system",
                "transactions_only",
                None,
                Some(format!("safety_backup={safety_name}")),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::AppPaths;
    use std::env;

    #[test]
    fn test_reset_clears_station_counters_and_sync_queues() {
        use crate::db::{next_queue_code_in, next_ticket_number_in};
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();

        assert_eq!(
            next_ticket_number_in(&conn, "buy", Some("S1")).unwrap().rsplit('-').next().unwrap(),
            "0001"
        );
        next_queue_code_in(&conn, Some("S1")).unwrap();
        conn.execute(
            "INSERT INTO sync_outbox (event_id, entity_table, entity_uuid, operation, payload_json, created_at)
             VALUES ('e1', 'weigh_tickets', 'u1', 'insert', '{}', '2026-12-01')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sync_conflicts (event_id, entity_table, entity_uuid, local_json, incoming_json, reason, created_at)
             VALUES ('e1', 'weigh_tickets', 'u1', '{}', '{}', 'x', '2026-12-01')",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE device_config SET mode = 'online', station_code = 'S1' WHERE id = 1",
            [],
        )
        .unwrap();

        let count = |table: &str| -> i64 {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap()
        };

        apply_reset(&conn, "transactions_only").unwrap();
        assert_eq!(count("station_sequences"), 0);
        assert_eq!(count("sync_outbox"), 0);
        assert_eq!(count("sync_conflicts"), 0);
        // Device pairing survives a transactions-only reset.
        assert_eq!(count("device_config"), 1);
        assert_eq!(
            next_ticket_number_in(&conn, "buy", Some("S1")).unwrap().rsplit('-').next().unwrap(),
            "0001"
        );

        apply_reset(&conn, "factory_reset").unwrap();
        assert_eq!(count("device_config"), 0);
        run_migrations(&conn).unwrap();
        let mode: String = conn
            .query_row("SELECT mode FROM device_config WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "offline");
    }

    #[test]
    fn test_online_mode_blocks_local_restore_and_reset() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();
        // Offline mode allows local restore/reset
        assert!(ensure_offline_for_destructive_db_op(&conn, "กู้คืนไฟล์สำรอง .db").is_ok());

        // Online mode blocks local restore/reset
        conn.execute(
            "UPDATE device_config SET mode = 'online', station_code = 'S1', device_id = 'dev-1' WHERE id = 1",
            [],
        )
        .unwrap();
        assert!(matches!(
            ensure_offline_for_destructive_db_op(&conn, "กู้คืนไฟล์สำรอง .db"),
            Err(AppError::Validation(_))
        ));
    }

    #[test]
    fn test_validate_export_open_path_confines_to_exports_dir() {
        let tmp = env::temp_dir().join(format!(
            "therice_open_path_test_{}",
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let paths = AppPaths::initialize(tmp.clone()).unwrap();

        let valid_pdf = paths.exports_dir.join("receipt.pdf");
        fs::write(&valid_pdf, b"%PDF-1.4").unwrap();
        assert!(validate_export_open_path(&paths.exports_dir, valid_pdf.to_str().unwrap()).is_ok());

        let disallowed_exe = paths.exports_dir.join("evil.exe");
        fs::write(&disallowed_exe, b"MZ").unwrap();
        assert!(matches!(
            validate_export_open_path(&paths.exports_dir, disallowed_exe.to_str().unwrap()),
            Err(AppError::Validation(_))
        ));

        let outside_pdf = paths.backups_dir.join("outside.pdf");
        fs::write(&outside_pdf, b"%PDF-1.4").unwrap();
        assert!(matches!(
            validate_export_open_path(&paths.exports_dir, outside_pdf.to_str().unwrap()),
            Err(AppError::Forbidden(_))
        ));

        let traversal = paths.exports_dir.join("..").join("backups").join("outside.pdf");
        assert!(matches!(
            validate_export_open_path(&paths.exports_dir, traversal.to_str().unwrap()),
            Err(AppError::Forbidden(_))
        ));

        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn test_authorize_export_extension_enforces_whitelist_and_split_permissions() {
        let make_access = |perms: &[&str]| ResolvedAccess {
            is_active: true,
            must_change_password: false,
            role_id: 2,
            role_code: "viewer".into(),
            role_name: "ผู้ดูอย่างเดียว".into(),
            is_super_admin: false,
            effective_permissions: perms.iter().map(|s| s.to_string()).collect(),
        };

        let zero_perms = make_access(&[]);
        assert!(matches!(
            authorize_export_extension("pdf", &zero_perms),
            Err(AppError::Forbidden(_))
        ));
        assert!(matches!(
            authorize_export_extension("xlsx", &zero_perms),
            Err(AppError::Forbidden(_))
        ));

        let buy_view_only = make_access(&["buy.view"]);
        assert!(authorize_export_extension("pdf", &buy_view_only).is_ok());
        assert!(matches!(
            authorize_export_extension("xlsx", &buy_view_only),
            Err(AppError::Forbidden(_))
        ));
        assert!(matches!(
            authorize_export_extension("csv", &buy_view_only),
            Err(AppError::Forbidden(_))
        ));
        assert!(matches!(
            authorize_export_extension("exe", &buy_view_only),
            Err(AppError::Validation(_))
        ));

        let exporter = make_access(&["reports.export"]);
        assert!(authorize_export_extension("pdf", &exporter).is_ok());
        assert!(authorize_export_extension("xlsx", &exporter).is_ok());
        assert!(authorize_export_extension("csv", &exporter).is_ok());
        assert!(matches!(
            authorize_export_extension("db", &exporter),
            Err(AppError::Validation(_))
        ));
    }
}
