use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::error::{ServerError, ServerResult};
use crate::middleware::auth::AuthContext;
use crate::services::sync_engine::append_sync_event;
use crate::state::AppState;

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct ActiveOnlyQuery {
    #[serde(default)]
    pub active_only: bool,
    pub warehouse_kind: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct StockSummaryQuery {
    pub warehouse_id: Option<Uuid>,
    pub warehouse_kind: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MovementsQuery {
    pub warehouse_id: Option<Uuid>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudCompany {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub phone: String,
    pub address: String,
    pub tax_id: String,
    pub company_type: String,
    pub is_active: bool,
    pub version: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertCloudCompanyRequest {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub tax_id: String,
    #[serde(default = "default_company_type")]
    pub company_type: String,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudWarehouse {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub location: String,
    pub capacity_tons: f64,
    #[serde(default = "default_warehouse_kind")]
    pub warehouse_kind: String,
    pub is_active: bool,
    pub version: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertCloudWarehouseRequest {
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub capacity_tons: f64,
    #[serde(default = "default_warehouse_kind")]
    pub warehouse_kind: String,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudProduct {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub category: String,
    pub default_price: f64,
    pub default_price_unit: String,
    pub default_warehouse_id: Option<Uuid>,
    pub default_warehouse_name: String,
    pub is_active: bool,
    pub version: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertCloudProductRequest {
    pub code: String,
    pub name: String,
    pub category: String,
    #[serde(default)]
    pub default_price: f64,
    #[serde(default = "default_price_unit")]
    pub default_price_unit: String,
    pub default_warehouse_id: Option<Uuid>,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudWarehouseStockRow {
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name: String,
    #[serde(default = "default_warehouse_kind")]
    pub warehouse_kind: String,
    pub product_id: Option<Uuid>,
    pub product_name: String,
    pub product_category: String,
    pub total_kg: f64,
    pub total_tons: f64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudStockMovement {
    pub id: Uuid,
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name_snapshot: String,
    pub product_id: Option<Uuid>,
    pub product_name_snapshot: String,
    pub product_category_snapshot: String,
    pub movement_type: String,
    pub quantity_kg: f64,
    pub reference_no: String,
    pub note: String,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudAppSettings {
    pub id: Uuid,
    pub mill_id: Uuid,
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
    pub version: i32,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateCloudSettingsRequest {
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
    #[serde(default = "default_queue_width")]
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

fn default_true() -> bool {
    true
}
fn default_company_type() -> String {
    "both".into()
}
fn default_price_unit() -> String {
    "kg".into()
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
fn default_queue_width() -> String {
    "80mm".into()
}
fn default_warehouse_kind() -> String {
    "mill".into()
}

fn normalize_warehouse_kind(raw: &str) -> ServerResult<&'static str> {
    match raw.trim() {
        "" | "mill" => Ok("mill"),
        "custody" => Ok("custody"),
        other => Err(ServerError::BadRequest(format!(
            "ประเภทโกดังไม่ถูกต้อง: {other} (ต้องเป็น mill หรือ custody)"
        ))),
    }
}

fn normalize_warehouse_kind_filter(raw: Option<&str>) -> ServerResult<Option<&'static str>> {
    match raw.map(str::trim) {
        None | Some("") | Some("all") => Ok(None),
        Some("mill") => Ok(Some("mill")),
        Some("custody") => Ok(Some("custody")),
        Some(other) => Err(ServerError::BadRequest(format!(
            "ตัวกรองประเภทโกดังไม่ถูกต้อง: {other} (ต้องเป็น mill, custody หรือ all)"
        ))),
    }
}

// ---------------------------------------------------------------------------
// Warehouses & Stock
// ---------------------------------------------------------------------------

pub async fn list_warehouses(
    State(state): State<AppState>,
    auth: AuthContext,
    Query(q): Query<ActiveOnlyQuery>,
) -> ServerResult<Json<Vec<CloudWarehouse>>> {
    auth.require_any_permission(&[
        "warehouse.view",
        "custom_milling.view",
        "custom_milling.intake",
        "custom_milling.mill",
    ])?;
    let kind_filter = normalize_warehouse_kind_filter(q.warehouse_kind.as_deref())?;
    let rows = sqlx::query(
        "SELECT id, code, name, location, capacity_tons::FLOAT8 AS capacity_tons,
                warehouse_kind, is_active, version, created_at, updated_at
         FROM warehouses
         WHERE mill_id = $1 AND deleted_at IS NULL
           AND ($2 = FALSE OR is_active = TRUE)
           AND ($3::TEXT IS NULL OR warehouse_kind = $3)
         ORDER BY code ASC",
    )
    .bind(auth.mill_id)
    .bind(q.active_only)
    .bind(kind_filter)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| CloudWarehouse {
                id: r.get("id"),
                code: r.get("code"),
                name: r.get("name"),
                location: r.get("location"),
                capacity_tons: r.get("capacity_tons"),
                warehouse_kind: r.get("warehouse_kind"),
                is_active: r.get("is_active"),
                version: r.get("version"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            })
            .collect(),
    ))
}

pub async fn create_warehouse(
    State(state): State<AppState>,
    auth: AuthContext,
    Json(req): Json<UpsertCloudWarehouseRequest>,
) -> ServerResult<(StatusCode, Json<CloudWarehouse>)> {
    let wh = upsert_warehouse_inner(&state, &auth, None, req).await?;
    Ok((StatusCode::CREATED, Json(wh)))
}

pub async fn update_warehouse(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(id): Path<Uuid>,
    Json(req): Json<UpsertCloudWarehouseRequest>,
) -> ServerResult<Json<CloudWarehouse>> {
    let wh = upsert_warehouse_inner(&state, &auth, Some(id), req).await?;
    Ok(Json(wh))
}

async fn upsert_warehouse_inner(
    state: &AppState,
    auth: &AuthContext,
    existing_id: Option<Uuid>,
    req: UpsertCloudWarehouseRequest,
) -> ServerResult<CloudWarehouse> {
    auth.require_permission("warehouse.manage")?;
    auth.ensure_web_write_allowed(state.config.web_write_enabled)?;
    let code = req.code.trim().to_uppercase();
    let name = req.name.trim();
    if code.is_empty() || name.is_empty() {
        return Err(ServerError::BadRequest("กรุณากรอกรหัสและชื่อโกดัง".into()));
    }
    if !req.capacity_tons.is_finite() || req.capacity_tons < 0.0 {
        return Err(ServerError::BadRequest("ความจุโกดังต้องเป็นตัวเลขไม่ติดลบ".into()));
    }
    let warehouse_kind = normalize_warehouse_kind(&req.warehouse_kind)?;

    let origin = auth.device_id.as_deref().unwrap_or("cloud");
    let mut tx = state.pool.begin().await?;
    let (id, op) = match existing_id {
        Some(id) => (id, "update"),
        None => (Uuid::now_v7(), "insert"),
    };

    let row = sqlx::query(
        "INSERT INTO warehouses (id, mill_id, code, name, location, capacity_tons, warehouse_kind, is_active, origin_device_id, synced_at)
         VALUES ($1, $2, $3, $4, $5, $6::FLOAT8::NUMERIC, $7, $8, $9, now())
         ON CONFLICT (id) DO UPDATE SET
            code = EXCLUDED.code,
            name = EXCLUDED.name,
            location = EXCLUDED.location,
            capacity_tons = EXCLUDED.capacity_tons,
            warehouse_kind = EXCLUDED.warehouse_kind,
            is_active = EXCLUDED.is_active,
            version = warehouses.version + 1,
            updated_at = now(),
            synced_at = now(),
            origin_device_id = EXCLUDED.origin_device_id
         WHERE warehouses.mill_id = $2
         RETURNING id, code, name, location, capacity_tons::FLOAT8 AS capacity_tons,
                   warehouse_kind, is_active, version, created_at, updated_at, row_to_json(warehouses.*) AS snap",
    )
    .bind(id)
    .bind(auth.mill_id)
    .bind(&code)
    .bind(name)
    .bind(req.location.trim())
    .bind(req.capacity_tons)
    .bind(warehouse_kind)
    .bind(req.is_active)
    .bind(origin)
    .fetch_one(&mut *tx)
    .await?;

    let snap: serde_json::Value = row.get("snap");
    let seq = append_sync_event(
        &mut tx,
        Uuid::now_v7(),
        auth.mill_id,
        "warehouses",
        id,
        op,
        &snap,
        origin,
    )
    .await?;
    tx.commit().await?;
    state.broadcaster.notify(auth.mill_id, seq, origin);

    Ok(CloudWarehouse {
        id: row.get("id"),
        code: row.get("code"),
        name: row.get("name"),
        location: row.get("location"),
        capacity_tons: row.get("capacity_tons"),
        warehouse_kind: row.get("warehouse_kind"),
        is_active: row.get("is_active"),
        version: row.get("version"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}

pub async fn get_warehouse_stock_summary(
    State(state): State<AppState>,
    auth: AuthContext,
    Query(q): Query<StockSummaryQuery>,
) -> ServerResult<Json<Vec<CloudWarehouseStockRow>>> {
    auth.require_any_permission(&[
        "warehouse.view",
        "custom_milling.view",
        "custom_milling.report",
    ])?;
    let kind_filter = normalize_warehouse_kind_filter(q.warehouse_kind.as_deref())?;

    let rows = sqlx::query(
        "SELECT sm.warehouse_id,
                COALESCE(w.name, MAX(sm.warehouse_name_snapshot)) AS warehouse_name,
                COALESCE(w.warehouse_kind, 'mill') AS warehouse_kind,
                sm.product_id,
                COALESCE(p.name, MAX(sm.product_name_snapshot)) AS product_name,
                COALESCE(p.category, MAX(sm.product_category_snapshot)) AS product_category,
                COALESCE(SUM(sm.quantity_kg), 0)::FLOAT8 AS total_kg
         FROM stock_movements sm
         LEFT JOIN warehouses w ON w.id = sm.warehouse_id
         LEFT JOIN products p ON p.id = sm.product_id
         WHERE sm.mill_id = $1
           AND ($2::UUID IS NULL OR sm.warehouse_id = $2)
           AND ($3::TEXT IS NULL OR COALESCE(w.warehouse_kind, 'mill') = $3)
         GROUP BY sm.warehouse_id, w.name, w.warehouse_kind, sm.product_id, p.name, p.category,
                  COALESCE(sm.product_id::TEXT, sm.product_name_snapshot)
         HAVING ABS(COALESCE(SUM(sm.quantity_kg), 0)) > 0.0001
         ORDER BY warehouse_name ASC, product_name ASC",
    )
    .bind(auth.mill_id)
    .bind(q.warehouse_id)
    .bind(kind_filter)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| {
                let total_kg: f64 = r.get("total_kg");
                CloudWarehouseStockRow {
                    warehouse_id: r.get("warehouse_id"),
                    warehouse_name: r.get("warehouse_name"),
                    warehouse_kind: r.get("warehouse_kind"),
                    product_id: r.get("product_id"),
                    product_name: r.get("product_name"),
                    product_category: r.get("product_category"),
                    total_kg,
                    total_tons: (total_kg / 1000.0 * 1000.0).round() / 1000.0,
                }
            })
            .collect(),
    ))
}

pub async fn list_stock_movements(
    State(state): State<AppState>,
    auth: AuthContext,
    Query(q): Query<MovementsQuery>,
) -> ServerResult<Json<Vec<CloudStockMovement>>> {
    auth.require_permission("warehouse.view")?;
    let limit = q.limit.unwrap_or(200).clamp(1, 2000);
    let offset = q.offset.unwrap_or(0).max(0);

    let rows = sqlx::query(
        "SELECT id, warehouse_id, warehouse_name_snapshot, product_id,
                product_name_snapshot, product_category_snapshot, movement_type,
                quantity_kg::FLOAT8 AS quantity_kg, reference_no, note, created_by, created_at
         FROM stock_movements
         WHERE mill_id = $1
           AND ($2::UUID IS NULL OR warehouse_id = $2)
         ORDER BY created_at DESC
         LIMIT $3 OFFSET $4",
    )
    .bind(auth.mill_id)
    .bind(q.warehouse_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| CloudStockMovement {
                id: r.get("id"),
                warehouse_id: r.get("warehouse_id"),
                warehouse_name_snapshot: r.get("warehouse_name_snapshot"),
                product_id: r.get("product_id"),
                product_name_snapshot: r.get("product_name_snapshot"),
                product_category_snapshot: r.get("product_category_snapshot"),
                movement_type: r.get("movement_type"),
                quantity_kg: r.get("quantity_kg"),
                reference_no: r.get("reference_no"),
                note: r.get("note"),
                created_by: r.get("created_by"),
                created_at: r.get("created_at"),
            })
            .collect(),
    ))
}

// ---------------------------------------------------------------------------
// Companies
// ---------------------------------------------------------------------------

pub async fn list_companies(
    State(state): State<AppState>,
    auth: AuthContext,
    Query(q): Query<ActiveOnlyQuery>,
) -> ServerResult<Json<Vec<CloudCompany>>> {
    auth.require_permission("companies.view")?;
    let rows = sqlx::query(
        "SELECT id, code, name, phone, address, tax_id, company_type, is_active, version, created_at, updated_at
         FROM companies
         WHERE mill_id = $1 AND deleted_at IS NULL
           AND ($2 = FALSE OR is_active = TRUE)
         ORDER BY code ASC",
    )
    .bind(auth.mill_id)
    .bind(q.active_only)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| CloudCompany {
                id: r.get("id"),
                code: r.get("code"),
                name: r.get("name"),
                phone: r.get("phone"),
                address: r.get("address"),
                tax_id: r.get("tax_id"),
                company_type: r.get("company_type"),
                is_active: r.get("is_active"),
                version: r.get("version"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            })
            .collect(),
    ))
}

pub async fn create_company(
    State(state): State<AppState>,
    auth: AuthContext,
    Json(req): Json<UpsertCloudCompanyRequest>,
) -> ServerResult<(StatusCode, Json<CloudCompany>)> {
    let c = upsert_company_inner(&state, &auth, None, req).await?;
    Ok((StatusCode::CREATED, Json(c)))
}

pub async fn update_company(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(id): Path<Uuid>,
    Json(req): Json<UpsertCloudCompanyRequest>,
) -> ServerResult<Json<CloudCompany>> {
    let c = upsert_company_inner(&state, &auth, Some(id), req).await?;
    Ok(Json(c))
}

async fn upsert_company_inner(
    state: &AppState,
    auth: &AuthContext,
    existing_id: Option<Uuid>,
    req: UpsertCloudCompanyRequest,
) -> ServerResult<CloudCompany> {
    auth.require_permission("companies.manage")?;
    auth.ensure_web_write_allowed(state.config.web_write_enabled)?;
    let code = req.code.trim().to_uppercase();
    let name = req.name.trim();
    if code.is_empty() || name.is_empty() {
        return Err(ServerError::BadRequest("กรุณากรอกรหัสและชื่อบริษัท/คู่ค้า".into()));
    }
    if !matches!(req.company_type.as_str(), "supplier" | "buyer" | "both") {
        return Err(ServerError::BadRequest("ประเภทคู่ค้าไม่ถูกต้อง".into()));
    }

    let origin = auth.device_id.as_deref().unwrap_or("cloud");
    let mut tx = state.pool.begin().await?;
    let (id, op) = match existing_id {
        Some(id) => (id, "update"),
        None => (Uuid::now_v7(), "insert"),
    };

    let row = sqlx::query(
        "INSERT INTO companies (id, mill_id, code, name, phone, address, tax_id, company_type, is_active, origin_device_id, synced_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, now())
         ON CONFLICT (id) DO UPDATE SET
            code = EXCLUDED.code,
            name = EXCLUDED.name,
            phone = EXCLUDED.phone,
            address = EXCLUDED.address,
            tax_id = EXCLUDED.tax_id,
            company_type = EXCLUDED.company_type,
            is_active = EXCLUDED.is_active,
            version = companies.version + 1,
            updated_at = now(),
            synced_at = now(),
            origin_device_id = EXCLUDED.origin_device_id
         WHERE companies.mill_id = $2
         RETURNING id, code, name, phone, address, tax_id, company_type, is_active, version,
                   created_at, updated_at, row_to_json(companies.*) AS snap",
    )
    .bind(id)
    .bind(auth.mill_id)
    .bind(&code)
    .bind(name)
    .bind(req.phone.trim())
    .bind(req.address.trim())
    .bind(req.tax_id.trim())
    .bind(&req.company_type)
    .bind(req.is_active)
    .bind(origin)
    .fetch_one(&mut *tx)
    .await?;

    let snap: serde_json::Value = row.get("snap");
    let seq = append_sync_event(
        &mut tx,
        Uuid::now_v7(),
        auth.mill_id,
        "companies",
        id,
        op,
        &snap,
        origin,
    )
    .await?;
    tx.commit().await?;
    state.broadcaster.notify(auth.mill_id, seq, origin);

    Ok(CloudCompany {
        id: row.get("id"),
        code: row.get("code"),
        name: row.get("name"),
        phone: row.get("phone"),
        address: row.get("address"),
        tax_id: row.get("tax_id"),
        company_type: row.get("company_type"),
        is_active: row.get("is_active"),
        version: row.get("version"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}

// ---------------------------------------------------------------------------
// Products
// ---------------------------------------------------------------------------

pub async fn list_products(
    State(state): State<AppState>,
    auth: AuthContext,
    Query(q): Query<ActiveOnlyQuery>,
) -> ServerResult<Json<Vec<CloudProduct>>> {
    auth.require_permission("products.view")?;
    let rows = sqlx::query(
        "SELECT p.id, p.code, p.name, p.category,
                p.default_price::FLOAT8 AS default_price, p.default_price_unit,
                p.default_warehouse_id, COALESCE(w.name, '') AS default_warehouse_name,
                p.is_active, p.version, p.created_at, p.updated_at
         FROM products p
         LEFT JOIN warehouses w ON w.id = p.default_warehouse_id
         WHERE p.mill_id = $1 AND p.deleted_at IS NULL
           AND ($2 = FALSE OR p.is_active = TRUE)
         ORDER BY p.code ASC",
    )
    .bind(auth.mill_id)
    .bind(q.active_only)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| CloudProduct {
                id: r.get("id"),
                code: r.get("code"),
                name: r.get("name"),
                category: r.get("category"),
                default_price: r.get("default_price"),
                default_price_unit: r.get("default_price_unit"),
                default_warehouse_id: r.get("default_warehouse_id"),
                default_warehouse_name: r.get("default_warehouse_name"),
                is_active: r.get("is_active"),
                version: r.get("version"),
                created_at: r.get("created_at"),
                updated_at: r.get("updated_at"),
            })
            .collect(),
    ))
}

pub async fn create_product(
    State(state): State<AppState>,
    auth: AuthContext,
    Json(req): Json<UpsertCloudProductRequest>,
) -> ServerResult<(StatusCode, Json<CloudProduct>)> {
    let p = upsert_product_inner(&state, &auth, None, req).await?;
    Ok((StatusCode::CREATED, Json(p)))
}

pub async fn update_product(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(id): Path<Uuid>,
    Json(req): Json<UpsertCloudProductRequest>,
) -> ServerResult<Json<CloudProduct>> {
    let p = upsert_product_inner(&state, &auth, Some(id), req).await?;
    Ok(Json(p))
}

async fn upsert_product_inner(
    state: &AppState,
    auth: &AuthContext,
    existing_id: Option<Uuid>,
    req: UpsertCloudProductRequest,
) -> ServerResult<CloudProduct> {
    auth.require_permission("products.manage")?;
    auth.ensure_web_write_allowed(state.config.web_write_enabled)?;
    let code = req.code.trim().to_uppercase();
    let name = req.name.trim();
    if code.is_empty() || name.is_empty() {
        return Err(ServerError::BadRequest("กรุณากรอกรหัสและชื่อสินค้า".into()));
    }
    if !matches!(
        req.category.as_str(),
        "paddy" | "milled_rice" | "broken_rice" | "bran" | "husk" | "other"
    ) {
        return Err(ServerError::BadRequest("หมวดหมู่สินค้าไม่ถูกต้อง".into()));
    }
    if !matches!(req.default_price_unit.as_str(), "kg" | "ton") {
        return Err(ServerError::BadRequest("หน่วยราคาต้องเป็น kg หรือ ton".into()));
    }
    if !req.default_price.is_finite() || req.default_price < 0.0 {
        return Err(ServerError::BadRequest("ราคาเริ่มต้นต้องเป็นตัวเลขไม่ติดลบ".into()));
    }

    let origin = auth.device_id.as_deref().unwrap_or("cloud");
    let mut tx = state.pool.begin().await?;
    let (id, op) = match existing_id {
        Some(id) => (id, "update"),
        None => (Uuid::now_v7(), "insert"),
    };

    sqlx::query(
        "INSERT INTO products (
            id, mill_id, code, name, category, default_price, default_price_unit,
            default_warehouse_id, is_active, origin_device_id, synced_at
         ) VALUES ($1, $2, $3, $4, $5, $6::FLOAT8::NUMERIC, $7, $8, $9, $10, now())
         ON CONFLICT (id) DO UPDATE SET
            code = EXCLUDED.code,
            name = EXCLUDED.name,
            category = EXCLUDED.category,
            default_price = EXCLUDED.default_price,
            default_price_unit = EXCLUDED.default_price_unit,
            default_warehouse_id = EXCLUDED.default_warehouse_id,
            is_active = EXCLUDED.is_active,
            version = products.version + 1,
            updated_at = now(),
            synced_at = now(),
            origin_device_id = EXCLUDED.origin_device_id
         WHERE products.mill_id = $2",
    )
    .bind(id)
    .bind(auth.mill_id)
    .bind(&code)
    .bind(name)
    .bind(&req.category)
    .bind(req.default_price)
    .bind(&req.default_price_unit)
    .bind(req.default_warehouse_id)
    .bind(req.is_active)
    .bind(origin)
    .execute(&mut *tx)
    .await?;

    let row = sqlx::query(
        "SELECT p.id, p.code, p.name, p.category,
                p.default_price::FLOAT8 AS default_price, p.default_price_unit,
                p.default_warehouse_id, COALESCE(w.name, '') AS default_warehouse_name,
                p.is_active, p.version, p.created_at, p.updated_at,
                row_to_json(p.*) AS snap
         FROM products p
         LEFT JOIN warehouses w ON w.id = p.default_warehouse_id
         WHERE p.id = $1 AND p.mill_id = $2",
    )
    .bind(id)
    .bind(auth.mill_id)
    .fetch_one(&mut *tx)
    .await?;

    let snap: serde_json::Value = row.get("snap");
    let seq = append_sync_event(
        &mut tx,
        Uuid::now_v7(),
        auth.mill_id,
        "products",
        id,
        op,
        &snap,
        origin,
    )
    .await?;
    tx.commit().await?;
    state.broadcaster.notify(auth.mill_id, seq, origin);

    Ok(CloudProduct {
        id: row.get("id"),
        code: row.get("code"),
        name: row.get("name"),
        category: row.get("category"),
        default_price: row.get("default_price"),
        default_price_unit: row.get("default_price_unit"),
        default_warehouse_id: row.get("default_warehouse_id"),
        default_warehouse_name: row.get("default_warehouse_name"),
        is_active: row.get("is_active"),
        version: row.get("version"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

pub async fn get_settings(
    State(state): State<AppState>,
    auth: AuthContext,
) -> ServerResult<Json<CloudAppSettings>> {
    auth.require_any_permission(&[
        "dashboard.view",
        "buy.view",
        "sell.view",
        "payments.view",
        "milling.view",
        "warehouse.view",
        "products.view",
        "companies.view",
        "reports.view",
        "settings.general",
    ])?;
    let can_see_sensitive = auth.has_any_permission(&[
        "settings.general",
        "buy.view",
        "sell.view",
        "payments.view",
        "dashboard.view",
    ]);
    let row = sqlx::query(
        "SELECT id, mill_id, mill_name, mill_address, mill_phone, mill_tax_id,
                buy_prefix, sell_prefix, rounding_mode, default_paper_size, queue_slip_width,
                auto_open_queue_slip, sig_weigher_name, sig_payer_name, sig_receiver_name,
                allow_manual_signer_edit, version, updated_at
         FROM app_settings
         WHERE mill_id = $1",
    )
    .bind(auth.mill_id)
    .fetch_one(&state.pool)
    .await?;

    Ok(Json(CloudAppSettings {
        id: row.get("id"),
        mill_id: row.get("mill_id"),
        mill_name: row.get("mill_name"),
        mill_address: row.get("mill_address"),
        mill_phone: row.get("mill_phone"),
        mill_tax_id: if can_see_sensitive {
            row.get("mill_tax_id")
        } else {
            String::new()
        },
        buy_prefix: row.get("buy_prefix"),
        sell_prefix: row.get("sell_prefix"),
        rounding_mode: row.get("rounding_mode"),
        default_paper_size: row.get("default_paper_size"),
        queue_slip_width: row.get("queue_slip_width"),
        auto_open_queue_slip: row.get("auto_open_queue_slip"),
        sig_weigher_name: row.get("sig_weigher_name"),
        sig_payer_name: row.get("sig_payer_name"),
        sig_receiver_name: row.get("sig_receiver_name"),
        allow_manual_signer_edit: row.get("allow_manual_signer_edit"),
        version: row.get("version"),
        updated_at: row.get("updated_at"),
    }))
}

pub async fn update_settings(
    State(state): State<AppState>,
    auth: AuthContext,
    Json(req): Json<UpdateCloudSettingsRequest>,
) -> ServerResult<Json<CloudAppSettings>> {
    auth.require_permission("settings.general")?;
    auth.ensure_web_write_allowed(state.config.web_write_enabled)?;
    if req.mill_name.trim().is_empty() {
        return Err(ServerError::BadRequest("กรุณากรอกชื่อโรงสี".into()));
    }
    if !matches!(req.rounding_mode.as_str(), "two_decimals" | "whole_baht") {
        return Err(ServerError::BadRequest("rounding_mode ไม่ถูกต้อง".into()));
    }

    let origin = auth.device_id.as_deref().unwrap_or("cloud");
    let mut tx = state.pool.begin().await?;

    let row = sqlx::query(
        "UPDATE app_settings SET
            mill_name = $2,
            mill_address = $3,
            mill_phone = $4,
            mill_tax_id = $5,
            buy_prefix = $6,
            sell_prefix = $7,
            rounding_mode = $8,
            default_paper_size = $9,
            queue_slip_width = $10,
            auto_open_queue_slip = $11,
            sig_weigher_name = $12,
            sig_payer_name = $13,
            sig_receiver_name = $14,
            allow_manual_signer_edit = $15,
            version = version + 1,
            updated_at = now(),
            origin_device_id = $16
         WHERE mill_id = $1
         RETURNING id, mill_id, mill_name, mill_address, mill_phone, mill_tax_id,
                   buy_prefix, sell_prefix, rounding_mode, default_paper_size, queue_slip_width,
                   auto_open_queue_slip, sig_weigher_name, sig_payer_name, sig_receiver_name,
                   allow_manual_signer_edit, version, updated_at, row_to_json(app_settings.*) AS snap",
    )
    .bind(auth.mill_id)
    .bind(req.mill_name.trim())
    .bind(req.mill_address.trim())
    .bind(req.mill_phone.trim())
    .bind(req.mill_tax_id.trim())
    .bind(req.buy_prefix.trim())
    .bind(req.sell_prefix.trim())
    .bind(&req.rounding_mode)
    .bind(req.default_paper_size.trim())
    .bind(req.queue_slip_width.trim())
    .bind(req.auto_open_queue_slip)
    .bind(req.sig_weigher_name.trim())
    .bind(req.sig_payer_name.trim())
    .bind(req.sig_receiver_name.trim())
    .bind(req.allow_manual_signer_edit)
    .bind(origin)
    .fetch_one(&mut *tx)
    .await?;

    let settings_id: Uuid = row.get("id");
    let snap: serde_json::Value = row.get("snap");
    let seq = append_sync_event(
        &mut tx,
        Uuid::now_v7(),
        auth.mill_id,
        "app_settings",
        settings_id,
        "update",
        &snap,
        origin,
    )
    .await?;

    tx.commit().await?;
    state.broadcaster.notify(auth.mill_id, seq, origin);

    Ok(Json(CloudAppSettings {
        id: settings_id,
        mill_id: row.get("mill_id"),
        mill_name: row.get("mill_name"),
        mill_address: row.get("mill_address"),
        mill_phone: row.get("mill_phone"),
        mill_tax_id: row.get("mill_tax_id"),
        buy_prefix: row.get("buy_prefix"),
        sell_prefix: row.get("sell_prefix"),
        rounding_mode: row.get("rounding_mode"),
        default_paper_size: row.get("default_paper_size"),
        queue_slip_width: row.get("queue_slip_width"),
        auto_open_queue_slip: row.get("auto_open_queue_slip"),
        sig_weigher_name: row.get("sig_weigher_name"),
        sig_payer_name: row.get("sig_payer_name"),
        sig_receiver_name: row.get("sig_receiver_name"),
        allow_manual_signer_edit: row.get("allow_manual_signer_edit"),
        version: row.get("version"),
        updated_at: row.get("updated_at"),
    }))
}
