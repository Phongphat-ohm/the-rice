use std::time::Duration;

use reqwest::{Client, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone)]
pub struct CloudClient {
    http: Client,
    sse_http: Client,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CloudTokenResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub user: CloudUserRef,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CloudUserRef {
    #[serde(default)]
    pub id: String,
    pub mill_id: String,
    pub username: String,
    #[serde(default)]
    pub full_name: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub role_code: String,
    #[serde(default)]
    pub is_super_admin: bool,
    #[serde(default)]
    pub must_change_password: bool,
    #[serde(default)]
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CloudSettingsPayload {
    pub mill_name: String,
    #[serde(default)]
    pub mill_address: String,
    #[serde(default)]
    pub mill_phone: String,
    #[serde(default)]
    pub mill_tax_id: String,
    #[serde(default = "default_buy_prefix")]
    pub buy_prefix: String,
    #[serde(default = "default_sell_prefix")]
    pub sell_prefix: String,
    #[serde(default = "default_rounding_mode")]
    pub rounding_mode: String,
    #[serde(default = "default_paper_size")]
    pub default_paper_size: String,
    #[serde(default = "default_queue_slip_width")]
    pub queue_slip_width: String,
    #[serde(default)]
    pub auto_open_queue_slip: bool,
    #[serde(default)]
    pub sig_weigher_name: String,
    #[serde(default)]
    pub sig_payer_name: String,
    #[serde(default)]
    pub sig_receiver_name: String,
    #[serde(default)]
    pub allow_manual_signer_edit: bool,
}

fn default_buy_prefix() -> String {
    "BUY".into()
}
fn default_sell_prefix() -> String {
    "SELL".into()
}
fn default_rounding_mode() -> String {
    "two_decimals".into()
}
fn default_paper_size() -> String {
    "a5_landscape".into()
}
fn default_queue_slip_width() -> String {
    "80mm".into()
}

#[derive(Debug, Clone, Serialize)]
pub struct CloudPushEvent {
    pub event_id: String,
    pub entity_table: String,
    pub entity_uuid: String,
    pub operation: String,
    pub payload: Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CloudPushResponse {
    pub latest_seq: i64,
    pub applied_count: usize,
    pub results: Vec<CloudPushEventResult>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum CloudPushEventResult {
    Applied {
        event_id: String,
        seq: i64,
    },
    Duplicate {
        event_id: String,
        seq: Option<i64>,
    },
    Conflict {
        event_id: String,
        conflict_id: String,
        reason: String,
    },
    Rejected {
        event_id: String,
        reason: String,
    },
}

#[derive(Debug, Clone, Deserialize)]
pub struct CloudPullEvent {
    pub seq: i64,
    pub event_id: String,
    pub entity_table: String,
    pub entity_uuid: String,
    pub operation: String,
    pub payload: Value,
    pub origin_device_id: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CloudPullResponse {
    pub events: Vec<CloudPullEvent>,
    pub next_cursor: i64,
    pub has_more: bool,
    pub latest_seq: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CloudConflictItem {
    pub id: String,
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

#[derive(Debug)]
pub enum CloudCallError {
    Unauthorized,
    Http(String),
}

impl From<CloudCallError> for AppError {
    fn from(err: CloudCallError) -> Self {
        match err {
            CloudCallError::Unauthorized => {
                AppError::Unauthorized
            }
            CloudCallError::Http(msg) => AppError::Validation(msg),
        }
    }
}

impl CloudClient {
    pub fn new() -> Self {
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .build()
            .expect("build reqwest client");
        let sse_http = Client::builder()
            .connect_timeout(Duration::from_secs(8))
            .build()
            .expect("build reqwest SSE client");
        Self { http, sse_http }
    }

    pub fn normalize_base_url(raw: &str) -> AppResult<String> {
        let trimmed = raw.trim().trim_end_matches('/');
        if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
            return Err(AppError::Validation(
                "Server URL ต้องขึ้นต้นด้วย http:// หรือ https://".into(),
            ));
        }
        Ok(trimmed.to_string())
    }

    async fn parse_error_message(resp: Response) -> String {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if let Ok(val) = serde_json::from_str::<Value>(&text) {
            if let Some(msg) = val
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
            {
                return msg.to_string();
            }
        }
        format!("เซิร์ฟเวอร์ตอบกลับผิดพลาด (HTTP {})", status.as_u16())
    }

    pub async fn login(
        &self,
        base_url: &str,
        username: &str,
        password: &str,
        device_id: &str,
        mill_id: Option<&str>,
    ) -> AppResult<CloudTokenResponse> {
        let mut body = json!({
            "username": username.trim(),
            "password": password,
            "device_id": device_id,
        });
        if let Some(mid) = mill_id.map(str::trim).filter(|s| !s.is_empty()) {
            body["mill_id"] = json!(mid);
        }

        let resp = self
            .http
            .post(format!("{base_url}/api/v1/auth/login"))
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::Validation(format!("เชื่อมต่อเซิร์ฟเวอร์ไม่ได้: {e}")))?;

        if !resp.status().is_success() {
            return Err(AppError::Validation(Self::parse_error_message(resp).await));
        }

        resp.json::<CloudTokenResponse>()
            .await
            .map_err(|e| AppError::Internal(format!("อ่านผลลัพธ์ login ไม่ได้: {e}")))
    }

    pub async fn refresh(
        &self,
        base_url: &str,
        refresh_token: &str,
    ) -> Result<CloudTokenResponse, CloudCallError> {
        let resp = self
            .http
            .post(format!("{base_url}/api/v1/auth/refresh"))
            .json(&json!({ "refresh_token": refresh_token }))
            .send()
            .await
            .map_err(|e| CloudCallError::Http(format!("เชื่อมต่อเซิร์ฟเวอร์ไม่ได้: {e}")))?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            return Err(CloudCallError::Unauthorized);
        }
        if !resp.status().is_success() {
            return Err(CloudCallError::Http(Self::parse_error_message(resp).await));
        }
        resp.json::<CloudTokenResponse>()
            .await
            .map_err(|e| CloudCallError::Http(format!("อ่านผลลัพธ์ refresh ไม่ได้: {e}")))
    }

    pub async fn register_device(
        &self,
        base_url: &str,
        access_token: &str,
        device_id: &str,
        station_code: &str,
        device_name: &str,
    ) -> AppResult<()> {
        let resp = self
            .http
            .post(format!("{base_url}/api/v1/devices/register"))
            .bearer_auth(access_token)
            .json(&json!({
                "device_id": device_id,
                "station_code": station_code,
                "device_name": device_name,
            }))
            .send()
            .await
            .map_err(|e| AppError::Validation(format!("ลงทะเบียนเครื่องไม่สำเร็จ: {e}")))?;

        if !resp.status().is_success() {
            return Err(AppError::Validation(Self::parse_error_message(resp).await));
        }
        Ok(())
    }

    pub async fn get_settings(
        &self,
        base_url: &str,
        access_token: &str,
    ) -> AppResult<CloudSettingsPayload> {
        let resp = self
            .http
            .get(format!("{base_url}/api/v1/settings"))
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|e| AppError::Validation(format!("ดึงข้อมูลการตั้งค่าจากเซิร์ฟเวอร์ไม่สำเร็จ: {e}")))?;

        if !resp.status().is_success() {
            return Err(AppError::Validation(Self::parse_error_message(resp).await));
        }
        resp.json::<CloudSettingsPayload>()
            .await
            .map_err(|e| AppError::Internal(format!("อ่านข้อมูลการตั้งค่าจากเซิร์ฟเวอร์ไม่ได้: {e}")))
    }

    pub async fn push_events(
        &self,
        base_url: &str,
        access_token: &str,
        device_id: &str,
        events: &[CloudPushEvent],
    ) -> Result<CloudPushResponse, CloudCallError> {
        let resp = self
            .http
            .post(format!("{base_url}/api/v1/sync/push"))
            .bearer_auth(access_token)
            .json(&json!({
                "device_id": device_id,
                "events": events,
            }))
            .send()
            .await
            .map_err(|e| CloudCallError::Http(format!("ส่งข้อมูล Sync ไม่สำเร็จ: {e}")))?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            return Err(CloudCallError::Unauthorized);
        }
        if !resp.status().is_success() {
            return Err(CloudCallError::Http(Self::parse_error_message(resp).await));
        }
        resp.json::<CloudPushResponse>()
            .await
            .map_err(|e| CloudCallError::Http(format!("อ่านผลลัพธ์ sync/push ไม่ได้: {e}")))
    }

    pub async fn pull_events(
        &self,
        base_url: &str,
        access_token: &str,
        cursor: i64,
        limit: i64,
    ) -> Result<CloudPullResponse, CloudCallError> {
        let resp = self
            .http
            .get(format!(
                "{base_url}/api/v1/sync/pull?cursor={cursor}&limit={limit}"
            ))
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|e| CloudCallError::Http(format!("ดึงข้อมูล Sync ไม่สำเร็จ: {e}")))?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            return Err(CloudCallError::Unauthorized);
        }
        if !resp.status().is_success() {
            return Err(CloudCallError::Http(Self::parse_error_message(resp).await));
        }
        resp.json::<CloudPullResponse>()
            .await
            .map_err(|e| CloudCallError::Http(format!("อ่านผลลัพธ์ sync/pull ไม่ได้: {e}")))
    }

