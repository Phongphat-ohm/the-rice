use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Local;
use futures_util::StreamExt;
use rusqlite::{params, Connection};
use serde_json::Value;
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;

use crate::db::open_connection;
use crate::error::{AppError, AppResult};
use crate::sync::apply::apply_pulled_events;
use crate::sync::client::{CloudCallError, CloudClient, CloudPushEvent, CloudPushEventResult};
use crate::sync::{SyncDataUpdatedPayload, SyncStatusPayload};

#[derive(Debug, Clone)]
pub struct LoadedDeviceConfig {
    pub mode: String,
    pub server_url: String,
    pub mill_id: String,
    pub station_code: String,
    pub device_id: String,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub last_pulled_cursor: i64,
    pub updated_at: String,
}

pub fn load_device_config(conn: &Connection) -> AppResult<LoadedDeviceConfig> {
    conn.query_row(
        "SELECT mode, server_url, mill_id, station_code, device_id,
                access_token, refresh_token, last_pulled_cursor, updated_at
         FROM device_config WHERE id = 1",
        [],
        |r| {
            Ok(LoadedDeviceConfig {
                mode: r.get(0)?,
                server_url: r.get(1)?,
                mill_id: r.get(2)?,
                station_code: r.get(3)?,
                device_id: r.get(4)?,
                access_token: r.get(5)?,
                refresh_token: r.get(6)?,
                last_pulled_cursor: r.get(7)?,
                updated_at: r.get(8)?,
            })
        },
    )
    .map_err(AppError::Database)
}

pub fn compute_sync_status(
    conn: &Connection,
    state_label: &str,
    last_synced_at: Option<String>,
    last_error: Option<String>,
) -> SyncStatusPayload {
    let cfg = load_device_config(conn).unwrap_or(LoadedDeviceConfig {
        mode: "offline".into(),
        server_url: String::new(),
        mill_id: String::new(),
        station_code: String::new(),
        device_id: String::new(),
        access_token: None,
        refresh_token: None,
        last_pulled_cursor: 0,
        updated_at: String::new(),
    });
    let pending_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sync_outbox WHERE pushed_at IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let conflict_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sync_conflicts WHERE status = 'pending'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let effective_state = if cfg.mode != "online" {
        "offline".to_string()
    } else {
        state_label.to_string()
    };

    SyncStatusPayload {
        mode: cfg.mode,
        state: effective_state,
        station_code: cfg.station_code,
        server_url: cfg.server_url,
        pending_count,
        conflict_count,
        last_synced_at,
        last_error,
    }
}

pub struct SyncCycleOutcome {
    pub pushed_count: usize,
    pub pulled_count: usize,
    pub conflict_count: usize,
    pub touched_tables: Vec<String>,
    pub latest_seq: i64,
    pub last_error: Option<String>,
}

async fn ensure_fresh_access_token(
    db_path: &Path,
    client: &CloudClient,
    cfg: &mut LoadedDeviceConfig,
) -> AppResult<String> {
    let refresh = cfg
        .refresh_token
        .clone()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            AppError::Validation("ไม่พบ Refresh Token กรุณาเชื่อมต่อ Online Sync ใหม่".into())
        })?;

    let refreshed = client
        .refresh(&cfg.server_url, &refresh)
        .await
        .map_err(AppError::from)?;

    let now = Local::now().to_rfc3339();
    let conn = open_connection(db_path)?;
    conn.execute(
        "UPDATE device_config SET access_token = ?1, refresh_token = ?2, updated_at = ?3 WHERE id = 1",
        params![refreshed.access_token, refreshed.refresh_token, now],
    )?;
    cfg.access_token = Some(refreshed.access_token.clone());
    cfg.refresh_token = Some(refreshed.refresh_token);
    Ok(refreshed.access_token)
}

fn read_pending_outbox_batch(db_path: &Path) -> AppResult<Vec<CloudPushEvent>> {
    let conn = open_connection(db_path)?;
    let mut stmt = conn.prepare(
        "SELECT event_id, entity_table, entity_uuid, operation, payload_json
         FROM sync_outbox
         WHERE pushed_at IS NULL
         ORDER BY id ASC
         LIMIT 100",
    )?;
    let rows = stmt.query_map([], |r| {
        let payload_str: String = r.get(4)?;
        let payload: Value = serde_json::from_str(&payload_str).unwrap_or(Value::Null);
        Ok(CloudPushEvent {
            event_id: r.get(0)?,
            entity_table: r.get(1)?,
            entity_uuid: r.get(2)?,
            operation: r.get(3)?,
            payload,
        })
    })?;
    let list = rows.collect::<Result<Vec<_>, _>>()?;
    Ok(list)
}

