pub mod apply;
pub mod client;
pub mod migration;
pub mod worker;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceConfigDto {
    pub mode: String, // "offline" | "online"
    pub server_url: String,
    pub mill_id: String,
    pub station_code: String,
    pub device_id: String,
    pub last_pulled_cursor: i64,
    pub has_tokens: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncStatusPayload {
    pub mode: String,  // "offline" | "online"
    pub state: String, // "offline" | "idle" | "syncing" | "error"
    pub station_code: String,
    pub server_url: String,
    pub pending_count: i64,
    pub conflict_count: i64,
    pub last_synced_at: Option<String>,
    pub last_error: Option<String>,
}

impl Default for SyncStatusPayload {
    fn default() -> Self {
        Self {
            mode: "offline".into(),
            state: "offline".into(),
            station_code: String::new(),
            server_url: String::new(),
            pending_count: 0,
            conflict_count: 0,
            last_synced_at: None,
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncDataUpdatedPayload {
    pub tables: Vec<String>,
    pub applied_count: usize,
    pub latest_seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConflictDto {
    pub id: i64,
    pub cloud_id: Option<String>,
    pub event_id: String,
    pub entity_table: String,
    pub entity_uuid: String,
    pub local_json: Value,
    pub incoming_json: Value,
    pub reason: String,
    pub status: String,
    pub resolution: Option<Value>,
    pub resolved_by: Option<String>,
    pub resolved_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigureOnlineSyncRequest {
    pub server_url: String,
    pub station_code: String,
    pub device_name: String,
    pub username: String,
    pub password: String,
    pub mill_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolveConflictLocalRequest {
    pub conflict_id: i64,
    pub action: String, // "keep_server" | "apply_incoming" | "dismiss"
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResyncResult {
    pub backup_filename: String,
    pub pulled_events: usize,
    pub latest_seq: i64,
}
