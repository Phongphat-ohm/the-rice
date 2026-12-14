use chrono::Local;
use rusqlite::params;
use serde_json::Value;
use tauri::{AppHandle, Emitter, State};
use uuid::Uuid;

use crate::db::{open_connection, outbox, perform_online_backup, write_audit_log};
use crate::error::{AppError, AppResult};
use crate::security::rbac::{require_active_auth, require_any_permission, require_permission};
use crate::state::AppState;
use crate::sync::client::CloudClient;
use crate::sync::migration::{
    compare_parity, compute_local_parity, extract_migration_rows, run_preflight_check,
    MigrationProgressPayload, MigrationUploadRequest, MigrationUploadResult,
    ParityComparisonResult, PreflightReport, MIGRATION_TABLES_ORDER,
};
use crate::sync::worker::{compute_sync_status, load_device_config, run_sync_cycle};
use crate::sync::{
    ConfigureOnlineSyncRequest, DeviceConfigDto, ResolveConflictLocalRequest, ResyncResult,
    SyncConflictDto, SyncStatusPayload,
};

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

#[tauri::command]
pub fn get_sync_config(state: State<AppState>) -> AppResult<DeviceConfigDto> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let can_see_sync_details = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        let (_, access) = require_active_auth(&conn, &session)?;
        access.has_permission("settings.general")
    };
    let cfg = load_device_config(&conn)?;
    Ok(DeviceConfigDto {
        mode: cfg.mode,
        server_url: if can_see_sync_details {
            cfg.server_url
        } else {
            String::new()
        },
        mill_id: if can_see_sync_details {
            cfg.mill_id
        } else {
            String::new()
        },
        station_code: cfg.station_code,
        device_id: if can_see_sync_details {
            cfg.device_id
        } else {
            String::new()
        },
        last_pulled_cursor: cfg.last_pulled_cursor,
        has_tokens: cfg
            .refresh_token
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false),
        updated_at: cfg.updated_at,
    })
}

#[tauri::command]
pub fn get_sync_status(state: State<AppState>) -> AppResult<SyncStatusPayload> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_active_auth(&conn, &session)?;
    }
    let prev = state
        .sync_status
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_default();
    let status = compute_sync_status(&conn, &prev.state, prev.last_synced_at, prev.last_error);
    Ok(status)
}

/// Unauthenticated minimal connection status for the Tauri Login screen.
/// Redacts `server_url` so no internal server endpoint is exposed before login.
#[tauri::command]
pub fn get_public_sync_status(state: State<AppState>) -> AppResult<SyncStatusPayload> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let prev = state
        .sync_status
        .lock()
        .ok()
        .map(|g| g.clone())
        .unwrap_or_default();
    let mut status = compute_sync_status(&conn, &prev.state, prev.last_synced_at, prev.last_error);
    status.server_url.clear();
    Ok(status)
}

