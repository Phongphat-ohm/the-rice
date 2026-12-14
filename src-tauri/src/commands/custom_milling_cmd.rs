use chrono::{Datelike, Local};
use rand_core::{OsRng, RngCore};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::State;
use the_rice_core::{
    calculator::{round2, RoundingMode},
    custom_milling::{
        calculate_custom_milling_fee, calculate_custom_milling_order_summary,
        calculate_custom_milling_run_summary, format_bag_tag_code, format_custom_milling_order_no,
        parse_custom_milling_qr, validate_bag_transition, validate_order_transition,
        validate_run_transition, ByproductKind, CustomMillingBagStatus, CustomMillingFeeInput,
        CustomMillingOrderStatus, CustomMillingOrderSummaryInput, CustomMillingRunByproductInput,
        CustomMillingRunOrderOutputInput, CustomMillingRunStatus, FeeMode, FeeUnit,
        ParsedCustomMillingQr,
    },
    validation::{parse_date_exclusive_upper_bound, parse_date_lower_bound, validate_payment_method},
};

use crate::commands::warehouse_cmd::record_stock_movement;
use crate::db::{outbox, with_transaction, write_audit_log};
use crate::error::{AppError, AppResult};
use crate::security::rbac::{require_any_permission, require_permission};
use crate::state::AppState;

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CmCustomer {
    pub id: i64,
    pub full_name: String,
    pub phone: String,
    pub address: String,
    pub note: String,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateCmOrderRequest {
    pub customer_id: Option<i64>,
    pub customer_name: String,
    #[serde(default)]
    pub customer_phone: String,
    #[serde(default)]
    pub customer_address: String,
    pub product_id: Option<i64>,
    pub rice_variety: String,
    pub custody_warehouse_id: Option<i64>,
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
}

fn default_fee_mode() -> String {
    "byproduct_exchange".into()
}
fn default_fee_unit() -> String {
    "per_bag".into()
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CmBag {
    pub id: i64,
    pub order_id: i64,
    pub bag_index: i64,
    pub bag_total: i64,
    pub bag_tag_code: String,
    pub status: String,
    pub run_id: Option<i64>,
    pub scanned_at: Option<String>,
    pub scanned_by: Option<String>,
    pub milled_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CmPickup {
    pub id: i64,
    pub order_id: i64,
    pub pickup_kg: f64,
    pub pickup_bags: i64,
    pub receiver_name: String,
    pub fee_paid: f64,
    pub payment_method: String,
    pub payment_reference: String,
    pub note: String,
    pub created_by: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CmOrder {
    pub id: i64,
    pub order_no: String,
    pub queue_code: String,
    pub public_token: String,
    pub customer_id: Option<i64>,
    pub customer_name: String,
    pub customer_phone: String,
    pub product_id: Option<i64>,
    pub rice_variety: String,
    pub custody_warehouse_id: Option<i64>,
    pub custody_warehouse_name: String,
    pub paddy_bags: i64,
    pub paddy_weight_kg: Option<f64>,
    pub milled_rice_kg: f64,
    pub milled_rice_bags: Option<i64>,
    pub yield_percent: Option<f64>,
    pub picked_up_kg: f64,
    pub picked_up_bags: i64,
    pub remaining_pickup_kg: f64,
    pub fee_mode: String,
    pub fee_unit: String,
    pub fee_rate: f64,
    pub service_fee: f64,
    pub payment_status: String,
    pub payment_method: String,
    pub payment_reference: String,
    pub paid_at: Option<String>,
    pub paid_by: Option<String>,
    pub status: String,
    pub remarks: String,
    pub void_reason: Option<String>,
    pub voided_by: Option<String>,
    pub voided_at: Option<String>,
    pub created_by: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub bags: Vec<CmBag>,
    #[serde(default)]
    pub pickups: Vec<CmPickup>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ListCmOrdersFilter {
    pub status: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub q: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateCmRunRequest {
    #[serde(default)]
    pub remarks: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanCmBagResponse {
    pub bag: CmBag,
    pub order_id: i64,
    pub order_no: String,
    pub order_status: String,
    pub scanned_bags: i64,
    pub total_bags: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloseCmRunByproductItem {
    pub kind: String,
    pub product_id: Option<i64>,
    pub product_name: String,
    pub warehouse_id: Option<i64>,
    pub quantity_kg: f64,
    #[serde(default = "default_true")]
    pub belongs_to_mill: bool,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloseCmRunRequest {
    #[serde(default)]
    pub byproducts: Vec<CloseCmRunByproductItem>,
    pub remarks: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CmRunOrder {
    pub id: i64,
    pub run_id: i64,
    pub order_id: i64,
    pub order_no: String,
    pub customer_name: String,
    pub rice_variety: String,
    pub paddy_bags: i64,
    pub paddy_weight_kg: Option<f64>,
    pub scanned_bags: i64,
    pub milled_rice_kg: f64,
    pub milled_rice_bags: Option<i64>,
    pub order_status: String,
    pub completed_at: Option<String>,
    pub completed_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CmByproduct {
    pub id: i64,
    pub run_id: i64,
    pub kind: String,
    pub product_id: Option<i64>,
    pub product_name: String,
    pub warehouse_id: Option<i64>,
    pub warehouse_name: String,
    pub quantity_kg: f64,
    pub belongs_to_mill: bool,
    pub note: String,
    pub created_by: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CmRun {
    pub id: i64,
    pub run_no: String,
    pub status: String,
    pub started_at: String,
    pub completed_at: Option<String>,
    pub total_orders: i64,
    pub total_paddy_bags: i64,
    pub weighed_paddy_kg: f64,
    pub total_milled_rice_kg: f64,
    pub total_milled_rice_bags: i64,
    pub total_byproducts_kg: f64,
    pub milled_rice_yield_percent: Option<f64>,
    pub remarks: String,
    pub void_reason: Option<String>,
    pub voided_by: Option<String>,
    pub voided_at: Option<String>,
    pub created_by: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub orders: Vec<CmRunOrder>,
    #[serde(default)]
    pub byproducts: Vec<CmByproduct>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordCmPickupRequest {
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CmReportDailyRow {
    pub date: String,
    pub order_count: i64,
    pub total_paddy_bags: i64,
    pub total_milled_rice_kg: f64,
    pub total_service_fee: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CmReportByproductRow {
    pub kind: String,
    pub total_kg: f64,
    pub mill_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CmReportSummary {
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
// Internal Helpers
// ---------------------------------------------------------------------------

fn normalize_phone(raw: &str) -> String {
    raw.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn generate_public_token() -> String {
    let mut bytes = [0u8; 24];
    OsRng.fill_bytes(&mut bytes);
    let mut out = String::with_capacity(48);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn active_station_code(conn: &Connection) -> Option<String> {
    conn.query_row(
        "SELECT mode, station_code FROM device_config WHERE id = 1",
        [],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    )
    .ok()
    .and_then(|(mode, st)| {
        let trimmed = st.trim().to_uppercase();
        if mode == "online" && !trimmed.is_empty() {
            Some(trimmed)
        } else {
            None
        }
    })
}

fn get_rounding_mode(conn: &Connection) -> RoundingMode {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'rounding_mode'",
            [],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    RoundingMode::from_str(raw.as_deref().unwrap_or("two_decimals"))
}

fn resolve_custody_warehouse(conn: &Connection, requested_id: Option<i64>) -> AppResult<(i64, String)> {
    if let Some(wh_id) = requested_id {
        let row: Option<(i64, String, String)> = conn
            .query_row(
                "SELECT id, name, COALESCE(warehouse_kind, 'mill') FROM warehouses WHERE id = ?1",
                params![wh_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((id, name, kind)) = row else {
            return Err(AppError::NotFound("ไม่พบคลังรับฝากสีข้าวที่เลือก".into()));
        };
        if kind != "custody" {
            return Err(AppError::Validation(
                "โกดังที่เลือกต้องเป็นคลังรับฝากสีข้าว (warehouse_kind = custody)".into(),
            ));
        }
        return Ok((id, name));
    }

    if let Some((id, name)) = conn
        .query_row(
            "SELECT id, name FROM warehouses
             WHERE COALESCE(warehouse_kind, 'mill') = 'custody' AND is_active = 1
             ORDER BY id ASC LIMIT 1",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?
    {
        return Ok((id, name));
    }

    let now = Local::now().to_rfc3339();
    conn.execute(
        "INSERT INTO warehouses (code, name, location, capacity_tons, warehouse_kind, is_active, created_at)
         VALUES ('CUSTODY', 'คลังรับฝากสีข้าว', 'จุดรับฝากสีข้าว', 0, 'custody', 1, ?1)",
        params![now],
    )?;
    let id = conn.last_insert_rowid();
    outbox::enqueue_warehouse(conn, id, "insert")?;
    Ok((id, "คลังรับฝากสีข้าว".into()))
}

fn resolve_mill_warehouse(conn: &Connection, requested_id: Option<i64>) -> AppResult<(i64, String)> {
    if let Some(wh_id) = requested_id {
        let row: Option<(i64, String, String)> = conn
            .query_row(
                "SELECT id, name, COALESCE(warehouse_kind, 'mill') FROM warehouses WHERE id = ?1",
                params![wh_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((id, name, kind)) = row else {
            return Err(AppError::NotFound("ไม่พบโกดังโรงสีที่เลือก".into()));
        };
        if kind != "mill" {
            return Err(AppError::Validation(
                "ผลพลอยได้ของโรงสีต้องนำเข้าคลังโรงสี (warehouse_kind = mill)".into(),
            ));
        }
        return Ok((id, name));
    }

    conn.query_row(
        "SELECT id, name FROM warehouses
         WHERE COALESCE(warehouse_kind, 'mill') = 'mill' AND is_active = 1
         ORDER BY id ASC LIMIT 1",
        [],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
    )
    .map_err(|_| AppError::Validation("ไม่พบโกดังโรงสีสำหรับรับเข้าผลพลอยได้ กรุณาสร้างโกดังโรงสีก่อน".into()))
}

const ORDER_SELECT_SQL: &str = "
    id, order_no, queue_code, public_token, customer_id,
    customer_name_snapshot, customer_phone_snapshot, product_id, rice_variety_snapshot,
    custody_warehouse_id, custody_warehouse_name_snapshot,
    paddy_bags, paddy_weight_kg, milled_rice_kg, milled_rice_bags,
    yield_percent, picked_up_kg, picked_up_bags,
    fee_mode, fee_unit, fee_rate, service_fee,
    payment_status, payment_method, payment_reference, paid_at, paid_by,
    status, remarks, void_reason, voided_by, voided_at,
    created_by, created_at, COALESCE(updated_at, created_at)
";

fn map_order_row(r: &rusqlite::Row<'_>, bags: Vec<CmBag>, pickups: Vec<CmPickup>) -> rusqlite::Result<CmOrder> {
    let milled_rice_kg: f64 = r.get(13)?;
    let picked_up_kg: f64 = r.get(16)?;
    Ok(CmOrder {
        id: r.get(0)?,
        order_no: r.get(1)?,
        queue_code: r.get(2)?,
        public_token: r.get(3)?,
        customer_id: r.get(4)?,
        customer_name: r.get(5)?,
        customer_phone: r.get(6)?,
        product_id: r.get(7)?,
        rice_variety: r.get(8)?,
        custody_warehouse_id: r.get(9)?,
        custody_warehouse_name: r.get(10)?,
        paddy_bags: r.get(11)?,
        paddy_weight_kg: r.get(12)?,
        milled_rice_kg,
        milled_rice_bags: r.get(14)?,
        yield_percent: r.get(15)?,
        picked_up_kg,
        picked_up_bags: r.get(17)?,
        remaining_pickup_kg: round2((milled_rice_kg - picked_up_kg).max(0.0)),
        fee_mode: r.get(18)?,
        fee_unit: r.get(19)?,
        fee_rate: r.get(20)?,
        service_fee: r.get(21)?,
        payment_status: r.get(22)?,
        payment_method: r.get(23)?,
        payment_reference: r.get(24)?,
        paid_at: r.get(25)?,
        paid_by: r.get(26)?,
        status: r.get(27)?,
        remarks: r.get(28)?,
        void_reason: r.get(29)?,
        voided_by: r.get(30)?,
        voided_at: r.get(31)?,
        created_by: r.get(32)?,
        created_at: r.get(33)?,
        updated_at: r.get(34)?,
        bags,
        pickups,
    })
}

fn fetch_order_detail(conn: &Connection, order_id: i64) -> AppResult<CmOrder> {
    let mut bag_stmt = conn.prepare(
        "SELECT id, order_id, bag_index, bag_total, bag_tag_code, status,
                run_id, scanned_at, scanned_by, milled_at
         FROM custom_milling_bags WHERE order_id = ?1 ORDER BY bag_index ASC",
    )?;
    let bags = bag_stmt
        .query_map(params![order_id], |r| {
            Ok(CmBag {
                id: r.get(0)?,
                order_id: r.get(1)?,
                bag_index: r.get(2)?,
                bag_total: r.get(3)?,
                bag_tag_code: r.get(4)?,
                status: r.get(5)?,
                run_id: r.get(6)?,
                scanned_at: r.get(7)?,
                scanned_by: r.get(8)?,
                milled_at: r.get(9)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut pk_stmt = conn.prepare(
        "SELECT id, order_id, pickup_kg, pickup_bags, receiver_name, fee_paid,
                payment_method, payment_reference, note, created_by, created_at
         FROM custom_milling_pickups WHERE order_id = ?1 ORDER BY id ASC",
    )?;
    let pickups = pk_stmt
        .query_map(params![order_id], |r| {
            Ok(CmPickup {
                id: r.get(0)?,
                order_id: r.get(1)?,
                pickup_kg: r.get(2)?,
                pickup_bags: r.get(3)?,
                receiver_name: r.get(4)?,
                fee_paid: r.get(5)?,
                payment_method: r.get(6)?,
                payment_reference: r.get(7)?,
                note: r.get(8)?,
                created_by: r.get(9)?,
                created_at: r.get(10)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    conn.query_row(
        &format!("SELECT {ORDER_SELECT_SQL} FROM custom_milling_orders WHERE id = ?1"),
        params![order_id],
        |r| map_order_row(r, bags, pickups),
    )
    .map_err(|_| AppError::NotFound("ไม่พบใบฝากสีข้าวที่ต้องการ".into()))
}

fn fetch_run_detail(conn: &Connection, run_id: i64) -> AppResult<CmRun> {
    let mut ord_stmt = conn.prepare(
        "SELECT ro.id, ro.run_id, ro.order_id, o.order_no,
                o.customer_name_snapshot, o.rice_variety_snapshot,
                o.paddy_bags, o.paddy_weight_kg, ro.scanned_bags,
                ro.milled_rice_kg, ro.milled_rice_bags, o.status,
                ro.completed_at, ro.completed_by
         FROM custom_milling_run_orders ro
         JOIN custom_milling_orders o ON o.id = ro.order_id
         WHERE ro.run_id = ?1 ORDER BY ro.id ASC",
    )?;
    let orders = ord_stmt
        .query_map(params![run_id], |r| {
            Ok(CmRunOrder {
                id: r.get(0)?,
                run_id: r.get(1)?,
                order_id: r.get(2)?,
                order_no: r.get(3)?,
                customer_name: r.get(4)?,
                rice_variety: r.get(5)?,
                paddy_bags: r.get(6)?,
                paddy_weight_kg: r.get(7)?,
                scanned_bags: r.get(8)?,
                milled_rice_kg: r.get(9)?,
                milled_rice_bags: r.get(10)?,
                order_status: r.get(11)?,
                completed_at: r.get(12)?,
                completed_by: r.get(13)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut bp_stmt = conn.prepare(
        "SELECT id, run_id, kind, product_id, product_name_snapshot,
                warehouse_id, warehouse_name_snapshot, quantity_kg,
                belongs_to_mill, note, created_by, created_at
         FROM custom_milling_byproducts WHERE run_id = ?1 ORDER BY id ASC",
    )?;
    let byproducts = bp_stmt
        .query_map(params![run_id], |r| {
            Ok(CmByproduct {
                id: r.get(0)?,
                run_id: r.get(1)?,
                kind: r.get(2)?,
                product_id: r.get(3)?,
                product_name: r.get(4)?,
                warehouse_id: r.get(5)?,
                warehouse_name: r.get(6)?,
                quantity_kg: r.get(7)?,
                belongs_to_mill: r.get::<_, i64>(8)? != 0,
                note: r.get(9)?,
                created_by: r.get(10)?,
                created_at: r.get(11)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    conn.query_row(
        "SELECT id, run_no, status, started_at, completed_at,
                total_orders, total_paddy_bags, weighed_paddy_kg,
                total_milled_rice_kg, total_milled_rice_bags,
                total_byproducts_kg, milled_rice_yield_percent,
                remarks, void_reason, voided_by, voided_at,
                created_by, created_at, COALESCE(updated_at, created_at)
         FROM custom_milling_runs WHERE id = ?1",
        params![run_id],
        |r| {
            Ok(CmRun {
                id: r.get(0)?,
                run_no: r.get(1)?,
                status: r.get(2)?,
                started_at: r.get(3)?,
                completed_at: r.get(4)?,
                total_orders: r.get(5)?,
                total_paddy_bags: r.get(6)?,
                weighed_paddy_kg: r.get(7)?,
                total_milled_rice_kg: r.get(8)?,
                total_milled_rice_bags: r.get(9)?,
                total_byproducts_kg: r.get(10)?,
                milled_rice_yield_percent: r.get(11)?,
                remarks: r.get(12)?,
                void_reason: r.get(13)?,
                voided_by: r.get(14)?,
                voided_at: r.get(15)?,
                created_by: r.get(16)?,
                created_at: r.get(17)?,
                updated_at: r.get(18)?,
                orders,
                byproducts,
            })
        },
    )
    .map_err(|_| AppError::NotFound("ไม่พบรอบสีข้าวที่ต้องการ".into()))
}

fn reverse_stock_for_reference(
    conn: &Connection,
    reference_no: &str,
    note: &str,
    username: &str,
) -> AppResult<()> {
    let mut stmt = conn.prepare(
        "SELECT warehouse_id, MAX(warehouse_name_snapshot), product_id,
                product_name_snapshot, product_category_snapshot,
                ROUND(SUM(quantity_kg), 3) AS net_kg
         FROM stock_movements
         WHERE reference_no = ?1
         GROUP BY warehouse_id, product_id, product_name_snapshot, product_category_snapshot
         HAVING ABS(SUM(quantity_kg)) > 0.0001",
    )?;
    let rows: Vec<(i64, String, Option<i64>, String, String, f64)> = stmt
        .query_map(params![reference_no], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    for (wh_id, wh_name, prod_id, prod_name, prod_cat, net_kg) in rows {
        record_stock_movement(
            conn,
            wh_id,
            &wh_name,
            prod_id,
            &prod_name,
            &prod_cat,
            "void_reversal",
            -round2(net_kg),
            reference_no,
            note,
            username,
        )?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Core SQLite Operations (reused by Tauri Commands & Unit Tests)
// ---------------------------------------------------------------------------

pub(crate) fn create_cm_order_tx(
    tx: &Connection,
    username: &str,
    user: &crate::security::auth::SessionUser,
    req: &CreateCmOrderRequest,
) -> AppResult<i64> {
    let customer_name = req.customer_name.trim().to_string();
    let customer_phone = req.customer_phone.trim().to_string();
    let rice_variety = req.rice_variety.trim().to_string();
    if customer_name.is_empty() {
        return Err(AppError::Validation("กรุณากรอกชื่อลูกค้า".into()));
    }
    if rice_variety.is_empty() {
        return Err(AppError::Validation("กรุณาระบุพันธุ์ข้าว".into()));
    }
    if req.paddy_bags == 0 {
        return Err(AppError::Validation("จำนวนถุงข้าวเปลือกต้องมากกว่า 0 ถุง".into()));
    }
    if let Some(w) = req.paddy_weight_kg {
        if !w.is_finite() || w < 0.0 {
            return Err(AppError::Validation("น้ำหนักข้าวเปลือกต้องเป็นตัวเลขที่ไม่ติดลบ".into()));
        }
    }

    let fee_mode = FeeMode::from_str(&req.fee_mode)?;
    let fee_unit = FeeUnit::from_str(&req.fee_unit)?;
    let rounding_mode = get_rounding_mode(tx);
    let fee_out = calculate_custom_milling_fee(&CustomMillingFeeInput {
        fee_mode,
        fee_unit,
        fee_rate: req.fee_rate,
        basis_weight_kg: req.paddy_weight_kg.unwrap_or(0.0),
        bag_count: req.paddy_bags,
        rounding_mode,
    })?;

    let now = Local::now();
    let now_iso = now.to_rfc3339();
    let phone_norm = normalize_phone(&customer_phone);

    // Resolve or create customer
    let customer_id = if let Some(cid) = req.customer_id {
        let exists: Option<i64> = tx
            .query_row(
                "SELECT id FROM custom_milling_customers WHERE id = ?1",
                params![cid],
                |r| r.get(0),
            )
            .optional()?;
        exists.ok_or_else(|| AppError::NotFound("ไม่พบข้อมูลลูกค้าที่เลือก".into()))?
    } else {
        let existing: Option<i64> = if !phone_norm.is_empty() {
            tx.query_row(
                "SELECT id FROM custom_milling_customers WHERE phone_normalized = ?1 ORDER BY id DESC LIMIT 1",
                params![phone_norm],
                |r| r.get(0),
            )
            .optional()?
        } else {
            None
        };
        if let Some(cid) = existing {
            cid
        } else {
            tx.execute(
                "INSERT INTO custom_milling_customers (full_name, phone, phone_normalized, address, note, is_active, created_at)
                 VALUES (?1, ?2, ?3, ?4, '', 1, ?5)",
                params![customer_name, customer_phone, phone_norm, req.customer_address.trim(), now_iso],
            )?;
            let cid = tx.last_insert_rowid();
            outbox::enqueue_cm_customer(tx, cid, "insert")?;
            cid
        }
    };

    let (custody_wh_id, custody_wh_name) = resolve_custody_warehouse(tx, req.custody_warehouse_id)?;

    let buddhist_ym = format!("{:04}{:02}", now.year() + 543, now.month());
    let today_str = now.format("%Y-%m-%d").to_string();
    let station = active_station_code(tx);

    let (order_no, queue_code) = if let Some(ref st) = station {
        let count: i64 = tx.query_row(
            "SELECT COUNT(*) FROM custom_milling_orders WHERE order_no LIKE ?1",
            params![format!("CM-{st}-{buddhist_ym}-%")],
            |r| r.get(0),
        )?;
        let today_cnt: i64 = tx.query_row(
            "SELECT COUNT(*) FROM custom_milling_orders
             WHERE substr(created_at, 1, 10) = ?1 AND queue_code LIKE ?2",
            params![today_str, format!("{st}-Q%")],
            |r| r.get(0),
        )?;
        (
            format_custom_milling_order_no("CM", Some(st), &buddhist_ym, (count as u32) + 1)?,
            format!("{st}-Q{:03}", today_cnt + 1),
        )
    } else {
        let count: i64 = tx.query_row(
            "SELECT COUNT(*) FROM custom_milling_orders WHERE order_no LIKE ?1",
            params![format!("CM-{buddhist_ym}-%")],
            |r| r.get(0),
        )?;
        let today_cnt: i64 = tx.query_row(
            "SELECT COUNT(*) FROM custom_milling_orders WHERE substr(created_at, 1, 10) = ?1",
            params![today_str],
            |r| r.get(0),
        )?;
        (
            format_custom_milling_order_no("CM", None, &buddhist_ym, (count as u32) + 1)?,
            format!("Q{:03}", today_cnt + 1),
        )
    };

    let public_token = generate_public_token();
    let payment_status = if fee_mode == FeeMode::ByproductExchange {
        "waived"
    } else {
        "unpaid"
    };
    let normalized_paddy = req.paddy_weight_kg.filter(|w| *w > 0.0).map(round2);

    tx.execute(
        "INSERT INTO custom_milling_orders (
            order_no, queue_code, public_token, customer_id,
            customer_name_snapshot, customer_phone_snapshot,
            product_id, rice_variety_snapshot,
            custody_warehouse_id, custody_warehouse_name_snapshot,
            paddy_bags, paddy_weight_kg,
            fee_mode, fee_unit, fee_rate, service_fee, payment_status,
            status, remarks, created_by, created_at
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
            ?11, ?12, ?13, ?14, ?15, ?16, ?17, 'queued', ?18, ?19, ?20
         )",
        params![
            order_no,
            queue_code,
            public_token,
            customer_id,
            customer_name,
            customer_phone,
            req.product_id,
            rice_variety,
            custody_wh_id,
            custody_wh_name,
            req.paddy_bags as i64,
            normalized_paddy,
            fee_mode.as_str(),
            fee_unit.as_str(),
            req.fee_rate,
            fee_out.service_fee,
            payment_status,
            req.remarks.trim(),
            username,
            now_iso
        ],
    )?;
    let order_id = tx.last_insert_rowid();
    outbox::enqueue_cm_order(tx, order_id, "insert")?;

    for idx in 1..=req.paddy_bags {
        let tag_code = format_bag_tag_code(&order_no, idx, req.paddy_bags)?;
        tx.execute(
            "INSERT INTO custom_milling_bags (
                order_id, bag_index, bag_total, bag_tag_code, status, created_at
             ) VALUES (?1, ?2, ?3, ?4, 'waiting', ?5)",
            params![order_id, idx as i64, req.paddy_bags as i64, tag_code, now_iso],
        )?;
        let bag_id = tx.last_insert_rowid();
        outbox::enqueue_cm_bag(tx, bag_id, "insert")?;
    }

    if let Some(paddy_kg) = normalized_paddy {
        record_stock_movement(
            tx,
            custody_wh_id,
            &custody_wh_name,
            req.product_id,
            &rice_variety,
            "paddy",
            "in",
            paddy_kg,
            &order_no,
            "รับฝากสีข้าว (ข้าวเปลือกฝากสี)",
            username,
        )?;
    }

    write_audit_log(
        tx,
        user,
        "CREATE_CM_ORDER",
        "custom_milling_order",
        &order_id.to_string(),
        None,
        Some(order_no),
    )?;
    Ok(order_id)
}

pub(crate) fn create_cm_run_tx(
    tx: &Connection,
    username: &str,
    user: &crate::security::auth::SessionUser,
    remarks: &str,
) -> AppResult<i64> {
    let now = Local::now();
    let now_iso = now.to_rfc3339();
    let buddhist_ym = format!("{:04}{:02}", now.year() + 543, now.month());
    let station = active_station_code(tx);

    let run_no = if let Some(ref st) = station {
        let count: i64 = tx.query_row(
            "SELECT COUNT(*) FROM custom_milling_runs WHERE run_no LIKE ?1",
            params![format!("CMR-{st}-{buddhist_ym}-%")],
            |r| r.get(0),
        )?;
        format_custom_milling_order_no("CMR", Some(st), &buddhist_ym, (count as u32) + 1)?
    } else {
        let count: i64 = tx.query_row(
            "SELECT COUNT(*) FROM custom_milling_runs WHERE run_no LIKE ?1",
            params![format!("CMR-{buddhist_ym}-%")],
            |r| r.get(0),
        )?;
        format_custom_milling_order_no("CMR", None, &buddhist_ym, (count as u32) + 1)?
    };

    tx.execute(
        "INSERT INTO custom_milling_runs (run_no, status, started_at, remarks, created_by, created_at)
         VALUES (?1, 'open', ?2, ?3, ?4, ?2)",
        params![run_no, now_iso, remarks.trim(), username],
    )?;
    let run_id = tx.last_insert_rowid();
    outbox::enqueue_cm_run(tx, run_id, "insert")?;
    write_audit_log(
        tx,
        user,
        "CREATE_CM_RUN",
        "custom_milling_run",
        &run_id.to_string(),
        None,
        Some(run_no),
    )?;
    Ok(run_id)
}

pub(crate) fn scan_cm_bag_tx(
    tx: &Connection,
    username: &str,
    user: &crate::security::auth::SessionUser,
    run_id: i64,
    code: &str,
) -> AppResult<ScanCmBagResponse> {
    let parsed = parse_custom_milling_qr(code)?;
    let bag_tag_code = match parsed {
        ParsedCustomMillingQr::BagTag { bag_tag_code, .. } => bag_tag_code,
        _ => {
            return Err(AppError::Validation(
                "กรุณาสแกน Tag ถุงข้าว (รูปแบบ CMBAG:... หรือ CM-...-01/05)".into(),
            ))
        }
    };

    let run_status: String = tx
        .query_row(
            "SELECT status FROM custom_milling_runs WHERE id = ?1",
            params![run_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::NotFound("ไม่พบรอบสีข้าว".into()))?;
    if CustomMillingRunStatus::from_str(&run_status)? != CustomMillingRunStatus::Open {
        return Err(AppError::Validation("รอบสีข้าวนี้ไม่ได้อยู่ในสถานะเปิดใช้งาน".into()));
    }

    let (bag_id, order_id, bag_index, bag_total, bag_status_raw): (i64, i64, i64, i64, String) = tx
        .query_row(
            "SELECT id, order_id, bag_index, bag_total, status
             FROM custom_milling_bags WHERE bag_tag_code = ?1",
            params![bag_tag_code],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .map_err(|_| AppError::NotFound(format!("ไม่พบถุงข้าวรหัส {bag_tag_code}")))?;

    let cur_bag_status = CustomMillingBagStatus::from_str(&bag_status_raw)?;
    validate_bag_transition(cur_bag_status, CustomMillingBagStatus::Scanned)?;

    let (order_no, order_status_raw, product_id, rice_variety, custody_wh_id, custody_wh_name, paddy_weight_kg): (
        String,
        String,
        Option<i64>,
        String,
        Option<i64>,
        String,
        Option<f64>,
    ) = tx.query_row(
        "SELECT order_no, status, product_id, rice_variety_snapshot,
                custody_warehouse_id, custody_warehouse_name_snapshot, paddy_weight_kg
         FROM custom_milling_orders WHERE id = ?1",
        params![order_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
    )?;

    let mut order_status = CustomMillingOrderStatus::from_str(&order_status_raw)?;
    let now_iso = Local::now().to_rfc3339();

    tx.execute(
        "UPDATE custom_milling_bags
         SET status = 'scanned', run_id = ?1, scanned_at = ?2, scanned_by = ?3
         WHERE id = ?4",
        params![run_id, now_iso, username, bag_id],
    )?;
    outbox::enqueue_cm_bag(tx, bag_id, "update")?;

    let scanned_bags: i64 = tx.query_row(
        "SELECT COUNT(*) FROM custom_milling_bags WHERE order_id = ?1 AND status IN ('scanned', 'milled')",
        params![order_id],
        |r| r.get(0),
    )?;

    let existing_ro: Option<i64> = tx
        .query_row(
            "SELECT id FROM custom_milling_run_orders WHERE run_id = ?1 AND order_id = ?2",
            params![run_id, order_id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(ro_id) = existing_ro {
        tx.execute(
            "UPDATE custom_milling_run_orders SET scanned_bags = ?1 WHERE id = ?2",
            params![scanned_bags, ro_id],
        )?;
        outbox::enqueue_cm_run_order(tx, ro_id, "update")?;
    } else {
        tx.execute(
            "INSERT INTO custom_milling_run_orders (run_id, order_id, scanned_bags, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![run_id, order_id, scanned_bags, now_iso],
        )?;
        let ro_id = tx.last_insert_rowid();
        outbox::enqueue_cm_run_order(tx, ro_id, "insert")?;
    }

    if order_status == CustomMillingOrderStatus::Queued {
        validate_order_transition(order_status, CustomMillingOrderStatus::Milling)?;
        order_status = CustomMillingOrderStatus::Milling;
        tx.execute(
            "UPDATE custom_milling_orders SET status = 'milling' WHERE id = ?1",
            params![order_id],
        )?;
        outbox::enqueue_cm_order(tx, order_id, "update")?;

        if let (Some(wh_id), Some(paddy_kg)) = (custody_wh_id, paddy_weight_kg.filter(|w| *w > 0.0)) {
            record_stock_movement(
                tx,
                wh_id,
                &custody_wh_name,
                product_id,
                &rice_variety,
                "paddy",
                "out",
                -round2(paddy_kg),
                &order_no,
                "เบิกข้าวเปลือกฝากสีเข้าเครื่องสี",
                username,
            )?;
        }
    } else if order_status != CustomMillingOrderStatus::Milling {
        return Err(AppError::Validation(format!(
            "ใบฝากสี {order_no} อยู่ในสถานะ '{}' ไม่สามารถสแกนถุงเข้าเครื่องสีได้",
            order_status.as_str()
        )));
    }

    write_audit_log(
        tx,
        user,
        "SCAN_CM_BAG",
        "custom_milling_bag",
        &bag_id.to_string(),
        None,
        Some(bag_tag_code.clone()),
    )?;

    Ok(ScanCmBagResponse {
        bag: CmBag {
            id: bag_id,
            order_id,
            bag_index,
            bag_total,
            bag_tag_code,
            status: "scanned".into(),
            run_id: Some(run_id),
            scanned_at: Some(now_iso),
            scanned_by: Some(username.to_string()),
            milled_at: None,
        },
        order_id,
        order_no,
        order_status: order_status.as_str().into(),
        scanned_bags,
        total_bags: bag_total,
    })
}

pub(crate) fn complete_cm_run_order_tx(
    tx: &Connection,
    username: &str,
    user: &crate::security::auth::SessionUser,
    run_id: i64,
    order_id: i64,
    milled_rice_kg: f64,
    milled_rice_bags: Option<u32>,
) -> AppResult<()> {
    if !milled_rice_kg.is_finite() || milled_rice_kg <= 0.0 {
        return Err(AppError::Validation("น้ำหนักข้าวสารที่ได้ต้องมากกว่า 0 กก.".into()));
    }

    let run_status: String = tx
        .query_row(
            "SELECT status FROM custom_milling_runs WHERE id = ?1",
            params![run_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::NotFound("ไม่พบรอบสีข้าว".into()))?;
    if CustomMillingRunStatus::from_str(&run_status)? != CustomMillingRunStatus::Open {
        return Err(AppError::Validation("รอบสีข้าวนี้ปิดไปแล้ว".into()));
    }

    let ro_id: i64 = tx
        .query_row(
            "SELECT id FROM custom_milling_run_orders WHERE run_id = ?1 AND order_id = ?2",
            params![run_id, order_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::Validation("ใบฝากสีนี้ยังไม่ได้ถูกสแกนเข้าในรอบสีนี้".into()))?;

    let (order_no, status_raw, paddy_bags, paddy_weight_kg, fee_mode_raw, fee_unit_raw, fee_rate, custody_wh_id, custody_wh_name, rice_variety): (
        String, String, i64, Option<f64>, String, String, f64, Option<i64>, String, String,
    ) = tx.query_row(
        "SELECT order_no, status, paddy_bags, paddy_weight_kg, fee_mode, fee_unit, fee_rate,
                custody_warehouse_id, custody_warehouse_name_snapshot, rice_variety_snapshot
         FROM custom_milling_orders WHERE id = ?1",
        params![order_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?)),
    )?;

    validate_order_transition(
        CustomMillingOrderStatus::from_str(&status_raw)?,
        CustomMillingOrderStatus::Ready,
    )?;

    let summary = calculate_custom_milling_order_summary(&CustomMillingOrderSummaryInput {
        paddy_weight_kg,
        paddy_bags: paddy_bags as u32,
        milled_rice_kg,
        milled_rice_bags,
        picked_up_kg: 0.0,
        picked_up_bags: 0,
        fee_input: CustomMillingFeeInput {
            fee_mode: FeeMode::from_str(&fee_mode_raw)?,
            fee_unit: FeeUnit::from_str(&fee_unit_raw)?,
            fee_rate,
            basis_weight_kg: paddy_weight_kg.unwrap_or(milled_rice_kg),
            bag_count: paddy_bags as u32,
            rounding_mode: get_rounding_mode(tx),
        },
    })?;

    let now_iso = Local::now().to_rfc3339();
    let scanned_bag_ids: Vec<i64> = {
        let mut s = tx.prepare(
            "SELECT id FROM custom_milling_bags WHERE order_id = ?1 AND status = 'scanned'",
        )?;
        let rows = s.query_map(params![order_id], |r| r.get(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    for bid in scanned_bag_ids {
        tx.execute(
            "UPDATE custom_milling_bags SET status = 'milled', milled_at = ?1 WHERE id = ?2",
            params![now_iso, bid],
        )?;
        outbox::enqueue_cm_bag(tx, bid, "update")?;
    }

    tx.execute(
        "UPDATE custom_milling_run_orders
         SET milled_rice_kg = ?1, milled_rice_bags = ?2, completed_at = ?3, completed_by = ?4
         WHERE id = ?5",
        params![
            summary.milled_rice_kg,
            milled_rice_bags.map(|b| b as i64),
            now_iso,
            username,
            ro_id
        ],
    )?;
    outbox::enqueue_cm_run_order(tx, ro_id, "update")?;

    tx.execute(
        "UPDATE custom_milling_orders
         SET status = 'ready', milled_rice_kg = ?1, milled_rice_bags = ?2,
             yield_percent = ?3, service_fee = ?4
         WHERE id = ?5",
        params![
            summary.milled_rice_kg,
            milled_rice_bags.map(|b| b as i64),
            summary.yield_percent,
            summary.service_fee,
            order_id
        ],
    )?;
    outbox::enqueue_cm_order(tx, order_id, "update")?;

    if let Some(wh_id) = custody_wh_id {
        record_stock_movement(
            tx,
            wh_id,
            &custody_wh_name,
            None,
            &format!("ข้าวสาร ({rice_variety})"),
            "milled_rice",
            "in",
            summary.milled_rice_kg,
            &order_no,
            "ข้าวสารฝากสีพร้อมรับคืน",
            username,
        )?;
    }

    write_audit_log(
        tx,
        user,
        "COMPLETE_CM_ORDER",
        "custom_milling_order",
        &order_id.to_string(),
        None,
        Some(format!("milled_rice_kg={}", summary.milled_rice_kg)),
    )?;
    Ok(())
}

pub(crate) fn close_cm_run_tx(
    tx: &Connection,
    username: &str,
    user: &crate::security::auth::SessionUser,
    run_id: i64,
    req: &CloseCmRunRequest,
) -> AppResult<()> {
    let (run_no, status_raw, cur_remarks): (String, String, String) = tx
        .query_row(
            "SELECT run_no, status, remarks FROM custom_milling_runs WHERE id = ?1",
            params![run_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| AppError::NotFound("ไม่พบรอบสีข้าว".into()))?;

    validate_run_transition(
        CustomMillingRunStatus::from_str(&status_raw)?,
        CustomMillingRunStatus::Completed,
    )?;

    let ro_rows: Vec<(String, String, i64, Option<f64>, f64, i64)> = {
        let mut s = tx.prepare(
            "SELECT o.order_no, o.status, o.paddy_bags, o.paddy_weight_kg,
                    ro.milled_rice_kg, COALESCE(ro.milled_rice_bags, 0)
             FROM custom_milling_run_orders ro
             JOIN custom_milling_orders o ON o.id = ro.order_id
             WHERE ro.run_id = ?1",
        )?;
        let rows = s.query_map(params![run_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let linked_mill_batches_total: i64 = tx.query_row(
        "SELECT COUNT(*) FROM milling_batches WHERE run_id = ?1 AND status <> 'voided'",
        params![run_id],
        |r| r.get(0),
    )?;
    let linked_mill_batches_open: i64 = tx.query_row(
        "SELECT COUNT(*) FROM milling_batches WHERE run_id = ?1 AND status = 'in_progress'",
        params![run_id],
        |r| r.get(0),
    )?;
    if linked_mill_batches_open > 0 {
        return Err(AppError::Validation(format!(
            "ยังมีรอบเบิกสต๊อกโรงสีที่กำลังสีอยู่ {linked_mill_batches_open} รายการ กรุณาบันทึกผลสีก่อนปิดรอบ"
        )));
    }
    if ro_rows.is_empty() && linked_mill_batches_total == 0 {
        return Err(AppError::Validation(
            "ไม่สามารถปิดรอบสีที่ยังไม่มีใบฝากข้าวหรือการเบิกสต๊อกโรงสีได้".into(),
        ));
    }

    let mut order_inputs = Vec::with_capacity(ro_rows.len());
    for (ono, st, bags, paddy_kg, milled_kg, milled_bags) in ro_rows {
        if st == "milling" || st == "queued" {
            return Err(AppError::Validation(format!(
                "ใบฝากสี {ono} ยังไม่ได้บันทึกจำนวนข้าวสาร กรุณาปิดใบฝากก่อนปิดรอบ"
            )));
        }
        order_inputs.push(CustomMillingRunOrderOutputInput {
            paddy_bags: bags as u32,
            paddy_weight_kg: paddy_kg,
            milled_rice_kg: milled_kg,
            milled_rice_bags: milled_bags.max(0) as u32,
        });
    }

    let mut bp_inputs = Vec::with_capacity(req.byproducts.len());
    for bp in &req.byproducts {
        let kind = ByproductKind::from_str(&bp.kind)?;
        if !bp.quantity_kg.is_finite() || bp.quantity_kg <= 0.0 {
            return Err(AppError::Validation("น้ำหนักผลพลอยได้ทุกรายการต้องมากกว่า 0 กก.".into()));
        }
        bp_inputs.push(CustomMillingRunByproductInput {
            kind,
            quantity_kg: bp.quantity_kg,
            belongs_to_mill: bp.belongs_to_mill,
        });
    }

    let summary = calculate_custom_milling_run_summary(&order_inputs, &bp_inputs)?;
    let now_iso = Local::now().to_rfc3339();

    for bp in &req.byproducts {
        let kind = ByproductKind::from_str(&bp.kind)?;
        let bp_name = bp.product_name.trim();
        if bp_name.is_empty() {
            return Err(AppError::Validation("กรุณาระบุชื่อผลพลอยได้".into()));
        }
        let (wh_id_opt, wh_name) = if bp.belongs_to_mill {
            let (id, name) = resolve_mill_warehouse(tx, bp.warehouse_id)?;
            (Some(id), name)
        } else {
            (None, String::new())
        };

        tx.execute(
            "INSERT INTO custom_milling_byproducts (
                run_id, kind, product_id, product_name_snapshot,
                warehouse_id, warehouse_name_snapshot, quantity_kg,
                belongs_to_mill, note, created_by, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                run_id,
                kind.as_str(),
                bp.product_id,
                bp_name,
                wh_id_opt,
                wh_name,
                round2(bp.quantity_kg),
                if bp.belongs_to_mill { 1 } else { 0 },
                bp.note.trim(),
                username,
                now_iso
            ],
        )?;
        let bp_id = tx.last_insert_rowid();
        outbox::enqueue_cm_byproduct(tx, bp_id)?;

        if let Some(wh_id) = wh_id_opt {
            let cat = match kind {
                ByproductKind::FineBran | ByproductKind::CoarseBran => "bran",
                ByproductKind::BrokenRice => "broken_rice",
                ByproductKind::Husk => "husk",
                ByproductKind::Other => "other",
            };
            record_stock_movement(
                tx,
                wh_id,
                &wh_name,
                bp.product_id,
                bp_name,
                cat,
                "in",
                round2(bp.quantity_kg),
                &run_no,
                "ผลพลอยได้จากการรับฝากสีข้าว (สต๊อกโรงสี)",
                username,
            )?;
        }
    }

    let final_remarks = req
        .remarks
        .as_deref()
        .map(str::trim)
        .unwrap_or(&cur_remarks);
    tx.execute(
        "UPDATE custom_milling_runs
         SET status = 'completed', completed_at = ?1, total_orders = ?2,
             total_paddy_bags = ?3, weighed_paddy_kg = ?4,
             total_milled_rice_kg = ?5, total_milled_rice_bags = ?6,
             total_byproducts_kg = ?7, milled_rice_yield_percent = ?8,
             remarks = ?9
         WHERE id = ?10",
        params![
            now_iso,
            summary.order_count as i64,
            summary.total_paddy_bags as i64,
            summary.weighed_paddy_kg,
            summary.total_milled_rice_kg,
            summary.total_milled_rice_bags as i64,
            summary.total_byproducts_kg,
            summary.milled_rice_yield_percent,
            final_remarks,
            run_id
        ],
    )?;
    outbox::enqueue_cm_run(tx, run_id, "update")?;
    write_audit_log(
        tx,
        user,
        "CLOSE_CM_RUN",
        "custom_milling_run",
        &run_id.to_string(),
        None,
        Some(run_no),
    )?;
    Ok(())
}

pub(crate) fn record_cm_pickup_tx(
    tx: &Connection,
    username: &str,
    user: &crate::security::auth::SessionUser,
    order_id: i64,
    req: &RecordCmPickupRequest,
) -> AppResult<()> {
    if !req.pickup_kg.is_finite() || req.pickup_kg < 0.0 {
        return Err(AppError::Validation("น้ำหนักข้าวสารที่รับคืนต้องเป็นตัวเลขที่ไม่ติดลบ".into()));
    }
    if req.pickup_kg <= 0.0 && req.pickup_bags == 0 {
        return Err(AppError::Validation("กรุณาระบุน้ำหนักหรือจำนวนถุงข้าวสารที่รับคืน".into()));
    }

    let (order_no, status_raw, paddy_bags, paddy_weight_kg, milled_rice_kg, milled_rice_bags, prev_picked_kg, prev_picked_bags, fee_mode_raw, fee_unit_raw, fee_rate, service_fee, mut payment_status, mut payment_method, mut payment_reference, custody_wh_id, custody_wh_name, rice_variety): (
        String, String, i64, Option<f64>, f64, Option<i64>, f64, i64, String, String, f64, f64, String, String, String, Option<i64>, String, String,
    ) = tx
        .query_row(
            "SELECT order_no, status, paddy_bags, paddy_weight_kg, milled_rice_kg, milled_rice_bags,
                    picked_up_kg, picked_up_bags, fee_mode, fee_unit, fee_rate, service_fee,
                    payment_status, payment_method, payment_reference,
                    custody_warehouse_id, custody_warehouse_name_snapshot, rice_variety_snapshot
             FROM custom_milling_orders WHERE id = ?1",
            params![order_id],
            |r| {
                Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?,
                    r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?,
                    r.get(12)?, r.get(13)?, r.get(14)?, r.get(15)?, r.get(16)?, r.get(17)?,
                ))
            },
        )
        .map_err(|_| AppError::NotFound("ไม่พบใบฝากสีข้าว".into()))?;

    let cur_status = CustomMillingOrderStatus::from_str(&status_raw)?;
    let new_picked_kg = round2(prev_picked_kg + req.pickup_kg);
    let new_picked_bags = (prev_picked_bags.max(0) as u32).saturating_add(req.pickup_bags);
    let fee_mode = FeeMode::from_str(&fee_mode_raw)?;

    let summary = calculate_custom_milling_order_summary(&CustomMillingOrderSummaryInput {
        paddy_weight_kg,
        paddy_bags: paddy_bags as u32,
        milled_rice_kg,
        milled_rice_bags: milled_rice_bags.map(|b| b.max(0) as u32),
        picked_up_kg: new_picked_kg,
        picked_up_bags: new_picked_bags,
        fee_input: CustomMillingFeeInput {
            fee_mode,
            fee_unit: FeeUnit::from_str(&fee_unit_raw)?,
            fee_rate,
            basis_weight_kg: paddy_weight_kg.unwrap_or(milled_rice_kg),
            bag_count: paddy_bags as u32,
            rounding_mode: get_rounding_mode(tx),
        },
    })?;

    let next_status = if summary.is_fully_picked_up {
        CustomMillingOrderStatus::PickedUp
    } else {
        CustomMillingOrderStatus::PartialPickup
    };
    validate_order_transition(cur_status, next_status)?;

    let now_iso = Local::now().to_rfc3339();
    let mut fee_paid_now = 0.0;
    let mut mark_paid_now = false;
    if req.pay_fee && fee_mode == FeeMode::Paid && payment_status == "unpaid" {
        validate_payment_method(&req.payment_method)?;
        payment_status = "paid".into();
        payment_method = req.payment_method.clone();
        payment_reference = req.payment_reference.trim().into();
        fee_paid_now = service_fee;
        mark_paid_now = true;
    }

    tx.execute(
        "INSERT INTO custom_milling_pickups (
            order_id, pickup_kg, pickup_bags, receiver_name, fee_paid,
            payment_method, payment_reference, note, created_by, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            order_id,
            round2(req.pickup_kg),
            req.pickup_bags as i64,
            req.receiver_name.trim(),
            fee_paid_now,
            if mark_paid_now { payment_method.as_str() } else { "" },
            if mark_paid_now { payment_reference.as_str() } else { "" },
            req.note.trim(),
            username,
            now_iso
        ],
    )?;
    let pk_id = tx.last_insert_rowid();
    outbox::enqueue_cm_pickup(tx, pk_id)?;

    tx.execute(
        "UPDATE custom_milling_orders
         SET status = ?1, picked_up_kg = ?2, picked_up_bags = ?3,
             payment_status = ?4, payment_method = ?5, payment_reference = ?6,
             paid_at = CASE WHEN ?7 THEN ?8 ELSE paid_at END,
             paid_by = CASE WHEN ?7 THEN ?9 ELSE paid_by END
         WHERE id = ?10",
        params![
            next_status.as_str(),
            new_picked_kg,
            new_picked_bags as i64,
            payment_status,
            payment_method,
            payment_reference,
            if mark_paid_now { 1 } else { 0 },
            now_iso,
            username,
            order_id
        ],
    )?;
    outbox::enqueue_cm_order(tx, order_id, "update")?;

    if req.pickup_kg > 0.0 {
        if let Some(wh_id) = custody_wh_id {
            record_stock_movement(
                tx,
                wh_id,
                &custody_wh_name,
                None,
                &format!("ข้าวสาร ({rice_variety})"),
                "milled_rice",
                "out",
                -round2(req.pickup_kg),
                &order_no,
                "ส่งมอบข้าวสารคืนลูกค้า",
                username,
            )?;
        }
    }

    write_audit_log(
        tx,
        user,
        "PICKUP_CM_ORDER",
        "custom_milling_order",
        &order_id.to_string(),
        None,
        Some(format!("pickup_kg={}", round2(req.pickup_kg))),
    )?;
    Ok(())
}

pub(crate) fn void_cm_order_tx(
    tx: &Connection,
    username: &str,
    user: &crate::security::auth::SessionUser,
    order_id: i64,
    reason: &str,
) -> AppResult<()> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(AppError::Validation("กรุณาระบุเหตุผลการยกเลิกใบฝากสี".into()));
    }
    let (order_no, status_raw): (String, String) = tx
        .query_row(
            "SELECT order_no, status FROM custom_milling_orders WHERE id = ?1",
            params![order_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| AppError::NotFound("ไม่พบใบฝากสีข้าว".into()))?;
    let cur_status = CustomMillingOrderStatus::from_str(&status_raw)?;
    validate_order_transition(cur_status, CustomMillingOrderStatus::Voided)?;

    let now_iso = Local::now().to_rfc3339();
    let bag_ids: Vec<i64> = {
        let mut s = tx.prepare(
            "SELECT id FROM custom_milling_bags WHERE order_id = ?1 AND status <> 'voided'",
        )?;
        let rows = s.query_map(params![order_id], |r| r.get(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    for bid in bag_ids {
        tx.execute(
            "UPDATE custom_milling_bags SET status = 'voided' WHERE id = ?1",
            params![bid],
        )?;
        outbox::enqueue_cm_bag(tx, bid, "update")?;
    }

    tx.execute(
        "UPDATE custom_milling_orders
         SET status = 'voided', payment_status = 'voided',
             void_reason = ?1, voided_by = ?2, voided_at = ?3
         WHERE id = ?4",
        params![reason, username, now_iso, order_id],
    )?;
    outbox::enqueue_cm_order(tx, order_id, "update")?;

    reverse_stock_for_reference(tx, &order_no, &format!("ยกเลิกใบฝากสี ({reason})"), username)?;
    write_audit_log(
        tx,
        user,
        "VOID_CM_ORDER",
        "custom_milling_order",
        &order_id.to_string(),
        Some(status_raw),
        Some(format!("voided: {reason}")),
    )?;
    Ok(())
}

pub(crate) fn void_cm_run_tx(
    tx: &Connection,
    username: &str,
    user: &crate::security::auth::SessionUser,
    run_id: i64,
    reason: &str,
) -> AppResult<()> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(AppError::Validation("กรุณาระบุเหตุผลการยกเลิกรอบสีข้าว".into()));
    }
    let (run_no, status_raw): (String, String) = tx
        .query_row(
            "SELECT run_no, status FROM custom_milling_runs WHERE id = ?1",
            params![run_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| AppError::NotFound("ไม่พบรอบสีข้าว".into()))?;
    let cur_status = CustomMillingRunStatus::from_str(&status_raw)?;
    validate_run_transition(cur_status, CustomMillingRunStatus::Voided)?;

    // Block voiding if any customer order in this run has already been picked up
    let picked_up_count: i64 = tx.query_row(
        "SELECT COUNT(*)
         FROM custom_milling_run_orders ro
         JOIN custom_milling_orders o ON o.id = ro.order_id
         WHERE ro.run_id = ?1 AND o.status IN ('partial_pickup', 'picked_up')",
        params![run_id],
        |r| r.get(0),
    )?;
    if picked_up_count > 0 {
        return Err(AppError::Validation(format!(
            "ไม่สามารถยกเลิกรอบสีได้ เนื่องจากมีใบฝากลูกค้าในรอบนี้ที่รับข้าวคืนไปแล้ว {picked_up_count} ใบ"
        )));
    }

    // Atomically void any linked mill stock batches inside the same transaction
    let linked_batch_ids: Vec<i64> = {
        let mut s = tx.prepare(
            "SELECT id FROM milling_batches WHERE run_id = ?1 AND status <> 'voided'",
        )?;
        let rows = s.query_map(params![run_id], |r| r.get(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    for bid in linked_batch_ids {
        crate::commands::milling_cmd::void_milling_batch_inner(
            tx,
            user,
            bid,
            format!("ยกเลิกพร้อมรอบสีรวม {run_no}: {reason}"),
        )?;
        outbox::enqueue_milling_batch(tx, bid, "update")?;
    }

    // Restore scanned/milled bags & orders in this run back to queued/waiting
    let affected_bags: Vec<i64> = {
        let mut s = tx.prepare(
            "SELECT id FROM custom_milling_bags WHERE run_id = ?1 AND status IN ('scanned', 'milled')",
        )?;
        let rows = s.query_map(params![run_id], |r| r.get(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    for bag_id in affected_bags {
        tx.execute(
            "UPDATE custom_milling_bags
             SET status = 'waiting', run_id = NULL, scanned_at = NULL, scanned_by = NULL, milled_at = NULL
             WHERE id = ?1",
            params![bag_id],
        )?;
        outbox::enqueue_cm_bag(tx, bag_id, "update")?;
    }

    let affected_orders: Vec<(i64, String)> = {
        let mut s = tx.prepare(
            "SELECT o.id, o.order_no
             FROM custom_milling_run_orders ro
             JOIN custom_milling_orders o ON o.id = ro.order_id
             WHERE ro.run_id = ?1 AND o.status IN ('milling', 'ready')",
        )?;
        let rows = s.query_map(params![run_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    for (oid, ono) in affected_orders {
        tx.execute(
            "UPDATE custom_milling_orders
             SET status = 'queued', milled_rice_kg = 0, milled_rice_bags = NULL, yield_percent = NULL
             WHERE id = ?1",
            params![oid],
        )?;
        outbox::enqueue_cm_order(tx, oid, "update")?;
        // Reverse any milling out/in movements tied to this order, keeping original intake movement intact
        let movs: Vec<(i64, String, Option<i64>, String, String, f64)> = {
            let mut ms = tx.prepare(
                "SELECT warehouse_id, warehouse_name_snapshot, product_id,
                        product_name_snapshot, product_category_snapshot, quantity_kg
                 FROM stock_movements
                 WHERE reference_no = ?1
                   AND note IN ('เบิกข้าวเปลือกฝากสีเข้าเครื่องสี', 'ข้าวสารฝากสีพร้อมรับคืน')",
            )?;
            let rows = ms.query_map(params![ono], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        for (wh_id, wh_name, prod_id, prod_name, prod_cat, qty) in movs {
            if qty.abs() > 1e-6 {
                record_stock_movement(
                    tx,
                    wh_id,
                    &wh_name,
                    prod_id,
                    &prod_name,
                    &prod_cat,
                    "void_reversal",
                    -qty,
                    &ono,
                    &format!("คืนสถานะจากยกเลิกรอบสี {run_no} ({reason})"),
                    username,
                )?;
            }
        }
    }

    let now_iso = Local::now().to_rfc3339();
    tx.execute(
        "UPDATE custom_milling_runs
         SET status = 'voided', void_reason = ?1, voided_by = ?2, voided_at = ?3
         WHERE id = ?4",
        params![reason, username, now_iso, run_id],
    )?;
    outbox::enqueue_cm_run(tx, run_id, "update")?;

    reverse_stock_for_reference(tx, &run_no, &format!("ยกเลิกรอบสีข้าวฝากสี ({reason})"), username)?;
    write_audit_log(
        tx,
        user,
        "VOID_CM_RUN",
        "custom_milling_run",
        &run_id.to_string(),
        Some(status_raw),
        Some(format!("voided: {reason}")),
    )?;
    Ok(())
}

pub(crate) fn query_cm_reports(
    conn: &Connection,
    date_from: Option<&str>,
    date_to: Option<&str>,
) -> AppResult<CmReportSummary> {
    let df = date_from
        .filter(|s| !s.trim().is_empty())
        .map(parse_date_lower_bound)
        .transpose()?;
    let dt = date_to
        .filter(|s| !s.trim().is_empty())
        .map(parse_date_exclusive_upper_bound)
        .transpose()?;

    let (total_orders, completed_orders, voided_orders, total_paddy_bags, weighed_paddy_kg, total_milled_rice_kg, avg_yield_percent, total_service_fee, paid_service_fee, unpaid_service_fee): (
        i64, i64, i64, i64, f64, f64, Option<f64>, f64, f64, f64,
    ) = conn.query_row(
        "SELECT
            COALESCE(SUM(CASE WHEN status <> 'voided' THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN status IN ('ready', 'partial_pickup', 'picked_up') THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN status = 'voided' THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN status <> 'voided' THEN paddy_bags ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN status <> 'voided' THEN COALESCE(paddy_weight_kg, 0) ELSE 0 END), 0.0),
            COALESCE(SUM(CASE WHEN status <> 'voided' THEN milled_rice_kg ELSE 0.0 END), 0.0),
            AVG(CASE WHEN status <> 'voided' AND yield_percent IS NOT NULL THEN yield_percent END),
            COALESCE(SUM(CASE WHEN status <> 'voided' THEN service_fee ELSE 0.0 END), 0.0),
            COALESCE(SUM(CASE WHEN status <> 'voided' AND payment_status = 'paid' THEN service_fee ELSE 0.0 END), 0.0),
            COALESCE(SUM(CASE WHEN status <> 'voided' AND payment_status = 'unpaid' THEN service_fee ELSE 0.0 END), 0.0)
         FROM custom_milling_orders
         WHERE (?1 IS NULL OR substr(created_at, 1, 10) >= ?1)
           AND (?2 IS NULL OR substr(created_at, 1, 10) < ?2)",
        params![df, dt],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?)),
    )?;

    let (queued_count, milling_count, ready_for_pickup_count, partial_pickup_count, pending_pickup_rice_kg): (
        i64, i64, i64, i64, f64,
    ) = conn.query_row(
        "SELECT
            COALESCE(SUM(CASE WHEN status = 'queued' THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN status = 'milling' THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN status = 'ready' THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN status = 'partial_pickup' THEN 1 ELSE 0 END), 0),
            COALESCE(SUM(CASE WHEN status IN ('ready', 'partial_pickup') THEN MAX(milled_rice_kg - picked_up_kg, 0) ELSE 0.0 END), 0.0)
         FROM custom_milling_orders",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;

    let mut bp_stmt = conn.prepare(
        "SELECT bp.kind,
                COALESCE(SUM(bp.quantity_kg), 0.0),
                COALESCE(SUM(CASE WHEN bp.belongs_to_mill = 1 THEN bp.quantity_kg ELSE 0.0 END), 0.0)
         FROM custom_milling_byproducts bp
         JOIN custom_milling_runs r ON r.id = bp.run_id
         WHERE r.status <> 'voided'
           AND (?1 IS NULL OR substr(bp.created_at, 1, 10) >= ?1)
           AND (?2 IS NULL OR substr(bp.created_at, 1, 10) < ?2)
         GROUP BY bp.kind
         ORDER BY 2 DESC",
    )?;
    let mut total_byproducts_kg = 0.0;
    let mut mill_byproducts_kg = 0.0;
    let by_byproduct_kind: Vec<CmReportByproductRow> = bp_stmt
        .query_map(params![df, dt], |r| {
            let t: f64 = r.get(1)?;
            let m: f64 = r.get(2)?;
            Ok(CmReportByproductRow {
                kind: r.get(0)?,
                total_kg: round2(t),
                mill_kg: round2(m),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    for row in &by_byproduct_kind {
        total_byproducts_kg += row.total_kg;
        mill_byproducts_kg += row.mill_kg;
    }

    let mut day_stmt = conn.prepare(
        "SELECT substr(created_at, 1, 10) AS day_str,
                COUNT(*), COALESCE(SUM(paddy_bags), 0),
                COALESCE(SUM(milled_rice_kg), 0.0), COALESCE(SUM(service_fee), 0.0)
         FROM custom_milling_orders
         WHERE status <> 'voided'
           AND (?1 IS NULL OR substr(created_at, 1, 10) >= ?1)
           AND (?2 IS NULL OR substr(created_at, 1, 10) < ?2)
         GROUP BY day_str ORDER BY day_str DESC",
    )?;
    let by_day = day_stmt
        .query_map(params![df, dt], |r| {
            Ok(CmReportDailyRow {
                date: r.get(0)?,
                order_count: r.get(1)?,
                total_paddy_bags: r.get(2)?,
                total_milled_rice_kg: round2(r.get(3)?),
                total_service_fee: round2(r.get(4)?),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(CmReportSummary {
        total_orders,
        completed_orders,
        voided_orders,
        total_paddy_bags,
        weighed_paddy_kg: round2(weighed_paddy_kg),
        total_milled_rice_kg: round2(total_milled_rice_kg),
        avg_yield_percent: avg_yield_percent.map(round2),
        total_byproducts_kg: round2(total_byproducts_kg),
        mill_byproducts_kg: round2(mill_byproducts_kg),
        total_service_fee: round2(total_service_fee),
        paid_service_fee: round2(paid_service_fee),
        unpaid_service_fee: round2(unpaid_service_fee),
        queued_count,
        milling_count,
        ready_for_pickup_count,
        partial_pickup_count,
        pending_pickup_rice_kg: round2(pending_pickup_rice_kg),
        by_day,
        by_byproduct_kind,
    })
}

// ---------------------------------------------------------------------------
// Tauri IPC Commands (15 Commands)
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn search_cm_customers(
    state: State<AppState>,
    q: Option<String>,
    limit: Option<i64>,
) -> AppResult<Vec<CmCustomer>> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_any_permission(&conn, &session, &["custom_milling.view", "custom_milling.intake"])?;
    }
    let lim = limit.unwrap_or(20).clamp(1, 100);
    let raw_q = q.unwrap_or_default().trim().to_string();
    let phone_q = normalize_phone(&raw_q);
    let name_pat = format!("%{raw_q}%");
    let phone_pat = format!("%{phone_q}%");

    let mut stmt = conn.prepare(
        "SELECT id, full_name, phone, address, note, is_active, created_at, COALESCE(updated_at, created_at)
         FROM custom_milling_customers
         WHERE is_active = 1
           AND (?1 = '' OR full_name LIKE ?2 OR (?3 <> '' AND phone_normalized LIKE ?4))
         ORDER BY id DESC LIMIT ?5",
    )?;
    let list = stmt
        .query_map(params![raw_q, name_pat, phone_q, phone_pat, lim], |r| {
            Ok(CmCustomer {
                id: r.get(0)?,
                full_name: r.get(1)?,
                phone: r.get(2)?,
                address: r.get(3)?,
                note: r.get(4)?,
                is_active: r.get::<_, i64>(5)? != 0,
                created_at: r.get(6)?,
                updated_at: r.get(7)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(list)
}

#[tauri::command]
pub fn create_cm_order(state: State<AppState>, req: CreateCmOrderRequest) -> AppResult<CmOrder> {
    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "custom_milling.intake")?
    };
    let order_id = with_transaction(&mut conn, &state.paths.logs_dir, "CREATE_CM_ORDER", &user.username, |tx| {
        create_cm_order_tx(tx, &user.username, &user, &req)
    })?;
    state.notify_sync();
    fetch_order_detail(&conn, order_id)
}

#[tauri::command]
pub fn list_cm_orders(
    state: State<AppState>,
    filter: Option<ListCmOrdersFilter>,
) -> AppResult<Vec<CmOrder>> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "custom_milling.view")?;
    }
    let f = filter.unwrap_or_default();
    let lim = f.limit.unwrap_or(100).clamp(1, 500);
    let offset = f.offset.unwrap_or(0).max(0);
    let status = f
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(CustomMillingOrderStatus::from_str)
        .transpose()?
        .map(|s| s.as_str().to_string());
    let df = f
        .date_from
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(parse_date_lower_bound)
        .transpose()?;
    let dt = f
        .date_to
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(parse_date_exclusive_upper_bound)
        .transpose()?;
    let raw_q = f.q.unwrap_or_default().trim().to_string();
    let pat = format!("%{raw_q}%");

    let mut stmt = conn.prepare(&format!(
        "SELECT {ORDER_SELECT_SQL} FROM custom_milling_orders
         WHERE (?1 IS NULL OR status = ?1)
           AND (?2 IS NULL OR substr(created_at, 1, 10) >= ?2)
           AND (?3 IS NULL OR substr(created_at, 1, 10) < ?3)
           AND (?4 = '' OR order_no LIKE ?5 OR queue_code LIKE ?5
                OR customer_name_snapshot LIKE ?5 OR customer_phone_snapshot LIKE ?5)
         ORDER BY id DESC LIMIT ?6 OFFSET ?7"
    ))?;
    let rows = stmt
        .query_map(params![status, df, dt, raw_q, pat, lim, offset], |r| {
            map_order_row(r, vec![], vec![])
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[tauri::command]
pub fn get_cm_order(state: State<AppState>, order_id: i64) -> AppResult<CmOrder> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "custom_milling.view")?;
    }
    fetch_order_detail(&conn, order_id)
}

#[tauri::command]
pub fn get_cm_order_by_qr(state: State<AppState>, code: String) -> AppResult<CmOrder> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_any_permission(&conn, &session, &["custom_milling.view", "custom_milling.pickup"])?;
    }
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("กรุณาระบุรหัส QR หรือเลขที่ใบฝาก".into()));
    }
    let order_id: Option<i64> = match parse_custom_milling_qr(trimmed) {
        Ok(ParsedCustomMillingQr::OrderStatus { public_token }) => conn
            .query_row(
                "SELECT id FROM custom_milling_orders WHERE public_token = ?1",
                params![public_token],
                |r| r.get(0),
            )
            .optional()?,
        Ok(ParsedCustomMillingQr::OrderCode { order_no })
        | Ok(ParsedCustomMillingQr::BagTag { order_no, .. }) => conn
            .query_row(
                "SELECT id FROM custom_milling_orders WHERE order_no = ?1",
                params![order_no],
                |r| r.get(0),
            )
            .optional()?,
        Err(_) => conn
            .query_row(
                "SELECT id FROM custom_milling_orders
                 WHERE public_token = ?1 OR order_no = ?2 OR queue_code = ?2
                 ORDER BY id DESC LIMIT 1",
                params![trimmed, trimmed.to_uppercase()],
                |r| r.get(0),
            )
            .optional()?,
    };
    let id = order_id.ok_or_else(|| AppError::NotFound("ไม่พบใบฝากสีข้าวจากรหัสที่สแกน".into()))?;
    fetch_order_detail(&conn, id)
}

#[tauri::command]
pub fn list_cm_runs(
    state: State<AppState>,
    status: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> AppResult<Vec<CmRun>> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_any_permission(&conn, &session, &["custom_milling.view", "custom_milling.mill"])?;
    }
    let lim = limit.unwrap_or(50).clamp(1, 200);
    let off = offset.unwrap_or(0).max(0);
    let st = status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(CustomMillingRunStatus::from_str)
        .transpose()?
        .map(|s| s.as_str().to_string());

    let mut stmt = conn.prepare(
        "SELECT id, run_no, status, started_at, completed_at,
                total_orders, total_paddy_bags, weighed_paddy_kg,
                total_milled_rice_kg, total_milled_rice_bags,
                total_byproducts_kg, milled_rice_yield_percent,
                remarks, void_reason, voided_by, voided_at,
                created_by, created_at, COALESCE(updated_at, created_at)
         FROM custom_milling_runs
         WHERE (?1 IS NULL OR status = ?1)
         ORDER BY id DESC LIMIT ?2 OFFSET ?3",
    )?;
    let list = stmt
        .query_map(params![st, lim, off], |r| {
            Ok(CmRun {
                id: r.get(0)?,
                run_no: r.get(1)?,
                status: r.get(2)?,
                started_at: r.get(3)?,
                completed_at: r.get(4)?,
                total_orders: r.get(5)?,
                total_paddy_bags: r.get(6)?,
                weighed_paddy_kg: r.get(7)?,
                total_milled_rice_kg: r.get(8)?,
                total_milled_rice_bags: r.get(9)?,
                total_byproducts_kg: r.get(10)?,
                milled_rice_yield_percent: r.get(11)?,
                remarks: r.get(12)?,
                void_reason: r.get(13)?,
                voided_by: r.get(14)?,
                voided_at: r.get(15)?,
                created_by: r.get(16)?,
                created_at: r.get(17)?,
                updated_at: r.get(18)?,
                orders: vec![],
                byproducts: vec![],
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(list)
}

#[tauri::command]
pub fn create_cm_run(state: State<AppState>, req: Option<CreateCmRunRequest>) -> AppResult<CmRun> {
    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "custom_milling.mill")?
    };
    let remarks = req.map(|r| r.remarks).unwrap_or_default();
    let run_id = with_transaction(&mut conn, &state.paths.logs_dir, "CREATE_CM_RUN", &user.username, |tx| {
        create_cm_run_tx(tx, &user.username, &user, &remarks)
    })?;
    state.notify_sync();
    fetch_run_detail(&conn, run_id)
}

#[tauri::command]
pub fn get_cm_run(state: State<AppState>, run_id: i64) -> AppResult<CmRun> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_any_permission(&conn, &session, &["custom_milling.view", "custom_milling.mill"])?;
    }
    fetch_run_detail(&conn, run_id)
}

#[tauri::command]
pub fn scan_cm_bag(state: State<AppState>, run_id: i64, code: String) -> AppResult<ScanCmBagResponse> {
    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "custom_milling.mill")?
    };
    let resp = with_transaction(&mut conn, &state.paths.logs_dir, "SCAN_CM_BAG", &user.username, |tx| {
        scan_cm_bag_tx(tx, &user.username, &user, run_id, &code)
    })?;
    state.notify_sync();
    Ok(resp)
}

#[tauri::command]
pub fn complete_cm_run_order(
    state: State<AppState>,
    run_id: i64,
    order_id: i64,
    milled_rice_kg: f64,
    milled_rice_bags: Option<u32>,
) -> AppResult<CmOrder> {
    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "custom_milling.mill")?
    };
    with_transaction(&mut conn, &state.paths.logs_dir, "COMPLETE_CM_ORDER", &user.username, |tx| {
        complete_cm_run_order_tx(tx, &user.username, &user, run_id, order_id, milled_rice_kg, milled_rice_bags)
    })?;
    state.notify_sync();
    fetch_order_detail(&conn, order_id)
}

#[tauri::command]
pub fn close_cm_run(state: State<AppState>, run_id: i64, req: CloseCmRunRequest) -> AppResult<CmRun> {
    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "custom_milling.mill")?
    };
    with_transaction(&mut conn, &state.paths.logs_dir, "CLOSE_CM_RUN", &user.username, |tx| {
        close_cm_run_tx(tx, &user.username, &user, run_id, &req)
    })?;
    state.notify_sync();
    fetch_run_detail(&conn, run_id)
}

#[tauri::command]
pub fn record_cm_pickup(
    state: State<AppState>,
    order_id: i64,
    req: RecordCmPickupRequest,
) -> AppResult<CmOrder> {
    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "custom_milling.pickup")?
    };
    with_transaction(&mut conn, &state.paths.logs_dir, "PICKUP_CM_ORDER", &user.username, |tx| {
        record_cm_pickup_tx(tx, &user.username, &user, order_id, &req)
    })?;
    state.notify_sync();
    fetch_order_detail(&conn, order_id)
}

#[tauri::command]
pub fn void_cm_order(state: State<AppState>, order_id: i64, reason: String) -> AppResult<CmOrder> {
    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "custom_milling.void")?
    };
    with_transaction(&mut conn, &state.paths.logs_dir, "VOID_CM_ORDER", &user.username, |tx| {
        void_cm_order_tx(tx, &user.username, &user, order_id, &reason)
    })?;
    state.notify_sync();
    fetch_order_detail(&conn, order_id)
}

#[tauri::command]
pub fn void_cm_run(state: State<AppState>, run_id: i64, reason: String) -> AppResult<CmRun> {
    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "custom_milling.void")?
    };
    with_transaction(&mut conn, &state.paths.logs_dir, "VOID_CM_RUN", &user.username, |tx| {
        void_cm_run_tx(tx, &user.username, &user, run_id, &reason)
    })?;
    state.notify_sync();
    fetch_run_detail(&conn, run_id)
}

#[tauri::command]
pub fn get_cm_reports(
    state: State<AppState>,
    date_from: Option<String>,
    date_to: Option<String>,
) -> AppResult<CmReportSummary> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "custom_milling.report")?;
    }
    query_cm_reports(&conn, date_from.as_deref(), date_to.as_deref())
}

// ---------------------------------------------------------------------------
// Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::warehouse_cmd::query_warehouse_stock_summary;
    use crate::db::{open_connection, AppPaths};
    use crate::security::auth::SessionUser;
    use uuid::Uuid;

    fn mock_admin() -> SessionUser {
        SessionUser {
            id: 1,
            username: "admin".into(),
            full_name: "ผู้ดูแลระบบ".into(),
            role: "admin".into(),
            role_id: 1,
            role_code: "super_admin".into(),
            role_name: "ผู้ดูแลระบบสูงสุด".into(),
            is_super_admin: true,
            permissions: vec![],
            must_change_password: false,
        }
    }

    #[test]
    fn test_desktop_custom_milling_full_lifecycle_and_outbox_atomicity() {
        let tmp = std::env::temp_dir().join(format!(
            "therice_cm_desktop_test_{}",
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let paths = AppPaths::initialize(tmp.clone()).unwrap();
        let mut conn = open_connection(&paths.db_path).unwrap();
        let admin = mock_admin();

        // Enable online mode with station S1 so outbox + station numbering are exercised
        conn.execute(
            "UPDATE device_config SET mode = 'online', mill_id = ?1, device_id = 'dev-s1', station_code = 'S1' WHERE id = 1",
            params![Uuid::now_v7().to_string()],
        )
        .unwrap();

        // Create a mill warehouse for byproducts
        conn.execute(
            "INSERT INTO warehouses (code, name, location, capacity_tons, warehouse_kind, is_active, created_at)
             VALUES ('WH01', 'โกดังโรงสี', '', 500, 'mill', 1, '2026-12-14T08:00:00+07:00')",
            [],
        )
        .unwrap();
        let mill_wh_id = conn.last_insert_rowid();

        // 1. Intake order #1 (5 bags, 250 kg, paid @ 40/bag = 200 baht)
        let ord1_id = with_transaction(&mut conn, &paths.logs_dir, "CREATE_CM_ORDER", "admin", |tx| {
            create_cm_order_tx(
                tx,
                "admin",
                &admin,
                &CreateCmOrderRequest {
                    customer_id: None,
                    customer_name: "นายสมชาย".into(),
                    customer_phone: "081-234-5678".into(),
                    customer_address: "".into(),
                    product_id: None,
                    rice_variety: "หอมมะลิ 105".into(),
                    custody_warehouse_id: None,
                    paddy_bags: 5,
                    paddy_weight_kg: Some(250.0),
                    fee_mode: "paid".into(),
                    fee_unit: "per_bag".into(),
                    fee_rate: 40.0,
                    remarks: "".into(),
                },
            )
        })
        .unwrap();

        let ord1 = fetch_order_detail(&conn, ord1_id).unwrap();
        assert!(ord1.order_no.starts_with("CM-S1-"));
        assert_eq!(ord1.queue_code, "S1-Q001");
        assert_eq!(ord1.bags.len(), 5);
        assert_eq!(ord1.service_fee, 200.0);

        // 2. Create run & scan all 5 bags; duplicate scan must fail
        let run_id = with_transaction(&mut conn, &paths.logs_dir, "CREATE_CM_RUN", "admin", |tx| {
            create_cm_run_tx(tx, "admin", &admin, "รอบเช้า")
        })
        .unwrap();

        for bag in &ord1.bags {
            let res = with_transaction(&mut conn, &paths.logs_dir, "SCAN_CM_BAG", "admin", |tx| {
                scan_cm_bag_tx(tx, "admin", &admin, run_id, &format!("CMBAG:{}", bag.bag_tag_code))
            })
            .unwrap();
            assert_eq!(res.order_status, "milling");
        }

        let dup = with_transaction(&mut conn, &paths.logs_dir, "SCAN_CM_BAG", "admin", |tx| {
            scan_cm_bag_tx(
                tx,
                "admin",
                &admin,
                run_id,
                &format!("CMBAG:{}", ord1.bags[0].bag_tag_code),
            )
        });
        assert!(dup.is_err());

        // 3. Complete order #1 (160 kg, 4 bags)
        with_transaction(&mut conn, &paths.logs_dir, "COMPLETE_CM_ORDER", "admin", |tx| {
            complete_cm_run_order_tx(tx, "admin", &admin, run_id, ord1_id, 160.0, Some(4))
        })
        .unwrap();

        // 4. Close run with mill byproducts (30 kg bran + 50 kg husk)
        with_transaction(&mut conn, &paths.logs_dir, "CLOSE_CM_RUN", "admin", |tx| {
            close_cm_run_tx(
                tx,
                "admin",
                &admin,
                run_id,
                &CloseCmRunRequest {
                    byproducts: vec![
                        CloseCmRunByproductItem {
                            kind: "fine_bran".into(),
                            product_id: None,
                            product_name: "รำละเอียด".into(),
                            warehouse_id: Some(mill_wh_id),
                            quantity_kg: 30.0,
                            belongs_to_mill: true,
                            note: "".into(),
                        },
                        CloseCmRunByproductItem {
                            kind: "husk".into(),
                            product_id: None,
                            product_name: "แกลบ".into(),
                            warehouse_id: Some(mill_wh_id),
                            quantity_kg: 50.0,
                            belongs_to_mill: true,
                            note: "".into(),
                        },
                    ],
                    remarks: None,
                },
            )
        })
        .unwrap();

        let mill_stock: f64 = query_warehouse_stock_summary(&conn, None, Some("mill"))
            .unwrap()
            .iter()
            .map(|r| r.total_kg)
            .sum();
        assert!((mill_stock - 80.0).abs() < 0.01);

        // 5. Partial + Final pickup with cash fee payment
        with_transaction(&mut conn, &paths.logs_dir, "PICKUP_CM_ORDER", "admin", |tx| {
            record_cm_pickup_tx(
                tx,
                "admin",
                &admin,
                ord1_id,
                &RecordCmPickupRequest {
                    pickup_kg: 80.0,
                    pickup_bags: 2,
                    receiver_name: "นายสมชาย".into(),
                    pay_fee: false,
                    payment_method: "".into(),
                    payment_reference: "".into(),
                    note: "".into(),
                },
            )
        })
        .unwrap();
        assert_eq!(fetch_order_detail(&conn, ord1_id).unwrap().status, "partial_pickup");

        with_transaction(&mut conn, &paths.logs_dir, "PICKUP_CM_ORDER", "admin", |tx| {
            record_cm_pickup_tx(
                tx,
                "admin",
                &admin,
                ord1_id,
                &RecordCmPickupRequest {
                    pickup_kg: 80.0,
                    pickup_bags: 2,
                    receiver_name: "นายสมชาย".into(),
                    pay_fee: true,
                    payment_method: "cash".into(),
                    payment_reference: "".into(),
                    note: "".into(),
                },
            )
        })
        .unwrap();
        let ord1_done = fetch_order_detail(&conn, ord1_id).unwrap();
        assert_eq!(ord1_done.status, "picked_up");
        assert_eq!(ord1_done.payment_status, "paid");

        // 6. Intake order #2 & void -> verify stock returns to net 0
        let ord2_id = with_transaction(&mut conn, &paths.logs_dir, "CREATE_CM_ORDER", "admin", |tx| {
            create_cm_order_tx(
                tx,
                "admin",
                &admin,
                &CreateCmOrderRequest {
                    customer_id: None,
                    customer_name: "นางมาลี".into(),
                    customer_phone: "089-999-1111".into(),
                    customer_address: "".into(),
                    product_id: None,
                    rice_variety: "กข6".into(),
                    custody_warehouse_id: None,
                    paddy_bags: 3,
                    paddy_weight_kg: Some(150.0),
                    fee_mode: "byproduct_exchange".into(),
                    fee_unit: "per_bag".into(),
                    fee_rate: 0.0,
                    remarks: "".into(),
                },
            )
        })
        .unwrap();
        let ord2_no = fetch_order_detail(&conn, ord2_id).unwrap().order_no;

        with_transaction(&mut conn, &paths.logs_dir, "VOID_CM_ORDER", "admin", |tx| {
            void_cm_order_tx(tx, "admin", &admin, ord2_id, "ลูกค้าขอยกเลิก")
        })
        .unwrap();

        let net_ord2: f64 = conn
            .query_row(
                "SELECT COALESCE(SUM(quantity_kg), 0.0) FROM stock_movements WHERE reference_no = ?1",
                params![ord2_no],
                |r| r.get(0),
            )
            .unwrap();
        assert!(net_ord2.abs() < 0.001);

        // 7. Reports parity
        let rep = query_cm_reports(&conn, None, None).unwrap();
        assert_eq!(rep.total_orders, 1);
        assert_eq!(rep.voided_orders, 1);
        assert_eq!(rep.total_milled_rice_kg, 160.0);
        assert_eq!(rep.paid_service_fee, 200.0);
        assert_eq!(rep.mill_byproducts_kg, 80.0);

        // 8. Verify all 7 tables were enqueued into sync_outbox
        let distinct_tables: i64 = conn
            .query_row(
                "SELECT COUNT(DISTINCT entity_table) FROM sync_outbox WHERE entity_table LIKE 'custom_milling_%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(distinct_tables, 7, "all 7 custom_milling_* tables must be in sync_outbox");

        drop(conn);
        let _ = std::fs::remove_dir_all(tmp);
    }
}