fn record_push_results(
    db_path: &Path,
    results: Vec<CloudPushEventResult>,
) -> AppResult<(usize, usize, Option<String>)> {
    let conn = open_connection(db_path)?;
    let now = Local::now().to_rfc3339();
    let mut pushed = 0usize;
    let mut conflicts = 0usize;
    let mut last_rejected_reason: Option<String> = None;

    for res in results {
        match res {
            CloudPushEventResult::Applied { event_id, .. }
            | CloudPushEventResult::Duplicate { event_id, .. } => {
                conn.execute(
                    "UPDATE sync_outbox SET pushed_at = ?1 WHERE event_id = ?2",
                    params![now, event_id],
                )?;
                pushed += 1;
            }
            CloudPushEventResult::Conflict {
                event_id,
                conflict_id,
                reason,
            } => {
                let meta_row: Option<(String, String, String)> = conn
                    .query_row(
                        "SELECT entity_table, entity_uuid, payload_json FROM sync_outbox WHERE event_id = ?1",
                        params![event_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .ok();
                conn.execute(
                    "UPDATE sync_outbox SET pushed_at = ?1 WHERE event_id = ?2",
                    params![now, event_id],
                )?;
                if let Some((entity_table, entity_uuid, incoming_json)) = meta_row {
                    let exists: bool = conn
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM sync_conflicts WHERE event_id = ?1)",
                            params![event_id],
                            |r| r.get(0),
                        )
                        .unwrap_or(false);
                    if !exists {
                        let res_meta = serde_json::json!({ "cloud_id": conflict_id }).to_string();
                        conn.execute(
                            "INSERT INTO sync_conflicts (
                                event_id, entity_table, entity_uuid, local_json, incoming_json,
                                reason, status, resolution, created_at
                             ) VALUES (?1, ?2, ?3, '{}', ?4, ?5, 'pending', ?6, ?7)",
                            params![
                                event_id,
                                entity_table,
                                entity_uuid,
                                incoming_json,
                                reason,
                                res_meta,
                                now
                            ],
                        )?;
                    }
                }
                conflicts += 1;
            }
            CloudPushEventResult::Rejected { event_id, reason } => {
                conn.execute(
                    "UPDATE sync_outbox SET retry_count = retry_count + 1 WHERE event_id = ?1",
                    params![event_id],
                )?;
                let meta_row: Option<(String, String, String, i64)> = conn
                    .query_row(
                        "SELECT entity_table, entity_uuid, payload_json, retry_count
                         FROM sync_outbox WHERE event_id = ?1",
                        params![event_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .ok();
                if let Some((entity_table, entity_uuid, incoming_json, retries)) = meta_row {
                    if retries >= 3 {
                        // Permanently rejected by server: move to sync_conflicts so it stops
                        // sticking pending_count forever and admin can inspect/dismiss it.
                        conn.execute(
                            "UPDATE sync_outbox SET pushed_at = ?1 WHERE event_id = ?2",
                            params![now, event_id],
                        )?;
                        let exists: bool = conn
                            .query_row(
                                "SELECT EXISTS(SELECT 1 FROM sync_conflicts WHERE event_id = ?1)",
                                params![event_id],
                                |r| r.get(0),
                            )
                            .unwrap_or(false);
                        if !exists {
                            conn.execute(
                                "INSERT INTO sync_conflicts (
                                    event_id, entity_table, entity_uuid, local_json, incoming_json,
                                    reason, status, resolution, created_at
                                 ) VALUES (?1, ?2, ?3, '{}', ?4, ?5, 'pending', '{}', ?6)",
                                params![
                                    event_id,
                                    entity_table,
                                    entity_uuid,
                                    incoming_json,
                                    format!("ซิงค์ถูกปฏิเสธจากเซิร์ฟเวอร์: {reason}"),
                                    now
                                ],
                            )?;
                        }
                        conflicts += 1;
                    } else if last_rejected_reason.is_none() {
                        last_rejected_reason = Some(reason);
                    }
                }
            }
        }
    }
    Ok((pushed, conflicts, last_rejected_reason))
}