#[tauri::command]
pub async fn configure_online_sync(
    app: AppHandle,
    state: State<'_, AppState>,
    req: ConfigureOnlineSyncRequest,
) -> AppResult<DeviceConfigDto> {
    let (admin, existing_device_id) = {
        let conn = state
            .db
            .lock()
            .map_err(|_| AppError::Internal("DB lock error".into()))?;
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        let admin = require_permission(&conn, &session, "settings.general")?;
        let cfg = load_device_config(&conn)?;
        (admin, cfg.device_id)
    };

    let base_url = CloudClient::normalize_base_url(&req.server_url)?;
    let station_code = validate_station_code(&req.station_code)?;
    let device_id = if existing_device_id.trim().is_empty() {
        format!("dev-{}", Uuid::now_v7().simple())
    } else {
        existing_device_id
    };

    let client = CloudClient::new();
    let token_res = client
        .login(
            &base_url,
            &req.username,
            &req.password,
            &device_id,
            req.mill_id.as_deref(),
        )
        .await?;

    let device_name = if req.device_name.trim().is_empty() {
        format!("Station {station_code}")
    } else {
        req.device_name.trim().to_string()
    };

    client
        .register_device(
            &base_url,
            &token_res.access_token,
            &device_id,
            &station_code,
            &device_name,
        )
        .await?;

    let now = Local::now().to_rfc3339();
    let dto = {
        let conn = state
            .db
            .lock()
            .map_err(|_| AppError::Internal("DB lock error".into()))?;
        conn.execute(
            "UPDATE device_config
             SET mode = 'online',
                 server_url = ?1,
                 mill_id = ?2,
                 station_code = ?3,
                 device_id = ?4,
                 access_token = ?5,
                 refresh_token = ?6,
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
        // Enqueue unsynced local master data in FK dependency order so Cloud has them
        // before subsequent tickets / stock movements reference them.
        if let Ok(mut stmt) = conn.prepare("SELECT id FROM warehouses WHERE synced_at IS NULL ORDER BY id ASC") {
            if let Ok(ids) = stmt.query_map([], |r| r.get::<_, i64>(0)) {
                for id in ids.flatten() {
                    let _ = outbox::enqueue_warehouse(&conn, id, "insert");
                }
            }
        }
        if let Ok(mut stmt) = conn.prepare("SELECT id FROM companies WHERE synced_at IS NULL ORDER BY id ASC") {
            if let Ok(ids) = stmt.query_map([], |r| r.get::<_, i64>(0)) {
                for id in ids.flatten() {
                    let _ = outbox::enqueue_company(&conn, id, "insert");
                }
            }
        }
        if let Ok(mut stmt) = conn.prepare("SELECT id FROM products WHERE synced_at IS NULL ORDER BY id ASC") {
            if let Ok(ids) = stmt.query_map([], |r| r.get::<_, i64>(0)) {
                for id in ids.flatten() {
                    let _ = outbox::enqueue_product(&conn, id, "insert");
                }
            }
        }

        write_audit_log(
            &conn,
            &admin,
            "CONFIGURE_ONLINE_SYNC",
            "device_config",
            &station_code,
            None,
            Some(format!("server_url={base_url}, device_id={device_id}")),
        )?;
        let status = compute_sync_status(&conn, "syncing", None, None);
        let _ = app.emit("sync:status", &status);
        DeviceConfigDto {
            mode: "online".into(),
            server_url: base_url,
            mill_id: token_res.user.mill_id,
            station_code,
            device_id,
            last_pulled_cursor: load_device_config(&conn)?.last_pulled_cursor,
            has_tokens: true,
            updated_at: now,
        }
    };

    state.notify_sync();
    Ok(dto)
}

#[tauri::command]
pub fn switch_to_offline_mode(app: AppHandle, state: State<AppState>) -> AppResult<DeviceConfigDto> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let admin = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        let admin = require_permission(&conn, &session, "settings.general")?;
        require_permission(&conn, &session, "settings.backup")?;
        admin
    };

    let now = Local::now().to_rfc3339();
    conn.execute(
        "UPDATE device_config
         SET mode = 'offline', access_token = NULL, refresh_token = NULL, updated_at = ?1
         WHERE id = 1",
        params![now],
    )?;
    write_audit_log(
        &conn,
        &admin,
        "SWITCH_OFFLINE_MODE",
        "device_config",
        "1",
        None,
        None,
    )?;

    let status = compute_sync_status(&conn, "offline", None, None);
    if let Ok(mut g) = state.sync_status.lock() {
        *g = status.clone();
    }
    let _ = app.emit("sync:status", &status);

    let cfg = load_device_config(&conn)?;
    Ok(DeviceConfigDto {
        mode: cfg.mode,
        server_url: cfg.server_url,
        mill_id: cfg.mill_id,
        station_code: cfg.station_code,
        device_id: cfg.device_id,
        last_pulled_cursor: cfg.last_pulled_cursor,
        has_tokens: false,
        updated_at: cfg.updated_at,
    })
}