    pub async fn list_conflicts(
        &self,
        base_url: &str,
        access_token: &str,
        status: Option<&str>,
    ) -> Result<Vec<CloudConflictItem>, CloudCallError> {
        let url = match status {
            Some(st) if !st.is_empty() => format!("{base_url}/api/v1/conflicts?status={st}"),
            _ => format!("{base_url}/api/v1/conflicts"),
        };
        let resp = self
            .http
            .get(url)
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|e| CloudCallError::Http(format!("ดึงรายการความขัดแย้งไม่ได้: {e}")))?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            return Err(CloudCallError::Unauthorized);
        }
        if !resp.status().is_success() {
            return Err(CloudCallError::Http(Self::parse_error_message(resp).await));
        }
        resp.json::<Vec<CloudConflictItem>>()
            .await
            .map_err(|e| CloudCallError::Http(format!("อ่านรายการความขัดแย้งไม่ได้: {e}")))
    }

    pub async fn resolve_conflict(
        &self,
        base_url: &str,
        access_token: &str,
        cloud_conflict_id: &str,
        action: &str,
        note: &str,
    ) -> Result<CloudConflictItem, CloudCallError> {
        let resp = self
            .http
            .post(format!("{base_url}/api/v1/conflicts/{cloud_conflict_id}/resolve"))
            .bearer_auth(access_token)
            .json(&json!({
                "action": action,
                "note": note,
            }))
            .send()
            .await
            .map_err(|e| CloudCallError::Http(format!("ส่งคำสั่งแก้ข้อขัดแย้งไม่ได้: {e}")))?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            return Err(CloudCallError::Unauthorized);
        }
        if !resp.status().is_success() {
            return Err(CloudCallError::Http(Self::parse_error_message(resp).await));
        }
        resp.json::<CloudConflictItem>()
            .await
            .map_err(|e| CloudCallError::Http(format!("อ่านผลลัพธ์แก้ข้อขัดแย้งไม่ได้: {e}")))
    }

    pub async fn open_sse_stream(
        &self,
        base_url: &str,
        access_token: &str,
    ) -> Result<Response, CloudCallError> {
        let resp = self
            .sse_http
            .get(format!("{base_url}/api/v1/sync/stream"))
            .bearer_auth(access_token)
            .header("Accept", "text/event-stream")
            .send()
            .await
            .map_err(|e| CloudCallError::Http(format!("เชื่อมต่อ SSE ไม่สำเร็จ: {e}")))?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            return Err(CloudCallError::Unauthorized);
        }
        if !resp.status().is_success() {
            return Err(CloudCallError::Http(Self::parse_error_message(resp).await));
        }
        Ok(resp)
    }

    pub async fn bootstrap_mill(
        &self,
        base_url: &str,
        mill_name: &str,
        mill_address: &str,
        mill_phone: &str,
        mill_tax_id: &str,
        admin_username: &str,
        admin_full_name: &str,
        admin_password: &str,
    ) -> AppResult<CloudTokenResponse> {
        let resp = self
            .http
            .post(format!("{base_url}/api/v1/setup/bootstrap"))
            .json(&json!({
                "mill_name": mill_name,
                "mill_address": mill_address,
                "mill_phone": mill_phone,
                "mill_tax_id": mill_tax_id,
                "admin_username": admin_username,
                "admin_full_name": admin_full_name,
                "admin_password": admin_password,
            }))
            .send()
            .await
            .map_err(|e| AppError::Validation(format!("เชื่อมต่อเซิร์ฟเวอร์ไม่ได้: {e}")))?;

        if !resp.status().is_success() {
            return Err(AppError::Validation(Self::parse_error_message(resp).await));
        }
        resp.json::<CloudTokenResponse>()
            .await
            .map_err(|e| AppError::Internal(format!("อ่านผลลัพธ์ bootstrap ไม่ได้: {e}")))
    }

    pub async fn migration_import_chunk(
        &self,
        base_url: &str,
        access_token: &str,
        device_id: &str,
        entity_table: &str,
        rows: &[Value],
    ) -> AppResult<Value> {
        let resp = self
            .http
            .post(format!("{base_url}/api/v1/migration/import"))
            .bearer_auth(access_token)
            .json(&json!({
                "device_id": device_id,
                "entity_table": entity_table,
                "rows": rows,
            }))
            .send()
            .await
            .map_err(|e| AppError::Validation(format!("อัปโหลดข้อมูลตาราง {entity_table} ไม่สำเร็จ: {e}")))?;

        if !resp.status().is_success() {
            return Err(AppError::Validation(Self::parse_error_message(resp).await));
        }
        resp.json::<Value>()
            .await
            .map_err(|e| AppError::Internal(format!("อ่านผลลัพธ์ import ไม่ได้: {e}")))
    }

    pub async fn migration_get_parity(
        &self,
        base_url: &str,
        access_token: &str,
    ) -> AppResult<crate::sync::migration::MigrationParitySnapshot> {
        let resp = self
            .http
            .get(format!("{base_url}/api/v1/migration/parity"))
            .bearer_auth(access_token)
            .send()
            .await
            .map_err(|e| AppError::Validation(format!("ดึงข้อมูล Parity จาก Cloud ไม่สำเร็จ: {e}")))?;

        if !resp.status().is_success() {
            return Err(AppError::Validation(Self::parse_error_message(resp).await));
        }
        resp.json::<crate::sync::migration::MigrationParitySnapshot>()
            .await
            .map_err(|e| AppError::Internal(format!("อ่านผลลัพธ์ Parity ไม่ได้: {e}")))
    }
}