/// Runs one full Push + Pull cycle against `the-rice-server`.
/// Opens short-lived SQLite connections per step so no `!Sync` handle crosses `.await`.
pub async fn run_sync_cycle(
    db_path: &Path,
    logs_dir: &Path,
    client: &CloudClient,
) -> AppResult<SyncCycleOutcome> {
    let mut cfg = {
        let conn = open_connection(db_path)?;
        load_device_config(&conn)?
    };
    if cfg.mode != "online" || cfg.server_url.trim().is_empty() {
        return Ok(SyncCycleOutcome {
            pushed_count: 0,
            pulled_count: 0,
            conflict_count: 0,
            touched_tables: vec![],
            latest_seq: cfg.last_pulled_cursor,
            last_error: None,
        });
    }

    let mut access_token = match cfg.access_token.clone().filter(|s| !s.trim().is_empty()) {
        Some(t) => t,
        None => ensure_fresh_access_token(db_path, client, &mut cfg).await?,
    };

    let mut total_pushed = 0usize;
    let mut total_conflicts = 0usize;
    let mut latest_seq = cfg.last_pulled_cursor;
    let mut last_rejected_error: Option<String> = None;

    // 1. Drain pending outbox in batches of 100
    loop {
        let wire_events = read_pending_outbox_batch(db_path)?;
        let batch_len = wire_events.len();
        if batch_len == 0 {
            break;
        }

        let push_res = match client
            .push_events(&cfg.server_url, &access_token, &cfg.device_id, &wire_events)
            .await
        {
            Ok(r) => r,
            Err(CloudCallError::Unauthorized) => {
                access_token = ensure_fresh_access_token(db_path, client, &mut cfg).await?;
                client
                    .push_events(&cfg.server_url, &access_token, &cfg.device_id, &wire_events)
                    .await
                    .map_err(AppError::from)?
            }
            Err(e) => return Err(AppError::from(e)),
        };

        if push_res.latest_seq > latest_seq {
            latest_seq = push_res.latest_seq;
        }

        let (p, c, rej_err) = record_push_results(db_path, push_res.results)?;
        total_pushed += p;
        total_conflicts += c;
        if last_rejected_error.is_none() && rej_err.is_some() {
            last_rejected_error = rej_err;
        }

        if batch_len < 100 || (p == 0 && c == 0) {
            break;
        }
    }

    // 2. Pull delta from Cloud until caught up
    let mut cursor = cfg.last_pulled_cursor;
    let mut total_pulled = 0usize;
    let mut touched_all = std::collections::HashSet::new();

    loop {
        let pull_res = match client
            .pull_events(&cfg.server_url, &access_token, cursor, 200)
            .await
        {
            Ok(r) => r,
            Err(CloudCallError::Unauthorized) => {
                access_token = ensure_fresh_access_token(db_path, client, &mut cfg).await?;
                client
                    .pull_events(&cfg.server_url, &access_token, cursor, 200)
                    .await
                    .map_err(AppError::from)?
            }
            Err(e) => return Err(AppError::from(e)),
        };

        if pull_res.latest_seq > latest_seq {
            latest_seq = pull_res.latest_seq;
        }

        let remote_events: Vec<_> = pull_res
            .events
            .into_iter()
            .filter(|ev| ev.origin_device_id != cfg.device_id)
            .collect();

        if !remote_events.is_empty() {
            let mut conn = open_connection(db_path)?;
            let touched = apply_pulled_events(&mut conn, logs_dir, &remote_events, &cfg.mill_id)?;
            for t in touched {
                touched_all.insert(t);
            }
            total_pulled += remote_events.len();
        }

        if pull_res.next_cursor > cursor {
            cursor = pull_res.next_cursor;
            let conn = open_connection(db_path)?;
            conn.execute(
                "UPDATE device_config SET last_pulled_cursor = ?1 WHERE id = 1",
                params![cursor],
            )?;
        }

        if !pull_res.has_more {
            break;
        }
    }

    let mut touched_tables: Vec<String> = touched_all.into_iter().collect();
    touched_tables.sort();

    Ok(SyncCycleOutcome {
        pushed_count: total_pushed,
        pulled_count: total_pulled,
        conflict_count: total_conflicts,
        touched_tables,
        latest_seq,
        last_error: last_rejected_error,
    })
}