#[tauri::command]
pub async fn trigger_sync_now(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<SyncStatusPayload> {
    {
        let conn = state
            .db
            .lock()
            .map_err(|_| AppError::Internal("DB lock error".into()))?;
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_active_auth(&conn, &session)?;
    }

    let db_path = state.paths.db_path.clone();
    let logs_dir = state.paths.logs_dir.clone();
    let client = CloudClient::new();

    let outcome = run_sync_cycle(&db_path, &logs_dir, &client).await?;
    let now = Local::now().to_rfc3339();
    let status = {
        let conn = open_connection(&db_path)?;
        let next_state = if outcome.last_error.is_some() { "error" } else { "idle" };
        compute_sync_status(&conn, next_state, Some(now), outcome.last_error.clone())
    };
    if let Ok(mut g) = state.sync_status.lock() {
        *g = status.clone();
    }
    let _ = app.emit("sync:status", &status);
    if outcome.pulled_count > 0 && !outcome.touched_tables.is_empty() {
        let _ = app.emit(
            "sync:data_updated",
            crate::sync::SyncDataUpdatedPayload {
                tables: outcome.touched_tables,
                applied_count: outcome.pulled_count,
                latest_seq: outcome.latest_seq,
            },
        );
    }
    Ok(status)
}

#[tauri::command]
pub async fn list_sync_conflicts(
    state: State<'_, AppState>,
    status: Option<String>,
) -> AppResult<Vec<SyncConflictDto>> {
    let cfg = {
        let conn = state
            .db
            .lock()
            .map_err(|_| AppError::Internal("DB lock error".into()))?;
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_any_permission(&conn, &session, &["settings.audit", "settings.general"])?;
        load_device_config(&conn)?
    };

    // If online, pull latest conflict details from Cloud and merge into local sync_conflicts
    if cfg.mode == "online" && !cfg.server_url.trim().is_empty() {
        if let Some(token) = cfg.access_token.as_deref().filter(|s| !s.trim().is_empty()) {
            let client = CloudClient::new();
            if let Ok(remote) = client
                .list_conflicts(&cfg.server_url, token, status.as_deref())
                .await
            {
                if let Ok(conn) = state.db.lock() {
                    for rc in remote {
                        let exists: Option<i64> = conn
                            .query_row(
                                "SELECT id FROM sync_conflicts WHERE event_id = ?1 LIMIT 1",
                                params![rc.event_id],
                                |r| r.get(0),
                            )
                            .ok();
                        let res_meta = serde_json::json!({
                            "cloud_id": rc.id,
                            "resolution": rc.resolution,
                        })
                        .to_string();
                        if let Some(local_id) = exists {
                            let _ = conn.execute(
                                "UPDATE sync_conflicts
                                 SET local_json = ?1, incoming_json = ?2, status = ?3,
                                     resolution = ?4, resolved_by = ?5, resolved_at = ?6
                                 WHERE id = ?7",
                                params![
                                    rc.local_json.to_string(),
                                    rc.incoming_json.to_string(),
                                    rc.status,
                                    res_meta,
                                    rc.resolved_by,
                                    rc.resolved_at,
                                    local_id
                                ],
                            );
                        } else {
                            let _ = conn.execute(
                                "INSERT INTO sync_conflicts (
                                    event_id, entity_table, entity_uuid, local_json, incoming_json,
                                    reason, status, resolution, resolved_by, resolved_at, created_at
                                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                                params![
                                    rc.event_id,
                                    rc.entity_table,
                                    rc.entity_uuid,
                                    rc.local_json.to_string(),
                                    rc.incoming_json.to_string(),
                                    rc.reason,
                                    rc.status,
                                    res_meta,
                                    rc.resolved_by,
                                    rc.resolved_at,
                                    rc.created_at
                                ],
                            );
                        }
                    }
                }
            }
        }
    }

    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let filter_status = status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all");

    let sql = if filter_status.is_some() {
        "SELECT id, event_id, entity_table, entity_uuid, local_json, incoming_json,
                reason, status, resolution, resolved_by, resolved_at, created_at
         FROM sync_conflicts WHERE status = ?1 ORDER BY id DESC LIMIT 200"
    } else {
        "SELECT id, event_id, entity_table, entity_uuid, local_json, incoming_json,
                reason, status, resolution, resolved_by, resolved_at, created_at
         FROM sync_conflicts ORDER BY id DESC LIMIT 200"
    };

    let mut stmt = conn.prepare(sql)?;
    let map_row = |r: &rusqlite::Row| -> rusqlite::Result<SyncConflictDto> {
        let local_str: String = r.get(4)?;
        let incoming_str: String = r.get(5)?;
        let res_str: Option<String> = r.get(8)?;
        let res_val = res_str
            .as_deref()
            .and_then(|s| serde_json::from_str::<Value>(s).ok());
        let cloud_id = res_val
            .as_ref()
            .and_then(|v| v.get("cloud_id"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        Ok(SyncConflictDto {
            id: r.get(0)?,
            cloud_id,
            event_id: r.get(1)?,
            entity_table: r.get(2)?,
            entity_uuid: r.get(3)?,
            local_json: serde_json::from_str(&local_str).unwrap_or(Value::Null),
            incoming_json: serde_json::from_str(&incoming_str).unwrap_or(Value::Null),
            reason: r.get(6)?,
            status: r.get(7)?,
            resolution: res_val,
            resolved_by: r.get(9)?,
            resolved_at: r.get(10)?,
            created_at: r.get(11)?,
        })
    };

    let rows = if let Some(st) = filter_status {
        stmt.query_map(params![st], map_row)?
            .collect::<Result<Vec<_>, _>>()?
    } else {
        stmt.query_map([], map_row)?
            .collect::<Result<Vec<_>, _>>()?
    };

    Ok(rows)
}

#[tauri::command]
pub async fn resolve_sync_conflict(
    app: AppHandle,
    state: State<'_, AppState>,
    req: ResolveConflictLocalRequest,
) -> AppResult<()> {
    let action = req.action.trim();
    if !matches!(action, "keep_server" | "apply_incoming" | "dismiss") {
        return Err(AppError::Validation(
            "การตัดสินต้องเป็น keep_server, apply_incoming หรือ dismiss".into(),
        ));
    }

    let (admin, cfg, cloud_id) = {
        let conn = state
            .db
            .lock()
            .map_err(|_| AppError::Internal("DB lock error".into()))?;
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        let admin = require_permission(&conn, &session, "settings.general")?;
        let cfg = load_device_config(&conn)?;
        let res_str: Option<String> = conn
            .query_row(
                "SELECT resolution FROM sync_conflicts WHERE id = ?1",
                params![req.conflict_id],
                |r| r.get(0),
            )
            .map_err(|_| AppError::NotFound("ไม่พบรายการความขัดแย้ง".into()))?;
        let cloud_id = res_str
            .as_deref()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .and_then(|v| v.get("cloud_id").and_then(|x| x.as_str()).map(|s| s.to_string()));
        (admin, cfg, cloud_id)
    };

    if cfg.mode == "online" && !cfg.server_url.trim().is_empty() {
        if let (Some(cid), Some(token)) = (
            cloud_id.as_deref(),
            cfg.access_token.as_deref().filter(|s| !s.trim().is_empty()),
        ) {
            let client = CloudClient::new();
            client
                .resolve_conflict(&cfg.server_url, token, cid, action, req.note.trim())
                .await
                .map_err(AppError::from)?;
        }
    }

    let now = Local::now().to_rfc3339();
    let new_status = if action == "dismiss" {
        "dismissed"
    } else {
        "resolved"
    };
    {
        let conn = state
            .db
            .lock()
            .map_err(|_| AppError::Internal("DB lock error".into()))?;
        let resolution = serde_json::json!({
            "cloud_id": cloud_id,
            "action": action,
            "note": req.note.trim(),
        })
        .to_string();
        conn.execute(
            "UPDATE sync_conflicts
             SET status = ?1, resolution = ?2, resolved_by = ?3, resolved_at = ?4
             WHERE id = ?5",
            params![new_status, resolution, admin.username, now, req.conflict_id],
        )?;
        let status = compute_sync_status(&conn, "idle", None, None);
        let _ = app.emit("sync:status", &status);
    }

    state.notify_sync();
    Ok(())
}

/// Phase 4.5: Two-tier Backup / Re-sync from Cloud.
/// Creates a local safety backup (`therice_preresync_*.db`), clears synced business tables,
/// resets `last_pulled_cursor = 0`, and pulls the authoritative state from Cloud.
#[tauri::command]
pub async fn resync_from_cloud(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ResyncResult> {
    let (admin, cfg, backup_filename) = {
        let conn = state
            .db
            .lock()
            .map_err(|_| AppError::Internal("DB lock error".into()))?;
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        let admin = require_permission(&conn, &session, "settings.backup")?;
        let cfg = load_device_config(&conn)?;
        if cfg.mode != "online" || cfg.server_url.trim().is_empty() {
            return Err(AppError::Validation(
                "คำสั่ง Re-sync จาก Cloud ใช้ได้เฉพาะเมื่ออยู่ในโหมด Online Sync เท่านั้น".into(),
            ));
        }

        let safety_name = format!(
            "therice_preresync_{}.db",
            Local::now().format("%Y%m%d_%H%M%S")
        );
        let safety_path = state.paths.backups_dir.join(&safety_name);
        perform_online_backup(&conn, &safety_path)?;

        // Clear synced transactional + master data while preserving device_config and current users/roles
        conn.execute_batch(
            "
            BEGIN IMMEDIATE;
            DELETE FROM milling_revisions;
            DELETE FROM milling_outputs;
            DELETE FROM milling_inputs;
            DELETE FROM milling_batches;
            DELETE FROM stock_movements;
            DELETE FROM weigh_tickets;
            DELETE FROM products;
            DELETE FROM companies;
            DELETE FROM warehouses;
            DELETE FROM sync_outbox;
            DELETE FROM sync_conflicts;
            UPDATE device_config SET last_pulled_cursor = 0 WHERE id = 1;
            COMMIT;
            ",
        )?;

        // Enqueue unsynced local master data is NOT needed during resync_from_cloud
        write_audit_log(
            &conn,
            &admin,
            "RESYNC_FROM_CLOUD",
            "database",
            &cfg.mill_id,
            None,
            Some(format!("safety_backup={safety_name}")),
        )?;
        (admin, cfg, safety_name)
    };

    let _ = admin;
    let _ = cfg;
    let db_path = state.paths.db_path.clone();
    let logs_dir = state.paths.logs_dir.clone();
    let client = CloudClient::new();

    let outcome = run_sync_cycle(&db_path, &logs_dir, &client).await?;
    let now = Local::now().to_rfc3339();
    let status = {
        let conn = open_connection(&db_path)?;
        let next_state = if outcome.last_error.is_some() { "error" } else { "idle" };
        compute_sync_status(&conn, next_state, Some(now), outcome.last_error.clone())
    };
    if let Ok(mut g) = state.sync_status.lock() {
        *g = status.clone();
    }
    let _ = app.emit("sync:status", &status);
    let _ = app.emit(
        "sync:data_updated",
        crate::sync::SyncDataUpdatedPayload {
            tables: vec!["all".into()],
            applied_count: outcome.pulled_count,
            latest_seq: outcome.latest_seq,
        },
    );

    Ok(ResyncResult {
        backup_filename,
        pulled_events: outcome.pulled_count,
        latest_seq: outcome.latest_seq,
    })
}

// ---------------------------------------------------------------------------
// Phase 5: Legacy Offline-to-Online Data Migration Commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn migration_preflight(state: State<AppState>) -> AppResult<PreflightReport> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "settings.general")?;
    }
    run_preflight_check(&conn)
}

#[tauri::command]
pub async fn migration_upload(
    app: AppHandle,
    state: State<'_, AppState>,
    req: MigrationUploadRequest,
) -> AppResult<MigrationUploadResult> {
    let (admin, existing_device_id, mill_info, backup_filename) = {
        let conn = state
            .db
            .lock()
            .map_err(|_| AppError::Internal("DB lock error".into()))?;
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        let admin = require_permission(&conn, &session, "settings.general")?;
        require_permission(&conn, &session, "settings.backup")?;

        let preflight = run_preflight_check(&conn)?;
        if !preflight.ready {
            return Err(AppError::Validation(format!(
                "ข้อมูลไม่ผ่านการตรวจสอบ Pre-Flight: {}",
                preflight.errors.join("; ")
            )));
        }

        let cfg = load_device_config(&conn)?;
        let safety_name = format!(
            "therice_premigration_{}.db",
            Local::now().format("%Y%m%d_%H%M%S")
        );
        let safety_path = state.paths.backups_dir.join(&safety_name);
        perform_online_backup(&conn, &safety_path)?;

        let get_s = |k: &str, d: &str| -> String {
            conn.query_row("SELECT value FROM app_settings WHERE key = ?1", params![k], |r| r.get(0))
                .unwrap_or_else(|_| d.to_string())
        };
        let mill_info = (
            get_s("mill_name", "โรงสีข้าว เดอะไรซ์"),
            get_s("mill_address", ""),
            get_s("mill_phone", ""),
            get_s("mill_tax_id", ""),
        );
        (admin, cfg.device_id, mill_info, safety_name)
    };

    let base_url = CloudClient::normalize_base_url(&req.server_url)?;
    let station_code = validate_station_code(&req.station_code)?;
    let device_id = if existing_device_id.trim().is_empty() {
        format!("dev-{}", Uuid::now_v7().simple())
    } else {
        existing_device_id
    };

    let client = CloudClient::new();
    let token_res = match client
        .login(&base_url, &req.username, &req.password, &device_id, None)
        .await
    {
        Ok(res) => res,
        Err(login_err) if req.bootstrap_if_empty => {
            client
                .bootstrap_mill(
                    &base_url,
                    &mill_info.0,
                    &mill_info.1,
                    &mill_info.2,
                    &mill_info.3,
                    &req.username,
                    &admin.full_name,
                    &req.password,
                )
                .await
                .map_err(|_| login_err)?
        }
        Err(e) => return Err(e),
    };

    let device_name = if req.device_name.trim().is_empty() {
        format!("Station {station_code}")
    } else {
        req.device_name.trim().to_string()
    };
    client
        .register_device(
            &base_url,
            &token_res.access_token,
            &device_id,
            &station_code,
            &device_name,
        )
        .await?;

    // Save credentials & server_url (keeping mode='offline' until Parity Verification & Finalize!)
    {
        let conn = state
            .db
            .lock()
            .map_err(|_| AppError::Internal("DB lock error".into()))?;
        let now = Local::now().to_rfc3339();
        conn.execute(
            "UPDATE device_config
             SET server_url = ?1, mill_id = ?2, station_code = ?3, device_id = ?4,
                 access_token = ?5, refresh_token = ?6, updated_at = ?7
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
    }

    let db_path = state.paths.db_path.clone();
    let total_steps = MIGRATION_TABLES_ORDER.len();
    let mut total_uploaded = 0usize;
    let mut total_skipped = 0usize;
    let mut latest_seq = 0i64;

    for (idx, table) in MIGRATION_TABLES_ORDER.iter().enumerate() {
        let rows = {
            let conn = open_connection(&db_path)?;
            extract_migration_rows(&conn, table, &device_id)?
        };
        let total_rows = rows.len();
        let mut uploaded_in_table = 0usize;

        let _ = app.emit(
            "migration:progress",
            MigrationProgressPayload {
                table: (*table).to_string(),
                step_index: idx + 1,
                total_steps,
                uploaded_rows: 0,
                total_rows,
                percent: ((idx * 100) / total_steps) as u8,
            },
        );

        for chunk in rows.chunks(200) {
            let res = client
                .migration_import_chunk(
                    &base_url,
                    &token_res.access_token,
                    &device_id,
                    table,
                    chunk,
                )
                .await?;
            let applied = res.get("applied").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let skipped = res.get("skipped").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let seq = res.get("latest_seq").and_then(|v| v.as_i64()).unwrap_or(0);
            if seq > latest_seq {
                latest_seq = seq;
            }
            total_uploaded += applied;
            total_skipped += skipped;
            uploaded_in_table += chunk.len();

            let pct = (((idx * 100)
                + if total_rows > 0 {
                    (uploaded_in_table * 100) / total_rows
                } else {
                    100
                })
                / total_steps)
                .min(100) as u8;
            let _ = app.emit(
                "migration:progress",
                MigrationProgressPayload {
                    table: (*table).to_string(),
                    step_index: idx + 1,
                    total_steps,
                    uploaded_rows: uploaded_in_table,
                    total_rows,
                    percent: pct,
                },
            );
        }
    }

    let _ = app.emit(
        "migration:progress",
        MigrationProgressPayload {
            table: "completed".into(),
            step_index: total_steps,
            total_steps,
            uploaded_rows: total_uploaded,
            total_rows: total_uploaded + total_skipped,
            percent: 100,
        },
    );

    Ok(MigrationUploadResult {
        backup_filename,
        mill_id: token_res.user.mill_id,
        station_code,
        total_uploaded,
        total_skipped,
        latest_seq,
    })
}

#[tauri::command]
pub async fn migration_verify_parity(
    state: State<'_, AppState>,
) -> AppResult<ParityComparisonResult> {
    let (local, cfg) = {
        let conn = state
            .db
            .lock()
            .map_err(|_| AppError::Internal("DB lock error".into()))?;
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "settings.general")?;
        let local = compute_local_parity(&conn)?;
        let cfg = load_device_config(&conn)?;
        (local, cfg)
    };

    let token = cfg
        .access_token
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| AppError::Validation("ยังไม่ได้เชื่อมต่อกับ Cloud Server".into()))?;

    let client = CloudClient::new();
    let cloud = client.migration_get_parity(&cfg.server_url, token).await?;
    Ok(compare_parity(&local, &cloud))
}

#[tauri::command]
pub fn migration_finalize_online(
    app: AppHandle,
    state: State<AppState>,
    latest_seq: i64,
) -> AppResult<DeviceConfigDto> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let admin = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        let admin = require_permission(&conn, &session, "settings.general")?;
        require_permission(&conn, &session, "settings.backup")?;
        admin
    };

    let cfg = load_device_config(&conn)?;
    if cfg.server_url.trim().is_empty() || cfg.station_code.trim().is_empty() {
        return Err(AppError::Validation(
            "ยังไม่ได้ตั้งค่า Server URL หรือ Station Code สำหรับเปิดโหมด Online Sync".into(),
        ));
    }

    let now = Local::now().to_rfc3339();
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
        let _ = conn.execute(
            &format!("UPDATE {table} SET mill_id = ?1, synced_at = COALESCE(synced_at, ?2)"),
            params![cfg.mill_id, now],
        );
    }

    conn.execute("DELETE FROM sync_outbox", [])?;
    conn.execute(
        "UPDATE device_config SET mode = 'online', last_pulled_cursor = ?1, updated_at = ?2 WHERE id = 1",
        params![latest_seq, now],
    )?;

    write_audit_log(
        &conn,
        &admin,
        "MIGRATION_FINALIZED_ONLINE",
        "device_config",
        &cfg.station_code,
        None,
        Some(format!("latest_seq={latest_seq}")),
    )?;

    let status = compute_sync_status(&conn, "idle", Some(now.clone()), None);
    if let Ok(mut g) = state.sync_status.lock() {
        *g = status.clone();
    }
    let _ = app.emit("sync:status", &status);
    state.notify_sync();

    Ok(DeviceConfigDto {
        mode: "online".into(),
        server_url: cfg.server_url,
        mill_id: cfg.mill_id,
        station_code: cfg.station_code,
        device_id: cfg.device_id,
        last_pulled_cursor: latest_seq,
        has_tokens: true,
        updated_at: now,
    })
}
