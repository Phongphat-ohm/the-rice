use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::{DateTime, Datelike, FixedOffset, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sqlx::{Postgres, Row, Transaction};
use the_rice_core::{
    calculator::{round2, RoundingMode},
    custom_milling::{
        calculate_custom_milling_fee, calculate_custom_milling_order_summary,
        calculate_custom_milling_run_summary, format_bag_tag_code, format_custom_milling_order_no,
        mask_phone_pdpa, parse_custom_milling_qr, validate_bag_transition,
        validate_order_transition, validate_run_transition, ByproductKind,
        CustomMillingBagStatus, CustomMillingFeeInput, CustomMillingOrderStatus,
        CustomMillingOrderSummaryInput, CustomMillingRunByproductInput,
        CustomMillingRunOrderOutputInput, CustomMillingRunStatus, FeeMode, FeeUnit,
        ParsedCustomMillingQr,
    },
    validation::{parse_date_exclusive_upper_bound, parse_date_lower_bound, validate_payment_method},
};
use uuid::Uuid;

use crate::error::{ServerError, ServerResult};
use crate::middleware::auth::AuthContext;
use crate::services::sync_engine::append_sync_event;
use crate::state::AppState;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn bangkok_now() -> DateTime<FixedOffset> {
    let tz = FixedOffset::east_opt(7 * 3600).expect("UTC+7 valid");
    Utc::now().with_timezone(&tz)
}

fn normalize_phone(raw: &str) -> String {
    raw.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn generate_public_token() -> String {
    let mut bytes = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn extract_client_ip(headers: &HeaderMap) -> String {
    if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
        if let Some(first) = xff.split(',').next().map(str::trim).filter(|s| !s.is_empty()) {
            return first.to_string();
        }
    }
    if let Some(real_ip) = headers.get("x-real-ip").and_then(|v| v.to_str().ok()) {
        let trimmed = real_ip.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    "anonymous".to_string()
}

async fn write_audit_log_tx(
    tx: &mut Transaction<'_, Postgres>,
    auth: &AuthContext,
    action: &str,
    entity_type: &str,
    entity_id: &str,
    before_json: Option<serde_json::Value>,
    after_json: Option<serde_json::Value>,
) -> ServerResult<()> {
    let origin = auth.device_id.as_deref().unwrap_or("cloud");
    sqlx::query(
        "INSERT INTO audit_logs (
            id, mill_id, user_id, username, action, entity_type, entity_id,
            before_json, after_json, origin_device_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(Uuid::now_v7())
    .bind(auth.mill_id)
    .bind(auth.user_id)
    .bind(&auth.username)
    .bind(action)
    .bind(entity_type)
    .bind(entity_id)
    .bind(before_json)
    .bind(after_json)
    .bind(origin)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn insert_stock_movement_tx(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    warehouse_id: Option<Uuid>,
    warehouse_name: &str,
    product_id: Option<Uuid>,
    product_name: &str,
    product_category: &str,
    movement_type: &str,
    quantity_kg: f64,
    reference_no: &str,
    note: &str,
    created_by: &str,
    origin: &str,
) -> ServerResult<i64> {
    let id = Uuid::now_v7();
    let row = sqlx::query(
        "INSERT INTO stock_movements (
            id, mill_id, warehouse_id, warehouse_name_snapshot,
            product_id, product_name_snapshot, product_category_snapshot,
            movement_type, quantity_kg, reference_no, note, created_by,
            origin_device_id, synced_at
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::FLOAT8::NUMERIC, $10, $11, $12, $13, now())
        RETURNING row_to_json(stock_movements.*) AS snap",
    )
    .bind(id)
    .bind(mill_id)
    .bind(warehouse_id)
    .bind(warehouse_name)
    .bind(product_id)
    .bind(product_name)
    .bind(product_category)
    .bind(movement_type)
    .bind(quantity_kg)
    .bind(reference_no)
    .bind(note)
    .bind(created_by)
    .bind(origin)
    .fetch_one(&mut **tx)
    .await?;

    let snap: serde_json::Value = row.get("snap");
    append_sync_event(
        tx,
        Uuid::now_v7(),
        mill_id,
        "stock_movements",
        id,
        "insert",
        &snap,
        origin,
    )
    .await
}

async fn resolve_custody_warehouse_tx(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    requested_id: Option<Uuid>,
    origin: &str,
) -> ServerResult<(Uuid, String)> {
    if let Some(wh_id) = requested_id {
        let row = sqlx::query(
            "SELECT id, name, warehouse_kind FROM warehouses
             WHERE id = $1 AND mill_id = $2 AND deleted_at IS NULL",
        )
        .bind(wh_id)
        .bind(mill_id)
        .fetch_optional(&mut **tx)
        .await?;

        if let Some(r) = row {
            let kind: String = r.get("warehouse_kind");
            if kind != "custody" {
                return Err(ServerError::BadRequest(
                    "โกดังที่เลือกต้องเป็นคลังรับฝากสีข้าว (warehouse_kind = custody)".into(),
                ));
            }
            return Ok((r.get("id"), r.get("name")));
        }
        return Err(ServerError::NotFound("ไม่พบคลังรับฝากสีข้าวที่เลือก".into()));
    }

    if let Some(r) = sqlx::query(
        "SELECT id, name FROM warehouses
         WHERE mill_id = $1 AND warehouse_kind = 'custody' AND is_active = TRUE AND deleted_at IS NULL
         ORDER BY created_at ASC LIMIT 1",
    )
    .bind(mill_id)
    .fetch_optional(&mut **tx)
    .await?
    {
        return Ok((r.get("id"), r.get("name")));
    }

    // Auto-create default Custody Warehouse for this mill if missing
    let new_id = Uuid::now_v7();
    let row = sqlx::query(
        "INSERT INTO warehouses (
            id, mill_id, code, name, location, capacity_tons, warehouse_kind,
            is_active, origin_device_id, synced_at
         ) VALUES ($1, $2, 'CUSTODY', 'คลังรับฝากสีข้าว', 'จุดรับฝากสีข้าว', 0, 'custody', TRUE, $3, now())
         ON CONFLICT (mill_id, code) DO UPDATE SET
            warehouse_kind = 'custody',
            is_active = TRUE,
            updated_at = now()
         RETURNING id, name, row_to_json(warehouses.*) AS snap",
    )
    .bind(new_id)
    .bind(mill_id)
    .bind(origin)
    .fetch_one(&mut **tx)
    .await?;

    let wh_id: Uuid = row.get("id");
    let wh_name: String = row.get("name");
    let snap: serde_json::Value = row.get("snap");
    append_sync_event(
        tx,
        Uuid::now_v7(),
        mill_id,
        "warehouses",
        wh_id,
        "insert",
        &snap,
        origin,
    )
    .await?;

    Ok((wh_id, wh_name))
}

async fn resolve_default_mill_warehouse_tx(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    requested_id: Option<Uuid>,
) -> ServerResult<(Option<Uuid>, String)> {
    if let Some(wh_id) = requested_id {
        let r = sqlx::query(
            "SELECT id, name, warehouse_kind FROM warehouses
             WHERE id = $1 AND mill_id = $2 AND deleted_at IS NULL",
        )
        .bind(wh_id)
        .bind(mill_id)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| ServerError::NotFound("ไม่พบโกดังโรงสีที่เลือก".into()))?;
        let kind: String = r.get("warehouse_kind");
        if kind != "mill" {
            return Err(ServerError::BadRequest(
                "ผลพลอยได้ของโรงสีต้องนำเข้าคลังโรงสี (warehouse_kind = mill)".into(),
            ));
        }
        return Ok((Some(r.get("id")), r.get("name")));
    }

    if let Some(r) = sqlx::query(
        "SELECT id, name FROM warehouses
         WHERE mill_id = $1 AND warehouse_kind = 'mill' AND is_active = TRUE AND deleted_at IS NULL
         ORDER BY created_at ASC LIMIT 1",
    )
    .bind(mill_id)
    .fetch_optional(&mut **tx)
    .await?
    {
        return Ok((Some(r.get("id")), r.get("name")));
    }

    Ok((None, "คลังโรงสี".to_string()))
}

async fn get_mill_rounding_mode_tx(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
) -> ServerResult<RoundingMode> {
    let raw: Option<String> = sqlx::query_scalar(
        "SELECT rounding_mode FROM app_settings WHERE mill_id = $1 LIMIT 1",
    )
    .bind(mill_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(RoundingMode::from_str(raw.as_deref().unwrap_or("two_decimals")))
}

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct CustomerSearchQuery {
    pub q: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudCmCustomer {
    pub id: Uuid,
    pub full_name: String,
    pub phone: String,
    pub address: String,
    pub note: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateCmOrderRequest {
    pub customer_id: Option<Uuid>,
    pub customer_name: String,
    #[serde(default)]
    pub customer_phone: String,
    #[serde(default)]
    pub customer_address: String,
    pub product_id: Option<Uuid>,
    pub rice_variety: String,
    pub custody_warehouse_id: Option<Uuid>,
    pub paddy_bags: u32,
    pub paddy_weight_kg: Option<f64>,
    #[serde(default = "default_fee_mode")]
    pub fee_mode: String,
    #[serde(default = "default_fee_unit")]
    pub fee_unit: String,
    #[serde(default)]
    pub fee_rate: f64,
    #[serde(default)]
    pub remarks: String,
    pub station_code: Option<String>,
}

fn default_fee_mode() -> String {
    "byproduct_exchange".into()
}
fn default_fee_unit() -> String {
    "per_bag".into()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudCmBag {
    pub id: Uuid,
    pub order_id: Uuid,
    pub bag_index: i32,
    pub bag_total: i32,
    pub bag_tag_code: String,
    pub status: String,
    pub run_id: Option<Uuid>,
    pub scanned_at: Option<DateTime<Utc>>,
    pub scanned_by: Option<String>,
    pub milled_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudCmPickup {
    pub id: Uuid,
    pub order_id: Uuid,
    pub pickup_kg: f64,
    pub pickup_bags: i32,
    pub receiver_name: String,
    pub fee_paid: f64,
    pub payment_method: String,
    pub payment_reference: String,
    pub note: String,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudCmOrder {
    pub id: Uuid,
    pub order_no: String,
    pub queue_code: String,
    pub public_token: String,
    pub customer_id: Option<Uuid>,
    pub customer_name: String,
    pub customer_phone: String,
    pub product_id: Option<Uuid>,
    pub rice_variety: String,
    pub custody_warehouse_id: Option<Uuid>,
    pub custody_warehouse_name: String,
    pub paddy_bags: i32,
    pub paddy_weight_kg: Option<f64>,
    pub milled_rice_kg: f64,
    pub milled_rice_bags: Option<i32>,
    pub yield_percent: Option<f64>,
    pub picked_up_kg: f64,
    pub picked_up_bags: i32,
    pub remaining_pickup_kg: f64,
    pub fee_mode: String,
    pub fee_unit: String,
    pub fee_rate: f64,
    pub service_fee: f64,
    pub payment_status: String,
    pub payment_method: String,
    pub payment_reference: String,
    pub paid_at: Option<DateTime<Utc>>,
    pub paid_by: Option<String>,
    pub status: String,
    pub remarks: String,
    pub void_reason: Option<String>,
    pub voided_by: Option<String>,
    pub voided_at: Option<DateTime<Utc>>,
    pub created_by: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub bags: Vec<CloudCmBag>,
    #[serde(default)]
    pub pickups: Vec<CloudCmPickup>,
}

#[derive(Debug, Deserialize)]
pub struct ListCmOrdersQuery {
    pub status: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub q: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ListCmRunsQuery {
    pub status: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateCmRunRequest {
    #[serde(default)]
    pub remarks: String,
    pub station_code: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ScanBagRequest {
    pub code: String,
}

#[derive(Debug, Serialize)]
pub struct ScanBagResponse {
    pub bag: CloudCmBag,
    pub order_id: Uuid,
    pub order_no: String,
    pub order_status: String,
    pub scanned_bags: i32,
    pub total_bags: i32,
}

#[derive(Debug, Deserialize)]
pub struct CompleteRunOrderRequest {
    pub milled_rice_kg: f64,
    pub milled_rice_bags: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct CloseRunByproductItem {
    pub kind: String,
    pub product_id: Option<Uuid>,
    pub product_name: String,
    pub warehouse_id: Option<Uuid>,
    pub quantity_kg: f64,
    #[serde(default = "default_true")]
    pub belongs_to_mill: bool,
    #[serde(default)]
    pub note: String,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct CloseCmRunRequest {
    #[serde(default)]
    pub byproducts: Vec<CloseRunByproductItem>,
    pub remarks: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudCmRunOrder {
    pub id: Uuid,
    pub run_id: Uuid,
    pub order_id: Uuid,
    pub order_no: String,
    pub customer_name: String,
    pub rice_variety: String,
    pub paddy_bags: i32,
    pub paddy_weight_kg: Option<f64>,
    pub scanned_bags: i32,
    pub milled_rice_kg: f64,
    pub milled_rice_bags: Option<i32>,
    pub order_status: String,
    pub completed_at: Option<DateTime<Utc>>,
    pub completed_by: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudCmByproduct {
    pub id: Uuid,
    pub run_id: Uuid,
    pub kind: String,
    pub product_id: Option<Uuid>,
    pub product_name: String,
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name: String,
    pub quantity_kg: f64,
    pub belongs_to_mill: bool,
    pub note: String,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudCmRun {
    pub id: Uuid,
    pub run_no: String,
    pub status: String,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub total_orders: i32,
    pub total_paddy_bags: i32,
    pub weighed_paddy_kg: f64,
    pub total_milled_rice_kg: f64,
    pub total_milled_rice_bags: i32,
    pub total_byproducts_kg: f64,
    pub milled_rice_yield_percent: Option<f64>,
    pub remarks: String,
    pub void_reason: Option<String>,
    pub voided_by: Option<String>,
    pub voided_at: Option<DateTime<Utc>>,
    pub created_by: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub orders: Vec<CloudCmRunOrder>,
    #[serde(default)]
    pub byproducts: Vec<CloudCmByproduct>,
}

#[derive(Debug, Deserialize)]
pub struct RecordPickupRequest {
    pub pickup_kg: f64,
    #[serde(default)]
    pub pickup_bags: u32,
    #[serde(default)]
    pub receiver_name: String,
    #[serde(default)]
    pub pay_fee: bool,
    #[serde(default)]
    pub payment_method: String,
    #[serde(default)]
    pub payment_reference: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Deserialize)]
pub struct VoidRequest {
    pub reason: String,
}

/// Strict PDPA-safe public response — NEVER exposes raw phone, internal UUIDs, or cost data.
#[derive(Debug, Serialize, Deserialize)]
pub struct PublicCustomMillingStatusResponse {
    pub mill_name: String,
    pub order_no: String,
    pub queue_code: String,
    pub customer_name: String,
    pub customer_phone_masked: String,
    pub rice_variety: String,
    pub paddy_bags: i32,
    pub paddy_weight_kg: Option<f64>,
    pub status: String,
    pub milled_rice_kg: f64,
    pub milled_rice_bags: Option<i32>,
    pub picked_up_kg: f64,
    pub remaining_pickup_kg: f64,
    pub fee_mode: String,
    pub service_fee: f64,
    pub payment_status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CmReportQuery {
    pub date_from: Option<String>,
    pub date_to: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CmReportDailyRow {
    pub date: String,
    pub order_count: i64,
    pub total_paddy_bags: i64,
    pub total_milled_rice_kg: f64,
    pub total_service_fee: f64,
}

#[derive(Debug, Serialize)]
pub struct CmReportByproductRow {
    pub kind: String,
    pub total_kg: f64,
    pub mill_kg: f64,
}

#[derive(Debug, Serialize)]
pub struct CmReportResponse {
    pub total_orders: i64,
    pub completed_orders: i64,
    pub voided_orders: i64,
    pub total_paddy_bags: i64,
    pub weighed_paddy_kg: f64,
    pub total_milled_rice_kg: f64,
    pub avg_yield_percent: Option<f64>,
    pub total_byproducts_kg: f64,
    pub mill_byproducts_kg: f64,
    pub total_service_fee: f64,
    pub paid_service_fee: f64,
    pub unpaid_service_fee: f64,
    pub queued_count: i64,
    pub milling_count: i64,
    pub ready_for_pickup_count: i64,
    pub partial_pickup_count: i64,
    pub pending_pickup_rice_kg: f64,
    pub by_day: Vec<CmReportDailyRow>,
    pub by_byproduct_kind: Vec<CmReportByproductRow>,
}

// ---------------------------------------------------------------------------
// Row mapping helpers
// ---------------------------------------------------------------------------

fn map_bag_row(r: &sqlx::postgres::PgRow) -> CloudCmBag {
    CloudCmBag {
        id: r.get("id"),
        order_id: r.get("order_id"),
        bag_index: r.get("bag_index"),
        bag_total: r.get("bag_total"),
        bag_tag_code: r.get("bag_tag_code"),
        status: r.get("status"),
        run_id: r.get("run_id"),
        scanned_at: r.get("scanned_at"),
        scanned_by: r.get("scanned_by"),
        milled_at: r.get("milled_at"),
    }
}

fn map_pickup_row(r: &sqlx::postgres::PgRow) -> CloudCmPickup {
    CloudCmPickup {
        id: r.get("id"),
        order_id: r.get("order_id"),
        pickup_kg: r.get("pickup_kg"),
        pickup_bags: r.get("pickup_bags"),
        receiver_name: r.get("receiver_name"),
        fee_paid: r.get("fee_paid"),
        payment_method: r.get("payment_method"),
        payment_reference: r.get("payment_reference"),
        note: r.get("note"),
        created_by: r.get("created_by"),
        created_at: r.get("created_at"),
    }
}

fn map_order_row(
    r: &sqlx::postgres::PgRow,
    bags: Vec<CloudCmBag>,
    pickups: Vec<CloudCmPickup>,
) -> CloudCmOrder {
    let milled_rice_kg: f64 = r.get("milled_rice_kg");
    let picked_up_kg: f64 = r.get("picked_up_kg");
    let remaining_pickup_kg = round2((milled_rice_kg - picked_up_kg).max(0.0));
    CloudCmOrder {
        id: r.get("id"),
        order_no: r.get("order_no"),
        queue_code: r.get("queue_code"),
        public_token: r.get("public_token"),
        customer_id: r.get("customer_id"),
        customer_name: r.get("customer_name_snapshot"),
        customer_phone: r.get("customer_phone_snapshot"),
        product_id: r.get("product_id"),
        rice_variety: r.get("rice_variety_snapshot"),
        custody_warehouse_id: r.get("custody_warehouse_id"),
        custody_warehouse_name: r.get("custody_warehouse_name_snapshot"),
        paddy_bags: r.get("paddy_bags"),
        paddy_weight_kg: r.get("paddy_weight_kg"),
        milled_rice_kg,
        milled_rice_bags: r.get("milled_rice_bags"),
        yield_percent: r.get("yield_percent"),
        picked_up_kg,
        picked_up_bags: r.get("picked_up_bags"),
        remaining_pickup_kg,
        fee_mode: r.get("fee_mode"),
        fee_unit: r.get("fee_unit"),
        fee_rate: r.get("fee_rate"),
        service_fee: r.get("service_fee"),
        payment_status: r.get("payment_status"),
        payment_method: r.get("payment_method"),
        payment_reference: r.get("payment_reference"),
        paid_at: r.get("paid_at"),
        paid_by: r.get("paid_by"),
        status: r.get("status"),
        remarks: r.get("remarks"),
        void_reason: r.get("void_reason"),
        voided_by: r.get("voided_by"),
        voided_at: r.get("voided_at"),
        created_by: r.get("created_by"),
        version: r.get("version"),
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
        bags,
        pickups,
    }
}

const ORDER_SELECT_COLS: &str = "
    id, order_no, queue_code, public_token, customer_id,
    customer_name_snapshot, customer_phone_snapshot, product_id, rice_variety_snapshot,
    custody_warehouse_id, custody_warehouse_name_snapshot,
    paddy_bags, paddy_weight_kg::FLOAT8 AS paddy_weight_kg,
    milled_rice_kg::FLOAT8 AS milled_rice_kg, milled_rice_bags,
    yield_percent::FLOAT8 AS yield_percent,
    picked_up_kg::FLOAT8 AS picked_up_kg, picked_up_bags,
    fee_mode, fee_unit, fee_rate::FLOAT8 AS fee_rate, service_fee::FLOAT8 AS service_fee,
    payment_status, payment_method, payment_reference, paid_at, paid_by,
    status, remarks, void_reason, voided_by, voided_at,
    created_by, version, created_at, updated_at
";

async fn fetch_order_detail(
    pool: &sqlx::PgPool,
    mill_id: Uuid,
    order_id: Uuid,
) -> ServerResult<CloudCmOrder> {
    let sql = format!(
        "SELECT {ORDER_SELECT_COLS} FROM custom_milling_orders
         WHERE id = $1 AND mill_id = $2 AND deleted_at IS NULL"
    );
    let row = sqlx::query(&sql)
        .bind(order_id)
        .bind(mill_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| ServerError::NotFound("ไม่พบใบฝากสีข้าวที่ต้องการ".into()))?;

    let bag_rows = sqlx::query(
        "SELECT id, order_id, bag_index, bag_total, bag_tag_code, status,
                run_id, scanned_at, scanned_by, milled_at
         FROM custom_milling_bags
         WHERE order_id = $1 AND mill_id = $2 AND deleted_at IS NULL
         ORDER BY bag_index ASC",
    )
    .bind(order_id)
    .bind(mill_id)
    .fetch_all(pool)
    .await?;

    let pickup_rows = sqlx::query(
        "SELECT id, order_id, pickup_kg::FLOAT8 AS pickup_kg, pickup_bags,
                receiver_name, fee_paid::FLOAT8 AS fee_paid,
                payment_method, payment_reference, note, created_by, created_at
         FROM custom_milling_pickups
         WHERE order_id = $1 AND mill_id = $2
         ORDER BY created_at ASC",
    )
    .bind(order_id)
    .bind(mill_id)
    .fetch_all(pool)
    .await?;

    Ok(map_order_row(
        &row,
        bag_rows.iter().map(map_bag_row).collect(),
        pickup_rows.iter().map(map_pickup_row).collect(),
    ))
}

async fn fetch_run_detail(
    pool: &sqlx::PgPool,
    mill_id: Uuid,
    run_id: Uuid,
) -> ServerResult<CloudCmRun> {
    let r = sqlx::query(
        "SELECT id, run_no, status, started_at, completed_at,
                total_orders, total_paddy_bags,
                weighed_paddy_kg::FLOAT8 AS weighed_paddy_kg,
                total_milled_rice_kg::FLOAT8 AS total_milled_rice_kg,
                total_milled_rice_bags,
                total_byproducts_kg::FLOAT8 AS total_byproducts_kg,
                milled_rice_yield_percent::FLOAT8 AS milled_rice_yield_percent,
                remarks, void_reason, voided_by, voided_at,
                created_by, version, created_at, updated_at
         FROM custom_milling_runs
         WHERE id = $1 AND mill_id = $2 AND deleted_at IS NULL",
    )
    .bind(run_id)
    .bind(mill_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| ServerError::NotFound("ไม่พบรอบสีข้าวที่ต้องการ".into()))?;

    let order_rows = sqlx::query(
        "SELECT ro.id, ro.run_id, ro.order_id, o.order_no,
                o.customer_name_snapshot, o.rice_variety_snapshot,
                o.paddy_bags, o.paddy_weight_kg::FLOAT8 AS paddy_weight_kg,
                ro.scanned_bags, ro.milled_rice_kg::FLOAT8 AS milled_rice_kg,
                ro.milled_rice_bags, o.status AS order_status,
                ro.completed_at, ro.completed_by
         FROM custom_milling_run_orders ro
         JOIN custom_milling_orders o ON o.id = ro.order_id
         WHERE ro.run_id = $1 AND ro.mill_id = $2
         ORDER BY ro.created_at ASC",
    )
    .bind(run_id)
    .bind(mill_id)
    .fetch_all(pool)
    .await?;

    let bp_rows = sqlx::query(
        "SELECT id, run_id, kind, product_id, product_name_snapshot,
                warehouse_id, warehouse_name_snapshot,
                quantity_kg::FLOAT8 AS quantity_kg, belongs_to_mill,
                note, created_by, created_at
         FROM custom_milling_byproducts
         WHERE run_id = $1 AND mill_id = $2
         ORDER BY created_at ASC",
    )
    .bind(run_id)
    .bind(mill_id)
    .fetch_all(pool)
    .await?;

    Ok(CloudCmRun {
        id: r.get("id"),
        run_no: r.get("run_no"),
        status: r.get("status"),
        started_at: r.get("started_at"),
        completed_at: r.get("completed_at"),
        total_orders: r.get("total_orders"),
        total_paddy_bags: r.get("total_paddy_bags"),
        weighed_paddy_kg: r.get("weighed_paddy_kg"),
        total_milled_rice_kg: r.get("total_milled_rice_kg"),
        total_milled_rice_bags: r.get("total_milled_rice_bags"),
        total_byproducts_kg: r.get("total_byproducts_kg"),
        milled_rice_yield_percent: r.get("milled_rice_yield_percent"),
        remarks: r.get("remarks"),
        void_reason: r.get("void_reason"),
        voided_by: r.get("voided_by"),
        voided_at: r.get("voided_at"),
        created_by: r.get("created_by"),
        version: r.get("version"),
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
        orders: order_rows
            .into_iter()
            .map(|row| CloudCmRunOrder {
                id: row.get("id"),
                run_id: row.get("run_id"),
                order_id: row.get("order_id"),
                order_no: row.get("order_no"),
                customer_name: row.get("customer_name_snapshot"),
                rice_variety: row.get("rice_variety_snapshot"),
                paddy_bags: row.get("paddy_bags"),
                paddy_weight_kg: row.get("paddy_weight_kg"),
                scanned_bags: row.get("scanned_bags"),
                milled_rice_kg: row.get("milled_rice_kg"),
                milled_rice_bags: row.get("milled_rice_bags"),
                order_status: row.get("order_status"),
                completed_at: row.get("completed_at"),
                completed_by: row.get("completed_by"),
            })
            .collect(),
        byproducts: bp_rows
            .into_iter()
            .map(|row| CloudCmByproduct {
                id: row.get("id"),
                run_id: row.get("run_id"),
                kind: row.get("kind"),
                product_id: row.get("product_id"),
                product_name: row.get("product_name_snapshot"),
                warehouse_id: row.get("warehouse_id"),
                warehouse_name: row.get("warehouse_name_snapshot"),
                quantity_kg: row.get("quantity_kg"),
                belongs_to_mill: row.get("belongs_to_mill"),
                note: row.get("note"),
                created_by: row.get("created_by"),
                created_at: row.get("created_at"),
            })
            .collect(),
    })
}

// ---------------------------------------------------------------------------
// Task 2.1: Customers & Intake Orders
// ---------------------------------------------------------------------------

pub async fn search_customers(
    State(state): State<AppState>,
    auth: AuthContext,
    Query(q): Query<CustomerSearchQuery>,
) -> ServerResult<Json<Vec<CloudCmCustomer>>> {
    auth.require_any_permission(&["custom_milling.view", "custom_milling.intake"])?;
    let limit = q.limit.unwrap_or(20).clamp(1, 100);
    let raw_q = q.q.unwrap_or_default().trim().to_string();
    let phone_q = normalize_phone(&raw_q);
    let name_pattern = format!("%{raw_q}%");
    let phone_pattern = format!("%{phone_q}%");

    let rows = sqlx::query(
        "SELECT id, full_name, phone, address, note, is_active, created_at, updated_at
         FROM custom_milling_customers
         WHERE mill_id = $1 AND deleted_at IS NULL AND is_active = TRUE
           AND ($2 = '' OR full_name ILIKE $3 OR ($4 <> '' AND phone_normalized LIKE $5))
         ORDER BY updated_at DESC, full_name ASC
         LIMIT $6",
    )
    .bind(auth.mill_id)
    .bind(&raw_q)
    .bind(&name_pattern)
    .bind(&phone_q)
    .bind(&phone_pattern)
    .bind(limit)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| CloudCmCustomer {
                id: r.get("id"),
                full_name: r.get("full_name"),
                phone: r.get("phone"),
                address: r.get("address"),
                note: r.get("note"),
                is_active: r.get("is_active"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            })
            .collect(),
    ))
}

pub async fn create_order(
    State(state): State<AppState>,
    auth: AuthContext,
    Json(req): Json<CreateCmOrderRequest>,
) -> ServerResult<(StatusCode, Json<CloudCmOrder>)> {
    auth.require_permission("custom_milling.intake")?;
    auth.ensure_web_write_allowed(state.config.web_write_enabled)?;

    let customer_name = req.customer_name.trim().to_string();
    let customer_phone = req.customer_phone.trim().to_string();
    let rice_variety = req.rice_variety.trim().to_string();
    if customer_name.is_empty() {
        return Err(ServerError::BadRequest("กรุณากรอกชื่อลูกค้า".into()));
    }
    if rice_variety.is_empty() {
        return Err(ServerError::BadRequest("กรุณาระบุพันธุ์ข้าว".into()));
    }
    if req.paddy_bags == 0 {
        return Err(ServerError::BadRequest(
            "จำนวนถุงข้าวเปลือกต้องมากกว่า 0 ถุง".into(),
        ));
    }
    if let Some(w) = req.paddy_weight_kg {
        if !w.is_finite() || w < 0.0 {
            return Err(ServerError::BadRequest(
                "น้ำหนักข้าวเปลือกต้องเป็นตัวเลขที่ไม่ติดลบ".into(),
            ));
        }
    }

    let fee_mode = FeeMode::from_str(&req.fee_mode)?;
    let fee_unit = FeeUnit::from_str(&req.fee_unit)?;
    let origin = auth.device_id.as_deref().unwrap_or("cloud");

    let mut tx = state.pool.begin().await?;
    let rounding_mode = get_mill_rounding_mode_tx(&mut tx, auth.mill_id).await?;
    let fee_out = calculate_custom_milling_fee(&CustomMillingFeeInput {
        fee_mode,
        fee_unit,
        fee_rate: req.fee_rate,
        basis_weight_kg: req.paddy_weight_kg.unwrap_or(0.0),
        bag_count: req.paddy_bags,
        rounding_mode,
    })?;

    // Resolve or create customer
    let phone_norm = normalize_phone(&customer_phone);
    let customer_id = if let Some(cid) = req.customer_id {
        let exists: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM custom_milling_customers
             WHERE id = $1 AND mill_id = $2 AND deleted_at IS NULL",
        )
        .bind(cid)
        .bind(auth.mill_id)
        .fetch_optional(&mut *tx)
        .await?;
        exists.ok_or_else(|| ServerError::NotFound("ไม่พบข้อมูลลูกค้าที่เลือก".into()))?
    } else {
        let existing: Option<Uuid> = if !phone_norm.is_empty() {
            sqlx::query_scalar(
                "SELECT id FROM custom_milling_customers
                 WHERE mill_id = $1 AND phone_normalized = $2 AND deleted_at IS NULL
                 ORDER BY updated_at DESC LIMIT 1",
            )
            .bind(auth.mill_id)
            .bind(&phone_norm)
            .fetch_optional(&mut *tx)
            .await?
        } else {
            None
        };

        if let Some(cid) = existing {
            cid
        } else {
            let cid = Uuid::now_v7();
            let row = sqlx::query(
                "INSERT INTO custom_milling_customers (
                    id, mill_id, full_name, phone, phone_normalized, address,
                    origin_device_id, synced_at
                 ) VALUES ($1, $2, $3, $4, $5, $6, $7, now())
                 RETURNING row_to_json(custom_milling_customers.*) AS snap",
            )
            .bind(cid)
            .bind(auth.mill_id)
            .bind(&customer_name)
            .bind(&customer_phone)
            .bind(&phone_norm)
            .bind(req.customer_address.trim())
            .bind(origin)
            .fetch_one(&mut *tx)
            .await?;

            let snap: serde_json::Value = row.get("snap");
            append_sync_event(
                &mut tx,
                Uuid::now_v7(),
                auth.mill_id,
                "custom_milling_customers",
                cid,
                "insert",
                &snap,
                origin,
            )
            .await?;
            cid
        }
    };

    let (custody_wh_id, custody_wh_name) =
        resolve_custody_warehouse_tx(&mut tx, auth.mill_id, req.custody_warehouse_id, origin)
            .await?;

    // Compute Buddhist YYYYMM & daily queue code in Asia/Bangkok
    let bkk = bangkok_now();
    let buddhist_ym = format!("{:04}{:02}", bkk.year() + 543, bkk.month());
    let today_str = bkk.format("%Y-%m-%d").to_string();

    let order_prefix = match req
        .station_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(st) => format!("CM-{}-{buddhist_ym}-%", st.to_uppercase()),
        None => format!("CM-{buddhist_ym}-%"),
    };
    let existing_month_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM custom_milling_orders
         WHERE mill_id = $1 AND order_no LIKE $2",
    )
    .bind(auth.mill_id)
    .bind(&order_prefix)
    .fetch_one(&mut *tx)
    .await?;
    let order_seq = (existing_month_count as u32) + 1;
    let order_no = format_custom_milling_order_no(
        "CM",
        req.station_code.as_deref(),
        &buddhist_ym,
        order_seq,
    )?;

    let today_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM custom_milling_orders
         WHERE mill_id = $1
           AND (created_at AT TIME ZONE 'Asia/Bangkok')::date = $2::date",
    )
    .bind(auth.mill_id)
    .bind(&today_str)
    .fetch_one(&mut *tx)
    .await?;
    let queue_code = format!("Q{:03}", today_count + 1);

    let public_token = generate_public_token();
    let payment_status = if fee_mode == FeeMode::ByproductExchange {
        "waived"
    } else {
        "unpaid"
    };

    let order_id = Uuid::now_v7();
    let normalized_paddy = req.paddy_weight_kg.filter(|w| *w > 0.0).map(round2);

    let order_row = sqlx::query(
        "INSERT INTO custom_milling_orders (
            id, mill_id, order_no, queue_code, public_token,
            customer_id, customer_name_snapshot, customer_phone_snapshot,
            product_id, rice_variety_snapshot,
            custody_warehouse_id, custody_warehouse_name_snapshot,
            paddy_bags, paddy_weight_kg,
            fee_mode, fee_unit, fee_rate, service_fee, payment_status,
            status, remarks, created_by, origin_device_id, synced_at
         ) VALUES (
            $1, $2, $3, $4, $5,
            $6, $7, $8,
            $9, $10,
            $11, $12,
            $13, $14::FLOAT8::NUMERIC,
            $15, $16, $17::FLOAT8::NUMERIC, $18::FLOAT8::NUMERIC, $19,
            'queued', $20, $21, $22, now()
         )
         RETURNING row_to_json(custom_milling_orders.*) AS snap",
    )
    .bind(order_id)
    .bind(auth.mill_id)
    .bind(&order_no)
    .bind(&queue_code)
    .bind(&public_token)
    .bind(customer_id)
    .bind(&customer_name)
    .bind(&customer_phone)
    .bind(req.product_id)
    .bind(&rice_variety)
    .bind(custody_wh_id)
    .bind(&custody_wh_name)
    .bind(req.paddy_bags as i32)
    .bind(normalized_paddy)
    .bind(fee_mode.as_str())
    .bind(fee_unit.as_str())
    .bind(req.fee_rate)
    .bind(fee_out.service_fee)
    .bind(payment_status)
    .bind(req.remarks.trim())
    .bind(&auth.username)
    .bind(origin)
    .fetch_one(&mut *tx)
    .await?;

    let order_snap: serde_json::Value = order_row.get("snap");
    let mut last_seq = append_sync_event(
        &mut tx,
        Uuid::now_v7(),
        auth.mill_id,
        "custom_milling_orders",
        order_id,
        "insert",
        &order_snap,
        origin,
    )
    .await?;

    // Create N per-bag tags (01/N..N/N)
    for idx in 1..=req.paddy_bags {
        let bag_id = Uuid::now_v7();
        let tag_code = format_bag_tag_code(&order_no, idx, req.paddy_bags)?;
        let bag_row = sqlx::query(
            "INSERT INTO custom_milling_bags (
                id, mill_id, order_id, bag_index, bag_total, bag_tag_code,
                status, origin_device_id, synced_at
             ) VALUES ($1, $2, $3, $4, $5, $6, 'waiting', $7, now())
             RETURNING row_to_json(custom_milling_bags.*) AS snap",
        )
        .bind(bag_id)
        .bind(auth.mill_id)
        .bind(order_id)
        .bind(idx as i32)
        .bind(req.paddy_bags as i32)
        .bind(&tag_code)
        .bind(origin)
        .fetch_one(&mut *tx)
        .await?;

        let bag_snap: serde_json::Value = bag_row.get("snap");
        last_seq = append_sync_event(
            &mut tx,
            Uuid::now_v7(),
            auth.mill_id,
            "custom_milling_bags",
            bag_id,
            "insert",
            &bag_snap,
            origin,
        )
        .await?;
    }

    // Custody stock IN for paddy when weighed
    if let Some(paddy_kg) = normalized_paddy {
        last_seq = insert_stock_movement_tx(
            &mut tx,
            auth.mill_id,
            Some(custody_wh_id),
            &custody_wh_name,
            req.product_id,
            &rice_variety,
            "paddy",
            "in",
            paddy_kg,
            &order_no,
            "รับฝากสีข้าว (ข้าวเปลือกฝากสี)",
            &auth.username,
            origin,
        )
        .await?;
    }

    write_audit_log_tx(
        &mut tx,
        &auth,
        "CREATE_CM_ORDER",
        "custom_milling_order",
        &order_id.to_string(),
        None,
        Some(serde_json::json!({
            "order_no": order_no,
            "queue_code": queue_code,
            "paddy_bags": req.paddy_bags,
            "paddy_weight_kg": normalized_paddy,
            "service_fee": fee_out.service_fee,
        })),
    )
    .await?;

    tx.commit().await?;
    state.broadcaster.notify(auth.mill_id, last_seq, origin);

    let detail = fetch_order_detail(&state.pool, auth.mill_id, order_id).await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

pub async fn list_orders(
    State(state): State<AppState>,
    auth: AuthContext,
    Query(q): Query<ListCmOrdersQuery>,
) -> ServerResult<Json<Vec<CloudCmOrder>>> {
    auth.require_permission("custom_milling.view")?;
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    let offset = q.offset.unwrap_or(0).max(0);

    let date_from = q
        .date_from
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(parse_date_lower_bound)
        .transpose()?;
    let date_to_excl = q
        .date_to
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(parse_date_exclusive_upper_bound)
        .transpose()?;
    let status_filter = q
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(CustomMillingOrderStatus::from_str)
        .transpose()?
        .map(|s| s.as_str().to_string());

    let raw_search = q.q.unwrap_or_default().trim().to_string();
    let search_pattern = format!("%{raw_search}%");

    let sql = format!(
        "SELECT {ORDER_SELECT_COLS} FROM custom_milling_orders
         WHERE mill_id = $1 AND deleted_at IS NULL
           AND ($2::TEXT IS NULL OR status = $2)
           AND ($3::TEXT IS NULL OR (created_at AT TIME ZONE 'Asia/Bangkok')::date >= $3::date)
           AND ($4::TEXT IS NULL OR (created_at AT TIME ZONE 'Asia/Bangkok')::date < $4::date)
           AND ($5 = '' OR order_no ILIKE $6 OR queue_code ILIKE $6
                OR customer_name_snapshot ILIKE $6 OR customer_phone_snapshot ILIKE $6)
         ORDER BY created_at DESC
         LIMIT $7 OFFSET $8"
    );

    let rows = sqlx::query(&sql)
        .bind(auth.mill_id)
        .bind(status_filter)
        .bind(date_from)
        .bind(date_to_excl)
        .bind(&raw_search)
        .bind(&search_pattern)
        .bind(limit)
        .bind(offset)
        .fetch_all(&state.pool)
        .await?;

    Ok(Json(
        rows.iter()
            .map(|r| map_order_row(r, vec![], vec![]))
            .collect(),
    ))
}

pub async fn get_order(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(id): Path<Uuid>,
) -> ServerResult<Json<CloudCmOrder>> {
    auth.require_permission("custom_milling.view")?;
    let detail = fetch_order_detail(&state.pool, auth.mill_id, id).await?;
    Ok(Json(detail))
}

// ---------------------------------------------------------------------------
// Task 2.2: Milling Runs, Bag Scan, Complete Order & Close Run
// ---------------------------------------------------------------------------

pub async fn list_runs(
    State(state): State<AppState>,
    auth: AuthContext,
    Query(q): Query<ListCmRunsQuery>,
) -> ServerResult<Json<Vec<CloudCmRun>>> {
    auth.require_any_permission(&["custom_milling.view", "custom_milling.mill"])?;
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let offset = q.offset.unwrap_or(0).max(0);
    let status_filter = q
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(CustomMillingRunStatus::from_str)
        .transpose()?
        .map(|s| s.as_str().to_string());

    let rows = sqlx::query(
        "SELECT id, run_no, status, started_at, completed_at,
                total_orders, total_paddy_bags,
                weighed_paddy_kg::FLOAT8 AS weighed_paddy_kg,
                total_milled_rice_kg::FLOAT8 AS total_milled_rice_kg,
                total_milled_rice_bags,
                total_byproducts_kg::FLOAT8 AS total_byproducts_kg,
                milled_rice_yield_percent::FLOAT8 AS milled_rice_yield_percent,
                remarks, void_reason, voided_by, voided_at,
                created_by, version, created_at, updated_at
         FROM custom_milling_runs
         WHERE mill_id = $1 AND deleted_at IS NULL
           AND ($2::TEXT IS NULL OR status = $2)
         ORDER BY created_at DESC
         LIMIT $3 OFFSET $4",
    )
    .bind(auth.mill_id)
    .bind(status_filter)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| CloudCmRun {
                id: r.get("id"),
                run_no: r.get("run_no"),
                status: r.get("status"),
                started_at: r.get("started_at"),
                completed_at: r.get("completed_at"),
                total_orders: r.get("total_orders"),
                total_paddy_bags: r.get("total_paddy_bags"),
                weighed_paddy_kg: r.get("weighed_paddy_kg"),
                total_milled_rice_kg: r.get("total_milled_rice_kg"),
                total_milled_rice_bags: r.get("total_milled_rice_bags"),
                total_byproducts_kg: r.get("total_byproducts_kg"),
                milled_rice_yield_percent: r.get("milled_rice_yield_percent"),
                remarks: r.get("remarks"),
                void_reason: r.get("void_reason"),
                voided_by: r.get("voided_by"),
                voided_at: r.get("voided_at"),
                created_by: r.get("created_by"),
                version: r.get("version"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
                orders: vec![],
                byproducts: vec![],
            })
            .collect(),
    ))
}

pub async fn create_run(
    State(state): State<AppState>,
    auth: AuthContext,
    Json(req): Json<CreateCmRunRequest>,
) -> ServerResult<(StatusCode, Json<CloudCmRun>)> {
    auth.require_permission("custom_milling.mill")?;
    auth.ensure_web_write_allowed(state.config.web_write_enabled)?;

    let origin = auth.device_id.as_deref().unwrap_or("cloud");
    let bkk = bangkok_now();
    let buddhist_ym = format!("{:04}{:02}", bkk.year() + 543, bkk.month());

    let mut tx = state.pool.begin().await?;
    let run_prefix = match req
        .station_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(st) => format!("CMR-{}-{buddhist_ym}-%", st.to_uppercase()),
        None => format!("CMR-{buddhist_ym}-%"),
    };
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM custom_milling_runs
         WHERE mill_id = $1 AND run_no LIKE $2",
    )
    .bind(auth.mill_id)
    .bind(&run_prefix)
    .fetch_one(&mut *tx)
    .await?;

    let run_no = format_custom_milling_order_no(
        "CMR",
        req.station_code.as_deref(),
        &buddhist_ym,
        (count as u32) + 1,
    )?;

    let run_id = Uuid::now_v7();
    let row = sqlx::query(
        "INSERT INTO custom_milling_runs (
            id, mill_id, run_no, status, remarks, created_by, origin_device_id, synced_at
         ) VALUES ($1, $2, $3, 'open', $4, $5, $6, now())
         RETURNING row_to_json(custom_milling_runs.*) AS snap",
    )
    .bind(run_id)
    .bind(auth.mill_id)
    .bind(&run_no)
    .bind(req.remarks.trim())
    .bind(&auth.username)
    .bind(origin)
    .fetch_one(&mut *tx)
    .await?;

    let snap: serde_json::Value = row.get("snap");
    let seq = append_sync_event(
        &mut tx,
        Uuid::now_v7(),
        auth.mill_id,
        "custom_milling_runs",
        run_id,
        "insert",
        &snap,
        origin,
    )
    .await?;

    write_audit_log_tx(
        &mut tx,
        &auth,
        "CREATE_CM_RUN",
        "custom_milling_run",
        &run_id.to_string(),
        None,
        Some(serde_json::json!({ "run_no": run_no })),
    )
    .await?;

    tx.commit().await?;
    state.broadcaster.notify(auth.mill_id, seq, origin);

    let detail = fetch_run_detail(&state.pool, auth.mill_id, run_id).await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

pub async fn get_run(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(id): Path<Uuid>,
) -> ServerResult<Json<CloudCmRun>> {
    auth.require_any_permission(&["custom_milling.view", "custom_milling.mill"])?;
    let detail = fetch_run_detail(&state.pool, auth.mill_id, id).await?;
    Ok(Json(detail))
}

pub async fn scan_bag(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(run_id): Path<Uuid>,
    Json(req): Json<ScanBagRequest>,
) -> ServerResult<Json<ScanBagResponse>> {
    auth.require_permission("custom_milling.mill")?;
    auth.ensure_web_write_allowed(state.config.web_write_enabled)?;

    let parsed = parse_custom_milling_qr(&req.code)?;
    let bag_tag_code = match parsed {
        ParsedCustomMillingQr::BagTag { bag_tag_code, .. } => bag_tag_code,
        _ => {
            return Err(ServerError::BadRequest(
                "กรุณาสแกน Tag ถุงข้าว (รูปแบบ CMBAG:... หรือ CM-...-01/05)".into(),
            ))
        }
    };

    let origin = auth.device_id.as_deref().unwrap_or("cloud");
    let mut tx = state.pool.begin().await?;

    // Verify run is open
    let run_status_raw: String = sqlx::query_scalar(
        "SELECT status FROM custom_milling_runs
         WHERE id = $1 AND mill_id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(run_id)
    .bind(auth.mill_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ServerError::NotFound("ไม่พบรอบสีข้าว".into()))?;
    if CustomMillingRunStatus::from_str(&run_status_raw)? != CustomMillingRunStatus::Open {
        return Err(ServerError::BadRequest(
            "รอบสีข้าวนี้ไม่ได้อยู่ในสถานะเปิดใช้งาน".into(),
        ));
    }

    // Lock and validate bag
    let bag_row = sqlx::query(
        "SELECT id, order_id, bag_index, bag_total, bag_tag_code, status, run_id
         FROM custom_milling_bags
         WHERE mill_id = $1 AND bag_tag_code = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(auth.mill_id)
    .bind(&bag_tag_code)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ServerError::NotFound(format!("ไม่พบถุงข้าวรหัส {bag_tag_code}")))?;

    let bag_id: Uuid = bag_row.get("id");
    let order_id: Uuid = bag_row.get("order_id");
    let bag_total: i32 = bag_row.get("bag_total");
    let current_bag_status = CustomMillingBagStatus::from_str(bag_row.get("status"))?;
    validate_bag_transition(current_bag_status, CustomMillingBagStatus::Scanned)?;

    // Lock order
    let ord_row = sqlx::query(
        "SELECT order_no, status, product_id, rice_variety_snapshot,
                custody_warehouse_id, custody_warehouse_name_snapshot,
                paddy_weight_kg::FLOAT8 AS paddy_weight_kg
         FROM custom_milling_orders
         WHERE id = $1 AND mill_id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(order_id)
    .bind(auth.mill_id)
    .fetch_one(&mut *tx)
    .await?;

    let order_no: String = ord_row.get("order_no");
    let mut order_status = CustomMillingOrderStatus::from_str(ord_row.get("status"))?;

    // Update bag -> scanned
    let updated_bag_row = sqlx::query(
        "UPDATE custom_milling_bags
         SET status = 'scanned',
             run_id = $3,
             scanned_at = now(),
             scanned_by = $4,
             version = version + 1,
             updated_at = now(),
             synced_at = now(),
             origin_device_id = $5
         WHERE id = $1 AND mill_id = $2
         RETURNING id, order_id, bag_index, bag_total, bag_tag_code, status,
                   run_id, scanned_at, scanned_by, milled_at,
                   row_to_json(custom_milling_bags.*) AS snap",
    )
    .bind(bag_id)
    .bind(auth.mill_id)
    .bind(run_id)
    .bind(&auth.username)
    .bind(origin)
    .fetch_one(&mut *tx)
    .await?;

    let bag_snap: serde_json::Value = updated_bag_row.get("snap");
    append_sync_event(
        &mut tx,
        Uuid::now_v7(),
        auth.mill_id,
        "custom_milling_bags",
        bag_id,
        "update",
        &bag_snap,
        origin,
    )
    .await?;

    // Link order to run (upsert scanned_bags)
    let scanned_bags: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM custom_milling_bags
         WHERE order_id = $1 AND mill_id = $2 AND status IN ('scanned', 'milled')",
    )
    .bind(order_id)
    .bind(auth.mill_id)
    .fetch_one(&mut *tx)
    .await?;

    let ro_id = Uuid::now_v7();
    let ro_row = sqlx::query(
        "INSERT INTO custom_milling_run_orders (
            id, mill_id, run_id, order_id, scanned_bags, origin_device_id, synced_at
         ) VALUES ($1, $2, $3, $4, $5, $6, now())
         ON CONFLICT (run_id, order_id) DO UPDATE SET
            scanned_bags = EXCLUDED.scanned_bags,
            synced_at = now()
         RETURNING id, row_to_json(custom_milling_run_orders.*) AS snap",
    )
    .bind(ro_id)
    .bind(auth.mill_id)
    .bind(run_id)
    .bind(order_id)
    .bind(scanned_bags as i32)
    .bind(origin)
    .fetch_one(&mut *tx)
    .await?;

    let actual_ro_id: Uuid = ro_row.get("id");
    let ro_snap: serde_json::Value = ro_row.get("snap");
    let ro_op = if actual_ro_id == ro_id { "insert" } else { "update" };
    let mut last_seq = append_sync_event(
        &mut tx,
        Uuid::now_v7(),
        auth.mill_id,
        "custom_milling_run_orders",
        actual_ro_id,
        ro_op,
        &ro_snap,
        origin,
    )
    .await?;

    // On first scan of a queued order: transition queued -> milling + deduct custody paddy stock
    if order_status == CustomMillingOrderStatus::Queued {
        validate_order_transition(order_status, CustomMillingOrderStatus::Milling)?;
        order_status = CustomMillingOrderStatus::Milling;

        let ord_upd = sqlx::query(
            "UPDATE custom_milling_orders
             SET status = 'milling',
                 version = version + 1,
                 updated_at = now(),
                 synced_at = now(),
                 origin_device_id = $3
             WHERE id = $1 AND mill_id = $2
             RETURNING row_to_json(custom_milling_orders.*) AS snap",
        )
        .bind(order_id)
        .bind(auth.mill_id)
        .bind(origin)
        .fetch_one(&mut *tx)
        .await?;

        let ord_snap: serde_json::Value = ord_upd.get("snap");
        last_seq = append_sync_event(
            &mut tx,
            Uuid::now_v7(),
            auth.mill_id,
            "custom_milling_orders",
            order_id,
            "update",
            &ord_snap,
            origin,
        )
        .await?;

        let paddy_weight_kg: Option<f64> = ord_row.get("paddy_weight_kg");
        if let Some(paddy_kg) = paddy_weight_kg.filter(|w| *w > 0.0) {
            let custody_wh_id: Option<Uuid> = ord_row.get("custody_warehouse_id");
            let custody_wh_name: String = ord_row.get("custody_warehouse_name_snapshot");
            let product_id: Option<Uuid> = ord_row.get("product_id");
            let rice_variety: String = ord_row.get("rice_variety_snapshot");
            last_seq = insert_stock_movement_tx(
                &mut tx,
                auth.mill_id,
                custody_wh_id,
                &custody_wh_name,
                product_id,
                &rice_variety,
                "paddy",
                "out",
                -round2(paddy_kg),
                &order_no,
                "เบิกข้าวเปลือกฝากสีเข้าเครื่องสี",
                &auth.username,
                origin,
            )
            .await?;
        }
    } else if order_status != CustomMillingOrderStatus::Milling {
        return Err(ServerError::BadRequest(format!(
            "ใบฝากสี {order_no} อยู่ในสถานะ '{}' ไม่สามารถสแกนถุงเข้าเครื่องสีได้",
            order_status.as_str()
        )));
    }

    write_audit_log_tx(
        &mut tx,
        &auth,
        "SCAN_CM_BAG",
        "custom_milling_bag",
        &bag_id.to_string(),
        None,
        Some(serde_json::json!({
            "run_id": run_id,
            "order_no": order_no,
            "bag_tag_code": bag_tag_code,
        })),
    )
    .await?;

    tx.commit().await?;
    state.broadcaster.notify(auth.mill_id, last_seq, origin);

    Ok(Json(ScanBagResponse {
        bag: map_bag_row(&updated_bag_row),
        order_id,
        order_no,
        order_status: order_status.as_str().to_string(),
        scanned_bags: scanned_bags as i32,
        total_bags: bag_total,
    }))
}

pub async fn complete_run_order(
    State(state): State<AppState>,
    auth: AuthContext,
    Path((run_id, order_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<CompleteRunOrderRequest>,
) -> ServerResult<Json<CloudCmOrder>> {
    auth.require_permission("custom_milling.mill")?;
    auth.ensure_web_write_allowed(state.config.web_write_enabled)?;

    if !req.milled_rice_kg.is_finite() || req.milled_rice_kg <= 0.0 {
        return Err(ServerError::BadRequest(
            "น้ำหนักข้าวสารที่ได้ต้องมากกว่า 0 กก.".into(),
        ));
    }

    let origin = auth.device_id.as_deref().unwrap_or("cloud");
    let mut tx = state.pool.begin().await?;

    // Verify run is open and order is linked
    let run_status: String = sqlx::query_scalar(
        "SELECT status FROM custom_milling_runs
         WHERE id = $1 AND mill_id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(run_id)
    .bind(auth.mill_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ServerError::NotFound("ไม่พบรอบสีข้าว".into()))?;
    if CustomMillingRunStatus::from_str(&run_status)? != CustomMillingRunStatus::Open {
        return Err(ServerError::BadRequest("รอบสีข้าวนี้ปิดไปแล้ว".into()));
    }

    let ro_exists: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM custom_milling_run_orders
         WHERE run_id = $1 AND order_id = $2 AND mill_id = $3",
    )
    .bind(run_id)
    .bind(order_id)
    .bind(auth.mill_id)
    .fetch_optional(&mut *tx)
    .await?;
    if ro_exists.is_none() {
        return Err(ServerError::BadRequest(
            "ใบฝากสีนี้ยังไม่ได้ถูกสแกนเข้าในรอบสีนี้".into(),
        ));
    }

    let ord = sqlx::query(
        "SELECT order_no, status, paddy_bags, paddy_weight_kg::FLOAT8 AS paddy_weight_kg,
                fee_mode, fee_unit, fee_rate::FLOAT8 AS fee_rate,
                custody_warehouse_id, custody_warehouse_name_snapshot,
                product_id, rice_variety_snapshot
         FROM custom_milling_orders
         WHERE id = $1 AND mill_id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(order_id)
    .bind(auth.mill_id)
    .fetch_one(&mut *tx)
    .await?;

    let order_no: String = ord.get("order_no");
    let cur_status = CustomMillingOrderStatus::from_str(ord.get("status"))?;
    validate_order_transition(cur_status, CustomMillingOrderStatus::Ready)?;

    let paddy_bags = ord.get::<i32, _>("paddy_bags") as u32;
    let paddy_weight_kg: Option<f64> = ord.get("paddy_weight_kg");
    let fee_mode = FeeMode::from_str(ord.get("fee_mode"))?;
    let fee_unit = FeeUnit::from_str(ord.get("fee_unit"))?;
    let fee_rate: f64 = ord.get("fee_rate");
    let rounding_mode = get_mill_rounding_mode_tx(&mut tx, auth.mill_id).await?;

    let basis_weight_kg = paddy_weight_kg.unwrap_or(req.milled_rice_kg);
    let summary = calculate_custom_milling_order_summary(&CustomMillingOrderSummaryInput {
        paddy_weight_kg,
        paddy_bags,
        milled_rice_kg: req.milled_rice_kg,
        milled_rice_bags: req.milled_rice_bags,
        picked_up_kg: 0.0,
        picked_up_bags: 0,
        fee_input: CustomMillingFeeInput {
            fee_mode,
            fee_unit,
            fee_rate,
            basis_weight_kg,
            bag_count: paddy_bags,
            rounding_mode,
        },
    })?;

    // Mark scanned bags -> milled
    sqlx::query(
        "UPDATE custom_milling_bags
         SET status = 'milled',
             milled_at = now(),
             version = version + 1,
             updated_at = now(),
             synced_at = now(),
             origin_device_id = $3
         WHERE order_id = $1 AND mill_id = $2 AND status = 'scanned'",
    )
    .bind(order_id)
    .bind(auth.mill_id)
    .bind(origin)
    .execute(&mut *tx)
    .await?;

    // Update run_order
    sqlx::query(
        "UPDATE custom_milling_run_orders
         SET milled_rice_kg = $4::FLOAT8::NUMERIC,
             milled_rice_bags = $5,
             completed_at = now(),
             completed_by = $6,
             synced_at = now()
         WHERE run_id = $1 AND order_id = $2 AND mill_id = $3",
    )
    .bind(run_id)
    .bind(order_id)
    .bind(auth.mill_id)
    .bind(summary.milled_rice_kg)
    .bind(req.milled_rice_bags.map(|b| b as i32))
    .bind(&auth.username)
    .execute(&mut *tx)
    .await?;

    // Update order -> ready
    let ord_upd = sqlx::query(
        "UPDATE custom_milling_orders
         SET status = 'ready',
             milled_rice_kg = $3::FLOAT8::NUMERIC,
             milled_rice_bags = $4,
             yield_percent = $5::FLOAT8::NUMERIC,
             service_fee = $6::FLOAT8::NUMERIC,
             version = version + 1,
             updated_at = now(),
             synced_at = now(),
             origin_device_id = $7
         WHERE id = $1 AND mill_id = $2
         RETURNING row_to_json(custom_milling_orders.*) AS snap",
    )
    .bind(order_id)
    .bind(auth.mill_id)
    .bind(summary.milled_rice_kg)
    .bind(req.milled_rice_bags.map(|b| b as i32))
    .bind(summary.yield_percent)
    .bind(summary.service_fee)
    .bind(origin)
    .fetch_one(&mut *tx)
    .await?;

    let ord_snap: serde_json::Value = ord_upd.get("snap");
    append_sync_event(
        &mut tx,
        Uuid::now_v7(),
        auth.mill_id,
        "custom_milling_orders",
        order_id,
        "update",
        &ord_snap,
        origin,
    )
    .await?;

    // Custody milled rice stock IN
    let custody_wh_id: Option<Uuid> = ord.get("custody_warehouse_id");
    let custody_wh_name: String = ord.get("custody_warehouse_name_snapshot");
    let rice_variety: String = ord.get("rice_variety_snapshot");
    let last_seq = insert_stock_movement_tx(
        &mut tx,
        auth.mill_id,
        custody_wh_id,
        &custody_wh_name,
        None,
        &format!("ข้าวสาร ({rice_variety})"),
        "milled_rice",
        "in",
        summary.milled_rice_kg,
        &order_no,
        "ข้าวสารฝากสีพร้อมรับคืน",
        &auth.username,
        origin,
    )
    .await?;

    write_audit_log_tx(
        &mut tx,
        &auth,
        "COMPLETE_CM_ORDER",
        "custom_milling_order",
        &order_id.to_string(),
        None,
        Some(serde_json::json!({
            "run_id": run_id,
            "order_no": order_no,
            "milled_rice_kg": summary.milled_rice_kg,
            "milled_rice_bags": req.milled_rice_bags,
            "yield_percent": summary.yield_percent,
        })),
    )
    .await?;

    tx.commit().await?;
    state.broadcaster.notify(auth.mill_id, last_seq, origin);

    let detail = fetch_order_detail(&state.pool, auth.mill_id, order_id).await?;
    Ok(Json(detail))
}

pub async fn close_run(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(run_id): Path<Uuid>,
    Json(req): Json<CloseCmRunRequest>,
) -> ServerResult<Json<CloudCmRun>> {
    auth.require_permission("custom_milling.mill")?;
    auth.ensure_web_write_allowed(state.config.web_write_enabled)?;

    let origin = auth.device_id.as_deref().unwrap_or("cloud");
    let mut tx = state.pool.begin().await?;

    let run_row = sqlx::query(
        "SELECT run_no, status, remarks FROM custom_milling_runs
         WHERE id = $1 AND mill_id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(run_id)
    .bind(auth.mill_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ServerError::NotFound("ไม่พบรอบสีข้าว".into()))?;

    let run_no: String = run_row.get("run_no");
    let cur_status = CustomMillingRunStatus::from_str(run_row.get("status"))?;
    validate_run_transition(cur_status, CustomMillingRunStatus::Completed)?;

    // Fetch all orders in this run
    let ro_rows = sqlx::query(
        "SELECT o.order_no, o.status, o.paddy_bags,
                o.paddy_weight_kg::FLOAT8 AS paddy_weight_kg,
                ro.milled_rice_kg::FLOAT8 AS milled_rice_kg,
                COALESCE(ro.milled_rice_bags, 0) AS milled_rice_bags
         FROM custom_milling_run_orders ro
         JOIN custom_milling_orders o ON o.id = ro.order_id
         WHERE ro.run_id = $1 AND ro.mill_id = $2",
    )
    .bind(run_id)
    .bind(auth.mill_id)
    .fetch_all(&mut *tx)
    .await?;

    if ro_rows.is_empty() {
        return Err(ServerError::BadRequest(
            "ไม่สามารถปิดรอบสีที่ยังไม่มีใบฝากข้าวได้".into(),
        ));
    }

    let mut order_inputs = Vec::with_capacity(ro_rows.len());
    for row in &ro_rows {
        let st: String = row.get("status");
        if st == "milling" || st == "queued" {
            let ono: String = row.get("order_no");
            return Err(ServerError::BadRequest(format!(
                "ใบฝากสี {ono} ยังไม่ได้บันทึกจำนวนข้าวสาร กรุณาปิดใบฝากก่อนปิดรอบ"
            )));
        }
        order_inputs.push(CustomMillingRunOrderOutputInput {
            paddy_bags: row.get::<i32, _>("paddy_bags") as u32,
            paddy_weight_kg: row.get("paddy_weight_kg"),
            milled_rice_kg: row.get("milled_rice_kg"),
            milled_rice_bags: row.get::<i32, _>("milled_rice_bags").max(0) as u32,
        });
    }

    let mut bp_inputs = Vec::with_capacity(req.byproducts.len());
    for bp in &req.byproducts {
        let kind = ByproductKind::from_str(&bp.kind)?;
        if !bp.quantity_kg.is_finite() || bp.quantity_kg <= 0.0 {
            return Err(ServerError::BadRequest(
                "น้ำหนักผลพลอยได้ทุกรายการต้องมากกว่า 0 กก.".into(),
            ));
        }
        bp_inputs.push(CustomMillingRunByproductInput {
            kind,
            quantity_kg: bp.quantity_kg,
            belongs_to_mill: bp.belongs_to_mill,
        });
    }

    let run_summary = calculate_custom_milling_run_summary(&order_inputs, &bp_inputs)?;

    // Insert byproducts & credit mill warehouse stock for mill-retained byproducts
    for bp in &req.byproducts {
        let kind = ByproductKind::from_str(&bp.kind)?;
        let bp_name = bp.product_name.trim();
        if bp_name.is_empty() {
            return Err(ServerError::BadRequest("กรุณาระบุชื่อผลพลอยได้".into()));
        }

        let (wh_id, wh_name) = if bp.belongs_to_mill {
            resolve_default_mill_warehouse_tx(&mut tx, auth.mill_id, bp.warehouse_id).await?
        } else {
            (None, String::new())
        };

        let bp_id = Uuid::now_v7();
        let bp_row = sqlx::query(
            "INSERT INTO custom_milling_byproducts (
                id, mill_id, run_id, kind, product_id, product_name_snapshot,
                warehouse_id, warehouse_name_snapshot, quantity_kg,
                belongs_to_mill, note, created_by, origin_device_id, synced_at
             ) VALUES (
                $1, $2, $3, $4, $5, $6,
                $7, $8, $9::FLOAT8::NUMERIC,
                $10, $11, $12, $13, now()
             )
             RETURNING row_to_json(custom_milling_byproducts.*) AS snap",
        )
        .bind(bp_id)
        .bind(auth.mill_id)
        .bind(run_id)
        .bind(kind.as_str())
        .bind(bp.product_id)
        .bind(bp_name)
        .bind(wh_id)
        .bind(&wh_name)
        .bind(round2(bp.quantity_kg))
        .bind(bp.belongs_to_mill)
        .bind(bp.note.trim())
        .bind(&auth.username)
        .bind(origin)
        .fetch_one(&mut *tx)
        .await?;

        let bp_snap: serde_json::Value = bp_row.get("snap");
        append_sync_event(
            &mut tx,
            Uuid::now_v7(),
            auth.mill_id,
            "custom_milling_byproducts",
            bp_id,
            "insert",
            &bp_snap,
            origin,
        )
        .await?;

        if bp.belongs_to_mill {
            let cat = match kind {
                ByproductKind::FineBran | ByproductKind::CoarseBran => "bran",
                ByproductKind::BrokenRice => "broken_rice",
                ByproductKind::Husk => "husk",
                ByproductKind::Other => "other",
            };
            insert_stock_movement_tx(
                &mut tx,
                auth.mill_id,
                wh_id,
                &wh_name,
                bp.product_id,
                bp_name,
                cat,
                "in",
                round2(bp.quantity_kg),
                &run_no,
                "ผลพลอยได้จากการรับฝากสีข้าว (สต๊อกโรงสี)",
                &auth.username,
                origin,
            )
            .await?;
        }
    }

    let final_remarks = req
        .remarks
        .as_deref()
        .map(str::trim)
        .unwrap_or_else(|| run_row.get::<&str, _>("remarks"));

    let run_upd = sqlx::query(
        "UPDATE custom_milling_runs
         SET status = 'completed',
             completed_at = now(),
             total_orders = $3,
             total_paddy_bags = $4,
             weighed_paddy_kg = $5::FLOAT8::NUMERIC,
             total_milled_rice_kg = $6::FLOAT8::NUMERIC,
             total_milled_rice_bags = $7,
             total_byproducts_kg = $8::FLOAT8::NUMERIC,
             milled_rice_yield_percent = $9::FLOAT8::NUMERIC,
             remarks = $10,
             version = version + 1,
             updated_at = now(),
             synced_at = now(),
             origin_device_id = $11
         WHERE id = $1 AND mill_id = $2
         RETURNING row_to_json(custom_milling_runs.*) AS snap",
    )
    .bind(run_id)
    .bind(auth.mill_id)
    .bind(run_summary.order_count as i32)
    .bind(run_summary.total_paddy_bags as i32)
    .bind(run_summary.weighed_paddy_kg)
    .bind(run_summary.total_milled_rice_kg)
    .bind(run_summary.total_milled_rice_bags as i32)
    .bind(run_summary.total_byproducts_kg)
    .bind(run_summary.milled_rice_yield_percent)
    .bind(final_remarks)
    .bind(origin)
    .fetch_one(&mut *tx)
    .await?;

    let run_snap: serde_json::Value = run_upd.get("snap");
    let last_seq = append_sync_event(
        &mut tx,
        Uuid::now_v7(),
        auth.mill_id,
        "custom_milling_runs",
        run_id,
        "update",
        &run_snap,
        origin,
    )
    .await?;

    write_audit_log_tx(
        &mut tx,
        &auth,
        "CLOSE_CM_RUN",
        "custom_milling_run",
        &run_id.to_string(),
        None,
        Some(serde_json::json!({
            "run_no": run_no,
            "total_milled_rice_kg": run_summary.total_milled_rice_kg,
            "total_byproducts_kg": run_summary.total_byproducts_kg,
            "mill_byproducts_kg": run_summary.mill_byproducts_kg,
        })),
    )
    .await?;

    tx.commit().await?;
    state.broadcaster.notify(auth.mill_id, last_seq, origin);

    let detail = fetch_run_detail(&state.pool, auth.mill_id, run_id).await?;
    Ok(Json(detail))
}

// ---------------------------------------------------------------------------
// Task 2.3: Staff QR Lookup, Partial/Full Pickup & Void Reversal
// ---------------------------------------------------------------------------

pub async fn get_order_by_qr(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(raw_code): Path<String>,
) -> ServerResult<Json<CloudCmOrder>> {
    auth.require_any_permission(&["custom_milling.view", "custom_milling.pickup"])?;
    let trimmed = raw_code.trim();
    if trimmed.is_empty() {
        return Err(ServerError::BadRequest("กรุณาระบุรหัส QR หรือเลขที่ใบฝาก".into()));
    }

    let order_id: Option<Uuid> = match parse_custom_milling_qr(trimmed) {
        Ok(ParsedCustomMillingQr::OrderStatus { public_token }) => {
            sqlx::query_scalar(
                "SELECT id FROM custom_milling_orders
                 WHERE mill_id = $1 AND public_token = $2 AND deleted_at IS NULL",
            )
            .bind(auth.mill_id)
            .bind(&public_token)
            .fetch_optional(&state.pool)
            .await?
        }
        Ok(ParsedCustomMillingQr::OrderCode { order_no })
        | Ok(ParsedCustomMillingQr::BagTag { order_no, .. }) => {
            sqlx::query_scalar(
                "SELECT id FROM custom_milling_orders
                 WHERE mill_id = $1 AND order_no = $2 AND deleted_at IS NULL",
            )
            .bind(auth.mill_id)
            .bind(&order_no)
            .fetch_optional(&state.pool)
            .await?
        }
        Err(_) => {
            // Also allow passing raw public_token directly
            sqlx::query_scalar(
                "SELECT id FROM custom_milling_orders
                 WHERE mill_id = $1 AND (public_token = $2 OR order_no = $3 OR queue_code = $3)
                   AND deleted_at IS NULL
                 ORDER BY created_at DESC LIMIT 1",
            )
            .bind(auth.mill_id)
            .bind(trimmed)
            .bind(trimmed.to_uppercase())
            .fetch_optional(&state.pool)
            .await?
        }
    };

    let id = order_id.ok_or_else(|| ServerError::NotFound("ไม่พบใบฝากสีข้าวจากรหัสที่สแกน".into()))?;
    let detail = fetch_order_detail(&state.pool, auth.mill_id, id).await?;
    Ok(Json(detail))
}

pub async fn record_pickup(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(order_id): Path<Uuid>,
    Json(req): Json<RecordPickupRequest>,
) -> ServerResult<Json<CloudCmOrder>> {
    auth.require_permission("custom_milling.pickup")?;
    auth.ensure_web_write_allowed(state.config.web_write_enabled)?;

    if !req.pickup_kg.is_finite() || req.pickup_kg < 0.0 {
        return Err(ServerError::BadRequest(
            "น้ำหนักข้าวสารที่รับคืนต้องเป็นตัวเลขที่ไม่ติดลบ".into(),
        ));
    }
    if req.pickup_kg <= 0.0 && req.pickup_bags == 0 {
        return Err(ServerError::BadRequest(
            "กรุณาระบุน้ำหนักหรือจำนวนถุงข้าวสารที่รับคืน".into(),
        ));
    }

    let origin = auth.device_id.as_deref().unwrap_or("cloud");
    let mut tx = state.pool.begin().await?;

    let ord = sqlx::query(
        "SELECT order_no, status, paddy_bags,
                paddy_weight_kg::FLOAT8 AS paddy_weight_kg,
                milled_rice_kg::FLOAT8 AS milled_rice_kg,
                milled_rice_bags,
                picked_up_kg::FLOAT8 AS picked_up_kg,
                picked_up_bags,
                fee_mode, fee_unit, fee_rate::FLOAT8 AS fee_rate,
                service_fee::FLOAT8 AS service_fee,
                payment_status, payment_method, payment_reference,
                custody_warehouse_id, custody_warehouse_name_snapshot,
                rice_variety_snapshot
         FROM custom_milling_orders
         WHERE id = $1 AND mill_id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(order_id)
    .bind(auth.mill_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ServerError::NotFound("ไม่พบใบฝากสีข้าว".into()))?;

    let order_no: String = ord.get("order_no");
    let cur_status = CustomMillingOrderStatus::from_str(ord.get("status"))?;
    let prev_picked_kg: f64 = ord.get("picked_up_kg");
    let prev_picked_bags: i32 = ord.get("picked_up_bags");
    let new_picked_kg = round2(prev_picked_kg + req.pickup_kg);
    let new_picked_bags = (prev_picked_bags.max(0) as u32).saturating_add(req.pickup_bags);

    let fee_mode = FeeMode::from_str(ord.get("fee_mode"))?;
    let fee_unit = FeeUnit::from_str(ord.get("fee_unit"))?;
    let fee_rate: f64 = ord.get("fee_rate");
    let service_fee: f64 = ord.get("service_fee");
    let rounding_mode = get_mill_rounding_mode_tx(&mut tx, auth.mill_id).await?;

    let summary = calculate_custom_milling_order_summary(&CustomMillingOrderSummaryInput {
        paddy_weight_kg: ord.get("paddy_weight_kg"),
        paddy_bags: ord.get::<i32, _>("paddy_bags") as u32,
        milled_rice_kg: ord.get("milled_rice_kg"),
        milled_rice_bags: ord
            .get::<Option<i32>, _>("milled_rice_bags")
            .map(|b| b.max(0) as u32),
        picked_up_kg: new_picked_kg,
        picked_up_bags: new_picked_bags,
        fee_input: CustomMillingFeeInput {
            fee_mode,
            fee_unit,
            fee_rate,
            basis_weight_kg: ord
                .get::<Option<f64>, _>("paddy_weight_kg")
                .unwrap_or_else(|| ord.get("milled_rice_kg")),
            bag_count: ord.get::<i32, _>("paddy_bags") as u32,
            rounding_mode,
        },
    })?;

    let next_status = if summary.is_fully_picked_up {
        CustomMillingOrderStatus::PickedUp
    } else {
        CustomMillingOrderStatus::PartialPickup
    };
    validate_order_transition(cur_status, next_status)?;

    // Payment handling (for paid orders)
    let mut payment_status: String = ord.get("payment_status");
    let mut payment_method: String = ord.get("payment_method");
    let mut payment_reference: String = ord.get("payment_reference");
    let mut fee_paid_now = 0.0;
    let mut mark_paid_now = false;

    if req.pay_fee && fee_mode == FeeMode::Paid && payment_status == "unpaid" {
        validate_payment_method(&req.payment_method)?;
        payment_status = "paid".to_string();
        payment_method = req.payment_method.clone();
        payment_reference = req.payment_reference.trim().to_string();
        fee_paid_now = service_fee;
        mark_paid_now = true;
    }

    let pickup_id = Uuid::now_v7();
    let pickup_row = sqlx::query(
        "INSERT INTO custom_milling_pickups (
            id, mill_id, order_id, pickup_kg, pickup_bags, receiver_name,
            fee_paid, payment_method, payment_reference, note,
            created_by, origin_device_id, synced_at
         ) VALUES (
            $1, $2, $3, $4::FLOAT8::NUMERIC, $5, $6,
            $7::FLOAT8::NUMERIC, $8, $9, $10,
            $11, $12, now()
         )
         RETURNING row_to_json(custom_milling_pickups.*) AS snap",
    )
    .bind(pickup_id)
    .bind(auth.mill_id)
    .bind(order_id)
    .bind(round2(req.pickup_kg))
    .bind(req.pickup_bags as i32)
    .bind(req.receiver_name.trim())
    .bind(fee_paid_now)
    .bind(if mark_paid_now {
        payment_method.as_str()
    } else {
        ""
    })
    .bind(if mark_paid_now {
        payment_reference.as_str()
    } else {
        ""
    })
    .bind(req.note.trim())
    .bind(&auth.username)
    .bind(origin)
    .fetch_one(&mut *tx)
    .await?;

    let pickup_snap: serde_json::Value = pickup_row.get("snap");
    append_sync_event(
        &mut tx,
        Uuid::now_v7(),
        auth.mill_id,
        "custom_milling_pickups",
        pickup_id,
        "insert",
        &pickup_snap,
        origin,
    )
    .await?;

    let ord_upd = sqlx::query(
        "UPDATE custom_milling_orders
         SET status = $3,
             picked_up_kg = $4::FLOAT8::NUMERIC,
             picked_up_bags = $5,
             payment_status = $6,
             payment_method = $7,
             payment_reference = $8,
             paid_at = CASE WHEN $9 THEN now() ELSE paid_at END,
             paid_by = CASE WHEN $9 THEN $10 ELSE paid_by END,
             version = version + 1,
             updated_at = now(),
             synced_at = now(),
             origin_device_id = $11
         WHERE id = $1 AND mill_id = $2
         RETURNING row_to_json(custom_milling_orders.*) AS snap",
    )
    .bind(order_id)
    .bind(auth.mill_id)
    .bind(next_status.as_str())
    .bind(new_picked_kg)
    .bind(new_picked_bags as i32)
    .bind(&payment_status)
    .bind(&payment_method)
    .bind(&payment_reference)
    .bind(mark_paid_now)
    .bind(&auth.username)
    .bind(origin)
    .fetch_one(&mut *tx)
    .await?;

    let ord_snap: serde_json::Value = ord_upd.get("snap");
    let mut last_seq = append_sync_event(
        &mut tx,
        Uuid::now_v7(),
        auth.mill_id,
        "custom_milling_orders",
        order_id,
        "update",
        &ord_snap,
        origin,
    )
    .await?;

    // Deduct custody milled rice stock
    if req.pickup_kg > 0.0 {
        let custody_wh_id: Option<Uuid> = ord.get("custody_warehouse_id");
        let custody_wh_name: String = ord.get("custody_warehouse_name_snapshot");
        let rice_variety: String = ord.get("rice_variety_snapshot");
        last_seq = insert_stock_movement_tx(
            &mut tx,
            auth.mill_id,
            custody_wh_id,
            &custody_wh_name,
            None,
            &format!("ข้าวสาร ({rice_variety})"),
            "milled_rice",
            "out",
            -round2(req.pickup_kg),
            &order_no,
            "ส่งมอบข้าวสารคืนลูกค้า",
            &auth.username,
            origin,
        )
        .await?;
    }

    write_audit_log_tx(
        &mut tx,
        &auth,
        "PICKUP_CM_ORDER",
        "custom_milling_order",
        &order_id.to_string(),
        None,
        Some(serde_json::json!({
            "order_no": order_no,
            "pickup_kg": round2(req.pickup_kg),
            "pickup_bags": req.pickup_bags,
            "next_status": next_status.as_str(),
            "fee_paid": fee_paid_now,
        })),
    )
    .await?;

    tx.commit().await?;
    state.broadcaster.notify(auth.mill_id, last_seq, origin);

    let detail = fetch_order_detail(&state.pool, auth.mill_id, order_id).await?;
    Ok(Json(detail))
}

async fn reverse_stock_for_reference_tx(
    tx: &mut Transaction<'_, Postgres>,
    mill_id: Uuid,
    reference_no: &str,
    note: &str,
    username: &str,
    origin: &str,
) -> ServerResult<Option<i64>> {
    let net_rows = sqlx::query(
        "SELECT warehouse_id,
                MAX(warehouse_name_snapshot) AS warehouse_name,
                product_id,
                product_name_snapshot,
                product_category_snapshot,
                ROUND(SUM(quantity_kg), 3)::FLOAT8 AS net_kg
         FROM stock_movements
         WHERE mill_id = $1 AND reference_no = $2
         GROUP BY warehouse_id, product_id, product_name_snapshot, product_category_snapshot
         HAVING ABS(SUM(quantity_kg)) > 0.0001",
    )
    .bind(mill_id)
    .bind(reference_no)
    .fetch_all(&mut **tx)
    .await?;

    let mut last_seq = None;
    for r in net_rows {
        let net_kg: f64 = r.get("net_kg");
        let seq = insert_stock_movement_tx(
            tx,
            mill_id,
            r.get("warehouse_id"),
            r.get("warehouse_name"),
            r.get("product_id"),
            r.get("product_name_snapshot"),
            r.get("product_category_snapshot"),
            "void_reversal",
            -round2(net_kg),
            reference_no,
            note,
            username,
            origin,
        )
        .await?;
        last_seq = Some(seq);
    }
    Ok(last_seq)
}

pub async fn void_order(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(order_id): Path<Uuid>,
    Json(req): Json<VoidRequest>,
) -> ServerResult<Json<CloudCmOrder>> {
    auth.require_permission("custom_milling.void")?;
    auth.ensure_web_write_allowed(state.config.web_write_enabled)?;

    let reason = req.reason.trim();
    if reason.is_empty() {
        return Err(ServerError::BadRequest("กรุณาระบุเหตุผลการยกเลิกใบฝากสี".into()));
    }

    let origin = auth.device_id.as_deref().unwrap_or("cloud");
    let mut tx = state.pool.begin().await?;

    let ord = sqlx::query(
        "SELECT order_no, status FROM custom_milling_orders
         WHERE id = $1 AND mill_id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(order_id)
    .bind(auth.mill_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ServerError::NotFound("ไม่พบใบฝากสีข้าว".into()))?;

    let order_no: String = ord.get("order_no");
    let cur_status = CustomMillingOrderStatus::from_str(ord.get("status"))?;
    validate_order_transition(cur_status, CustomMillingOrderStatus::Voided)?;

    sqlx::query(
        "UPDATE custom_milling_bags
         SET status = 'voided',
             version = version + 1,
             updated_at = now(),
             synced_at = now(),
             origin_device_id = $3
         WHERE order_id = $1 AND mill_id = $2 AND status <> 'voided'",
    )
    .bind(order_id)
    .bind(auth.mill_id)
    .bind(origin)
    .execute(&mut *tx)
    .await?;

    let ord_upd = sqlx::query(
        "UPDATE custom_milling_orders
         SET status = 'voided',
             payment_status = 'voided',
             void_reason = $3,
             voided_by = $4,
             voided_at = now(),
             version = version + 1,
             updated_at = now(),
             synced_at = now(),
             origin_device_id = $5
         WHERE id = $1 AND mill_id = $2
         RETURNING row_to_json(custom_milling_orders.*) AS snap",
    )
    .bind(order_id)
    .bind(auth.mill_id)
    .bind(reason)
    .bind(&auth.username)
    .bind(origin)
    .fetch_one(&mut *tx)
    .await?;

    let ord_snap: serde_json::Value = ord_upd.get("snap");
    let mut last_seq = append_sync_event(
        &mut tx,
        Uuid::now_v7(),
        auth.mill_id,
        "custom_milling_orders",
        order_id,
        "update",
        &ord_snap,
        origin,
    )
    .await?;

    if let Some(seq) = reverse_stock_for_reference_tx(
        &mut tx,
        auth.mill_id,
        &order_no,
        &format!("ยกเลิกใบฝากสี ({reason})"),
        &auth.username,
        origin,
    )
    .await?
    {
        last_seq = seq;
    }

    write_audit_log_tx(
        &mut tx,
        &auth,
        "VOID_CM_ORDER",
        "custom_milling_order",
        &order_id.to_string(),
        Some(serde_json::json!({ "status": cur_status.as_str() })),
        Some(serde_json::json!({ "status": "voided", "reason": reason })),
    )
    .await?;

    tx.commit().await?;
    state.broadcaster.notify(auth.mill_id, last_seq, origin);

    let detail = fetch_order_detail(&state.pool, auth.mill_id, order_id).await?;
    Ok(Json(detail))
}

pub async fn void_run(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(run_id): Path<Uuid>,
    Json(req): Json<VoidRequest>,
) -> ServerResult<Json<CloudCmRun>> {
    auth.require_permission("custom_milling.void")?;
    auth.ensure_web_write_allowed(state.config.web_write_enabled)?;

    let reason = req.reason.trim();
    if reason.is_empty() {
        return Err(ServerError::BadRequest("กรุณาระบุเหตุผลการยกเลิกรอบสีข้าว".into()));
    }

    let origin = auth.device_id.as_deref().unwrap_or("cloud");
    let mut tx = state.pool.begin().await?;

    let run = sqlx::query(
        "SELECT run_no, status FROM custom_milling_runs
         WHERE id = $1 AND mill_id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(run_id)
    .bind(auth.mill_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ServerError::NotFound("ไม่พบรอบสีข้าว".into()))?;

    let run_no: String = run.get("run_no");
    let cur_status = CustomMillingRunStatus::from_str(run.get("status"))?;
    validate_run_transition(cur_status, CustomMillingRunStatus::Voided)?;

    let run_upd = sqlx::query(
        "UPDATE custom_milling_runs
         SET status = 'voided',
             void_reason = $3,
             voided_by = $4,
             voided_at = now(),
             version = version + 1,
             updated_at = now(),
             synced_at = now(),
             origin_device_id = $5
         WHERE id = $1 AND mill_id = $2
         RETURNING row_to_json(custom_milling_runs.*) AS snap",
    )
    .bind(run_id)
    .bind(auth.mill_id)
    .bind(reason)
    .bind(&auth.username)
    .bind(origin)
    .fetch_one(&mut *tx)
    .await?;

    let run_snap: serde_json::Value = run_upd.get("snap");
    let mut last_seq = append_sync_event(
        &mut tx,
        Uuid::now_v7(),
        auth.mill_id,
        "custom_milling_runs",
        run_id,
        "update",
        &run_snap,
        origin,
    )
    .await?;

    if let Some(seq) = reverse_stock_for_reference_tx(
        &mut tx,
        auth.mill_id,
        &run_no,
        &format!("ยกเลิกรอบสีข้าวฝากสี ({reason})"),
        &auth.username,
        origin,
    )
    .await?
    {
        last_seq = seq;
    }

    write_audit_log_tx(
        &mut tx,
        &auth,
        "VOID_CM_RUN",
        "custom_milling_run",
        &run_id.to_string(),
        Some(serde_json::json!({ "status": cur_status.as_str() })),
        Some(serde_json::json!({ "status": "voided", "reason": reason })),
    )
    .await?;

    tx.commit().await?;
    state.broadcaster.notify(auth.mill_id, last_seq, origin);

    let detail = fetch_run_detail(&state.pool, auth.mill_id, run_id).await?;
    Ok(Json(detail))
}

// ---------------------------------------------------------------------------
// Task 2.4: Public QR Status API (Unauthenticated, IP Rate-Limited, PDPA)
// ---------------------------------------------------------------------------

pub async fn public_order_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(public_token): Path<String>,
) -> ServerResult<Json<PublicCustomMillingStatusResponse>> {
    let client_ip = extract_client_ip(&headers);
    if !state.public_qr_limiter.check(&client_ip) {
        return Err(ServerError::RateLimited);
    }

    let token = public_token.trim();
    if token.is_empty() || token.len() > 128 {
        return Err(ServerError::NotFound("ไม่พบใบฝากสีข้าว".into()));
    }

    let row = sqlx::query(
        "SELECT m.name AS mill_name,
                o.order_no, o.queue_code,
                o.customer_name_snapshot, o.customer_phone_snapshot,
                o.rice_variety_snapshot,
                o.paddy_bags, o.paddy_weight_kg::FLOAT8 AS paddy_weight_kg,
                o.status,
                o.milled_rice_kg::FLOAT8 AS milled_rice_kg, o.milled_rice_bags,
                o.picked_up_kg::FLOAT8 AS picked_up_kg,
                o.fee_mode, o.service_fee::FLOAT8 AS service_fee, o.payment_status,
                o.created_at, o.updated_at
         FROM custom_milling_orders o
         JOIN mills m ON m.id = o.mill_id
         WHERE o.public_token = $1 AND o.deleted_at IS NULL",
    )
    .bind(token)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ServerError::NotFound("ไม่พบใบฝากสีข้าว".into()))?;

    let milled_rice_kg: f64 = row.get("milled_rice_kg");
    let picked_up_kg: f64 = row.get("picked_up_kg");
    let raw_phone: String = row.get("customer_phone_snapshot");

    Ok(Json(PublicCustomMillingStatusResponse {
        mill_name: row.get("mill_name"),
        order_no: row.get("order_no"),
        queue_code: row.get("queue_code"),
        customer_name: row.get("customer_name_snapshot"),
        customer_phone_masked: mask_phone_pdpa(&raw_phone),
        rice_variety: row.get("rice_variety_snapshot"),
        paddy_bags: row.get("paddy_bags"),
        paddy_weight_kg: row.get("paddy_weight_kg"),
        status: row.get("status"),
        milled_rice_kg,
        milled_rice_bags: row.get("milled_rice_bags"),
        picked_up_kg,
        remaining_pickup_kg: round2((milled_rice_kg - picked_up_kg).max(0.0)),
        fee_mode: row.get("fee_mode"),
        service_fee: row.get("service_fee"),
        payment_status: row.get("payment_status"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }))
}

// ---------------------------------------------------------------------------
// Task 2.5: Custom Milling Reports API
// ---------------------------------------------------------------------------

pub async fn get_reports(
    State(state): State<AppState>,
    auth: AuthContext,
    Query(q): Query<CmReportQuery>,
) -> ServerResult<Json<CmReportResponse>> {
    auth.require_permission("custom_milling.report")?;

    let date_from = q
        .date_from
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(parse_date_lower_bound)
        .transpose()?;
    let date_to_excl = q
        .date_to
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(parse_date_exclusive_upper_bound)
        .transpose()?;

    let kpi = sqlx::query(
        "SELECT
            COUNT(*) FILTER (WHERE status <> 'voided') AS total_orders,
            COUNT(*) FILTER (WHERE status IN ('ready', 'partial_pickup', 'picked_up')) AS completed_orders,
            COUNT(*) FILTER (WHERE status = 'voided') AS voided_orders,
            COALESCE(SUM(paddy_bags) FILTER (WHERE status <> 'voided'), 0)::BIGINT AS total_paddy_bags,
            COALESCE(SUM(paddy_weight_kg) FILTER (WHERE status <> 'voided'), 0)::FLOAT8 AS weighed_paddy_kg,
            COALESCE(SUM(milled_rice_kg) FILTER (WHERE status <> 'voided'), 0)::FLOAT8 AS total_milled_rice_kg,
            AVG(yield_percent) FILTER (WHERE status <> 'voided' AND yield_percent IS NOT NULL)::FLOAT8 AS avg_yield_percent,
            COALESCE(SUM(service_fee) FILTER (WHERE status <> 'voided'), 0)::FLOAT8 AS total_service_fee,
            COALESCE(SUM(service_fee) FILTER (WHERE status <> 'voided' AND payment_status = 'paid'), 0)::FLOAT8 AS paid_service_fee,
            COALESCE(SUM(service_fee) FILTER (WHERE status <> 'voided' AND payment_status = 'unpaid'), 0)::FLOAT8 AS unpaid_service_fee
         FROM custom_milling_orders
         WHERE mill_id = $1 AND deleted_at IS NULL
           AND ($2::TEXT IS NULL OR (created_at AT TIME ZONE 'Asia/Bangkok')::date >= $2::date)
           AND ($3::TEXT IS NULL OR (created_at AT TIME ZONE 'Asia/Bangkok')::date < $3::date)",
    )
    .bind(auth.mill_id)
    .bind(&date_from)
    .bind(&date_to_excl)
    .fetch_one(&state.pool)
    .await?;

    // Current live backlog (not restricted by date range)
    let backlog = sqlx::query(
        "SELECT
            COUNT(*) FILTER (WHERE status = 'queued') AS queued_count,
            COUNT(*) FILTER (WHERE status = 'milling') AS milling_count,
            COUNT(*) FILTER (WHERE status = 'ready') AS ready_count,
            COUNT(*) FILTER (WHERE status = 'partial_pickup') AS partial_count,
            COALESCE(SUM(GREATEST(milled_rice_kg - picked_up_kg, 0))
                FILTER (WHERE status IN ('ready', 'partial_pickup')), 0)::FLOAT8 AS pending_pickup_rice_kg
         FROM custom_milling_orders
         WHERE mill_id = $1 AND deleted_at IS NULL",
    )
    .bind(auth.mill_id)
    .fetch_one(&state.pool)
    .await?;

    let bp_rows = sqlx::query(
        "SELECT bp.kind,
                COALESCE(SUM(bp.quantity_kg), 0)::FLOAT8 AS total_kg,
                COALESCE(SUM(bp.quantity_kg) FILTER (WHERE bp.belongs_to_mill = TRUE), 0)::FLOAT8 AS mill_kg
         FROM custom_milling_byproducts bp
         JOIN custom_milling_runs r ON r.id = bp.run_id
         WHERE bp.mill_id = $1 AND r.status <> 'voided' AND r.deleted_at IS NULL
           AND ($2::TEXT IS NULL OR (bp.created_at AT TIME ZONE 'Asia/Bangkok')::date >= $2::date)
           AND ($3::TEXT IS NULL OR (bp.created_at AT TIME ZONE 'Asia/Bangkok')::date < $3::date)
         GROUP BY bp.kind
         ORDER BY total_kg DESC",
    )
    .bind(auth.mill_id)
    .bind(&date_from)
    .bind(&date_to_excl)
    .fetch_all(&state.pool)
    .await?;

    let mut total_byproducts_kg = 0.0;
    let mut mill_byproducts_kg = 0.0;
    let by_byproduct_kind: Vec<CmReportByproductRow> = bp_rows
        .into_iter()
        .map(|r| {
            let t: f64 = r.get("total_kg");
            let m: f64 = r.get("mill_kg");
            total_byproducts_kg += t;
            mill_byproducts_kg += m;
            CmReportByproductRow {
                kind: r.get("kind"),
                total_kg: round2(t),
                mill_kg: round2(m),
            }
        })
        .collect();

    let day_rows = sqlx::query(
        "SELECT TO_CHAR((created_at AT TIME ZONE 'Asia/Bangkok')::date, 'YYYY-MM-DD') AS day_str,
                COUNT(*) AS order_count,
                COALESCE(SUM(paddy_bags), 0)::BIGINT AS total_paddy_bags,
                COALESCE(SUM(milled_rice_kg), 0)::FLOAT8 AS total_milled_rice_kg,
                COALESCE(SUM(service_fee), 0)::FLOAT8 AS total_service_fee
         FROM custom_milling_orders
         WHERE mill_id = $1 AND deleted_at IS NULL AND status <> 'voided'
           AND ($2::TEXT IS NULL OR (created_at AT TIME ZONE 'Asia/Bangkok')::date >= $2::date)
           AND ($3::TEXT IS NULL OR (created_at AT TIME ZONE 'Asia/Bangkok')::date < $3::date)
         GROUP BY day_str
         ORDER BY day_str DESC",
    )
    .bind(auth.mill_id)
    .bind(&date_from)
    .bind(&date_to_excl)
    .fetch_all(&state.pool)
    .await?;

    let by_day: Vec<CmReportDailyRow> = day_rows
        .into_iter()
        .map(|r| CmReportDailyRow {
            date: r.get("day_str"),
            order_count: r.get("order_count"),
            total_paddy_bags: r.get("total_paddy_bags"),
            total_milled_rice_kg: round2(r.get("total_milled_rice_kg")),
            total_service_fee: round2(r.get("total_service_fee")),
        })
        .collect();

    let avg_yield_percent: Option<f64> = kpi.get::<Option<f64>, _>("avg_yield_percent").map(round2);

    Ok(Json(CmReportResponse {
        total_orders: kpi.get("total_orders"),
        completed_orders: kpi.get("completed_orders"),
        voided_orders: kpi.get("voided_orders"),
        total_paddy_bags: kpi.get("total_paddy_bags"),
        weighed_paddy_kg: round2(kpi.get("weighed_paddy_kg")),
        total_milled_rice_kg: round2(kpi.get("total_milled_rice_kg")),
        avg_yield_percent,
        total_byproducts_kg: round2(total_byproducts_kg),
        mill_byproducts_kg: round2(mill_byproducts_kg),
        total_service_fee: round2(kpi.get("total_service_fee")),
        paid_service_fee: round2(kpi.get("paid_service_fee")),
        unpaid_service_fee: round2(kpi.get("unpaid_service_fee")),
        queued_count: backlog.get("queued_count"),
        milling_count: backlog.get("milling_count"),
        ready_for_pickup_count: backlog.get("ready_count"),
        partial_pickup_count: backlog.get("partial_count"),
        pending_pickup_rice_kg: round2(backlog.get("pending_pickup_rice_kg")),
        by_day,
        by_byproduct_kind,
    }))
}