/// Spawns the background sync worker (Immediate Push + SSE + 30s fallback + backoff).
pub fn spawn_sync_worker(
    app_handle: AppHandle,
    db_path: PathBuf,
    logs_dir: PathBuf,
    sync_notify: Arc<Notify>,
    shared_status: Arc<Mutex<SyncStatusPayload>>,
) {
    let sse_notify = sync_notify.clone();
    let sse_db_path = db_path.clone();

    // SSE listener loop (wakes sync_notify whenever another station pushes)
    tauri::async_runtime::spawn(async move {
        let client = CloudClient::new();
        let mut backoff_secs = 2u64;
        loop {
            let cfg_opt = open_connection(&sse_db_path)
                .ok()
                .and_then(|c| load_device_config(&c).ok());

            let Some(cfg) = cfg_opt else {
                tokio::time::sleep(Duration::from_secs(5)).await;
                continue;
            };
            if cfg.mode != "online" || cfg.server_url.trim().is_empty() {
                backoff_secs = 2;
                tokio::time::sleep(Duration::from_secs(5)).await;
                continue;
            }
            let Some(token) = cfg.access_token.filter(|s| !s.trim().is_empty()) else {
                tokio::time::sleep(Duration::from_secs(5)).await;
                continue;
            };

            match client.open_sse_stream(&cfg.server_url, &token).await {
                Ok(resp) => {
                    backoff_secs = 2;
                    let mut stream = resp.bytes_stream();
                    let mut buffer = String::new();
                    while let Some(chunk_res) = stream.next().await {
                        match chunk_res {
                            Ok(bytes) => {
                                buffer.push_str(&String::from_utf8_lossy(&bytes));
                                if buffer.contains("event: sync_update")
                                    || buffer.contains("event: resync")
                                {
                                    sse_notify.notify_one();
                                    buffer.clear();
                                } else if buffer.len() > 8192 {
                                    buffer.clear();
                                }
                            }
                            Err(_) => break,
                        }
                    }
                }
                Err(_) => {
                    tokio::time::sleep(Duration::from_secs(backoff_secs)).await;
                    backoff_secs = (backoff_secs * 2).min(60);
                }
            }
        }
    });

    // Main Push + Pull loop (immediate on notify + 30s fallback polling)
    tauri::async_runtime::spawn(async move {
        let client = CloudClient::new();
        let mut last_synced_at: Option<String> = None;
        let mut backoff_secs = 2u64;

        loop {
            let is_online = open_connection(&db_path)
                .ok()
                .and_then(|c| load_device_config(&c).ok())
                .map(|c| c.mode == "online" && !c.server_url.trim().is_empty())
                .unwrap_or(false);

            if !is_online {
                if let Ok(conn) = open_connection(&db_path) {
                    let status = compute_sync_status(&conn, "offline", last_synced_at.clone(), None);
                    if let Ok(mut g) = shared_status.lock() {
                        *g = status.clone();
                    }
                    let _ = app_handle.emit("sync:status", &status);
                }
                tokio::select! {
                    _ = sync_notify.notified() => {}
                    _ = tokio::time::sleep(Duration::from_secs(15)) => {}
                }
                continue;
            }

            if let Ok(conn) = open_connection(&db_path) {
                let syncing = compute_sync_status(&conn, "syncing", last_synced_at.clone(), None);
                if let Ok(mut g) = shared_status.lock() {
                    *g = syncing.clone();
                }
                let _ = app_handle.emit("sync:status", &syncing);
            }

            match run_sync_cycle(&db_path, &logs_dir, &client).await {
                Ok(outcome) => {
                    backoff_secs = 2;
                    last_synced_at = Some(Local::now().to_rfc3339());
                    if let Ok(conn) = open_connection(&db_path) {
                        let next_state = if outcome.last_error.is_some() { "error" } else { "idle" };
                        let status = compute_sync_status(
                            &conn,
                            next_state,
                            last_synced_at.clone(),
                            outcome.last_error.clone(),
                        );
                        if let Ok(mut g) = shared_status.lock() {
                            *g = status.clone();
                        }
                        let _ = app_handle.emit("sync:status", &status);
                    }

                    if outcome.pulled_count > 0 && !outcome.touched_tables.is_empty() {
                        let _ = app_handle.emit(
                            "sync:data_updated",
                            SyncDataUpdatedPayload {
                                tables: outcome.touched_tables,
                                applied_count: outcome.pulled_count,
                                latest_seq: outcome.latest_seq,
                            },
                        );
                    }
                    if outcome.conflict_count > 0 {
                        let _ = app_handle.emit("sync:conflict", outcome.conflict_count);
                    }

                    tokio::select! {
                        _ = sync_notify.notified() => {}
                        _ = tokio::time::sleep(Duration::from_secs(30)) => {}
                    }
                }
                Err(err) => {
                    if let Ok(conn) = open_connection(&db_path) {
                        let err_status = compute_sync_status(
                            &conn,
                            "error",
                            last_synced_at.clone(),
                            Some(err.to_string()),
                        );
                        if let Ok(mut g) = shared_status.lock() {
                            *g = err_status.clone();
                        }
                        let _ = app_handle.emit("sync:status", &err_status);
                    }

                    let wait = backoff_secs;
                    backoff_secs = (backoff_secs * 2).min(60);
                    tokio::select! {
                        _ = sync_notify.notified() => {}
                        _ = tokio::time::sleep(Duration::from_secs(wait)) => {}
                    }
                }
            }
        }
    });
}
