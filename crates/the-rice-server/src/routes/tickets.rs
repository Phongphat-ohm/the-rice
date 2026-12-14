use axum::{
    extract::{Path, Query, State},
    Json,
};
use chrono::{DateTime, FixedOffset, NaiveDate, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::Row;
use the_rice_core::{
    sync_rules::{validate_payment_transition, PaymentStatus, TicketStatus},
    validation::{
        parse_date_exclusive_upper_bound, parse_date_lower_bound, validate_payment_method,
        validate_transaction_type,
    },
};
use uuid::Uuid;

use crate::error::{ServerError, ServerResult};
use crate::middleware::auth::AuthContext;
use crate::services::sync_engine::append_sync_event;
use crate::state::AppState;

#[derive(Debug, Serialize, Deserialize)]
pub struct CloudWeighTicket {
    pub id: Uuid,
    pub ticket_no: String,
    pub queue_code: String,
    pub transaction_type: String,
    pub status: String,
    pub license_plate: String,
    pub company_id: Option<Uuid>,
    pub company_code: String,
    pub company_name_snapshot: String,
    pub product_id: Option<Uuid>,
    pub product_code: String,
    pub product_name_snapshot: String,
    pub product_category_snapshot: String,
    pub warehouse_id: Option<Uuid>,
    pub warehouse_name_snapshot: String,
    pub time_in: DateTime<Utc>,
    pub time_out: Option<DateTime<Utc>>,
    pub weight_deduct_value: f64,
    pub weight_deduct_mode: String,
    pub unit_price: f64,
    pub price_unit: String,
    pub money_deduct_value: f64,
    pub money_deduct_mode: String,
    pub weight_in: f64,
    pub weight_out: f64,
    pub net_weight: f64,
    pub weight_deduct_amount: f64,
    pub remaining_weight: f64,
    pub gross_amount: f64,
    pub money_deduct_amount: f64,
    pub net_amount: f64,
    pub remarks: String,
    pub payment_status: String,
    pub payment_method: String,
    pub payment_reference: String,
    pub paid_at: Option<DateTime<Utc>>,
    pub paid_by: Option<String>,
    pub void_reason: Option<String>,
    pub voided_by: Option<String>,
    pub voided_at: Option<DateTime<Utc>>,
    pub created_by: String,
    pub version: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct ListTicketsQuery {
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub transaction_type: Option<String>,
    pub status: Option<String>,
    pub search: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CloudMarkPaidRequest {
    pub payment_method: String,
    #[serde(default)]
    pub payment_reference: String,
}

fn bangkok_offset() -> FixedOffset {
    FixedOffset::east_opt(7 * 3600).unwrap()
}

fn parse_optional_lower_ts(raw: &Option<String>) -> ServerResult<Option<DateTime<Utc>>> {
    let Some(s) = raw.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let lower = parse_date_lower_bound(s)?;
    let d = NaiveDate::parse_from_str(&lower, "%Y-%m-%d").unwrap();
    Ok(Some(
        bangkok_offset()
            .from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap())
            .single()
            .unwrap()
            .with_timezone(&Utc),
    ))
}

fn parse_optional_upper_ts(raw: &Option<String>) -> ServerResult<Option<DateTime<Utc>>> {
    let Some(s) = raw.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let upper = parse_date_exclusive_upper_bound(s)?;
    let d = NaiveDate::parse_from_str(&upper, "%Y-%m-%d").unwrap();
    Ok(Some(
        bangkok_offset()
            .from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap())
            .single()
            .unwrap()
            .with_timezone(&Utc),
    ))
}

fn map_ticket_row(r: &sqlx::postgres::PgRow) -> CloudWeighTicket {
    CloudWeighTicket {
        id: r.get("id"),
        ticket_no: r.get("ticket_no"),
        queue_code: r.get("queue_code"),
        transaction_type: r.get("transaction_type"),
        status: r.get("status"),
        license_plate: r.get("license_plate"),
        company_id: r.get("company_id"),
        company_code: r.get("company_code"),
        company_name_snapshot: r.get("company_name_snapshot"),
        product_id: r.get("product_id"),
        product_code: r.get("product_code"),
        product_name_snapshot: r.get("product_name_snapshot"),
        product_category_snapshot: r.get("product_category_snapshot"),
        warehouse_id: r.get("warehouse_id"),
        warehouse_name_snapshot: r.get("warehouse_name_snapshot"),
        time_in: r.get("time_in"),
        time_out: r.get("time_out"),
        weight_deduct_value: r.get("weight_deduct_value"),
        weight_deduct_mode: r.get("weight_deduct_mode"),
        unit_price: r.get("unit_price"),
        price_unit: r.get("price_unit"),
        money_deduct_value: r.get("money_deduct_value"),
        money_deduct_mode: r.get("money_deduct_mode"),
        weight_in: r.get("weight_in"),
        weight_out: r.get("weight_out"),
        net_weight: r.get("net_weight"),
        weight_deduct_amount: r.get("weight_deduct_amount"),
        remaining_weight: r.get("remaining_weight"),
        gross_amount: r.get("gross_amount"),
        money_deduct_amount: r.get("money_deduct_amount"),
        net_amount: r.get("net_amount"),
        remarks: r.get("remarks"),
        payment_status: r.get("payment_status"),
        payment_method: r.get("payment_method"),
        payment_reference: r.get("payment_reference"),
        paid_at: r.get("paid_at"),
        paid_by: r.get("paid_by"),
        void_reason: r.get("void_reason"),
        voided_by: r.get("voided_by"),
        voided_at: r.get("voided_at"),
        created_by: r.get("created_by"),
        version: r.get("version"),
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
    }
}

const TICKET_SELECT_COLS: &str = "
    t.id, t.ticket_no, t.queue_code, t.transaction_type, t.status, t.license_plate,
    t.company_id, COALESCE(c.code, '') AS company_code, t.company_name_snapshot,
    t.product_id, COALESCE(p.code, '') AS product_code, t.product_name_snapshot,
    t.product_category_snapshot, t.warehouse_id, t.warehouse_name_snapshot,
    t.time_in, t.time_out,
    t.weight_deduct_value::FLOAT8 AS weight_deduct_value, t.weight_deduct_mode,
    t.unit_price::FLOAT8 AS unit_price, t.price_unit,
    t.money_deduct_value::FLOAT8 AS money_deduct_value, t.money_deduct_mode,
    t.weight_in::FLOAT8 AS weight_in, t.weight_out::FLOAT8 AS weight_out,
    t.net_weight::FLOAT8 AS net_weight, t.weight_deduct_amount::FLOAT8 AS weight_deduct_amount,
    t.remaining_weight::FLOAT8 AS remaining_weight, t.gross_amount::FLOAT8 AS gross_amount,
    t.money_deduct_amount::FLOAT8 AS money_deduct_amount, t.net_amount::FLOAT8 AS net_amount,
    t.remarks, t.payment_status, t.payment_method, t.payment_reference,
    t.paid_at, t.paid_by, t.void_reason, t.voided_by, t.voided_at,
    t.created_by, t.version, t.created_at, t.updated_at
";

pub async fn list_tickets(
    State(state): State<AppState>,
    auth: AuthContext,
    Query(q): Query<ListTicketsQuery>,
) -> ServerResult<Json<Vec<CloudWeighTicket>>> {
    auth.require_any_permission(&["buy.view", "sell.view", "payments.view", "reports.view"])?;

    let can_buy = auth.has_any_permission(&["buy.view", "payments.view", "reports.view"]);
    let can_sell = auth.has_any_permission(&["sell.view", "payments.view", "reports.view"]);

    let requested_tx = q
        .transaction_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(t) = requested_tx {
        validate_transaction_type(t)?;
        if t == "buy" && !can_buy {
            return Err(ServerError::Forbidden("ไม่มีสิทธิ์ดูรายการรับซื้อ".into()));
        }
        if t == "sell" && !can_sell {
            return Err(ServerError::Forbidden("ไม่มีสิทธิ์ดูรายการขายออก".into()));
        }
    }

    let effective_tx: Option<&str> = match (requested_tx, can_buy, can_sell) {
        (Some(t), _, _) => Some(t),
        (None, true, true) => None,
        (None, true, false) => Some("buy"),
        (None, false, true) => Some("sell"),
        (None, false, false) => return Err(ServerError::Forbidden("ไม่มีสิทธิ์ดูรายการบิล".into())),
    };

    let status = q
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(st) = status {
        TicketStatus::from_str(st)?;
    }

    let lower_ts = parse_optional_lower_ts(&q.date_from)?;
    let upper_ts = parse_optional_upper_ts(&q.date_to)?;
    let search_pattern = q
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let limit = q.limit.unwrap_or(200).clamp(1, 5000);
    let offset = q.offset.unwrap_or(0).max(0);

    let sql = format!(
        "SELECT {TICKET_SELECT_COLS}
         FROM weigh_tickets t
         LEFT JOIN companies c ON c.id = t.company_id
         LEFT JOIN products p ON p.id = t.product_id
         WHERE t.mill_id = $1 AND t.deleted_at IS NULL
           AND ($2::TIMESTAMPTZ IS NULL OR t.created_at >= $2)
           AND ($3::TIMESTAMPTZ IS NULL OR t.created_at < $3)
           AND ($4::TEXT IS NULL OR t.transaction_type = $4)
           AND ($5::TEXT IS NULL OR t.status = $5)
           AND ($6::TEXT IS NULL OR
                t.ticket_no ILIKE $6 OR
                t.queue_code ILIKE $6 OR
                t.license_plate ILIKE $6 OR
                t.company_name_snapshot ILIKE $6 OR
                t.product_name_snapshot ILIKE $6)
         ORDER BY t.created_at DESC
         LIMIT $7 OFFSET $8"
    );

    let rows = sqlx::query(&sql)
        .bind(auth.mill_id)
        .bind(lower_ts)
        .bind(upper_ts)
        .bind(effective_tx)
        .bind(status)
        .bind(search_pattern)
        .bind(limit)
        .bind(offset)
        .fetch_all(&state.pool)
        .await?;

    Ok(Json(rows.iter().map(map_ticket_row).collect()))
}

pub async fn get_ticket(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(ticket_id): Path<Uuid>,
) -> ServerResult<Json<CloudWeighTicket>> {
    auth.require_any_permission(&["buy.view", "sell.view", "payments.view", "reports.view"])?;

    let sql = format!(
        "SELECT {TICKET_SELECT_COLS}
         FROM weigh_tickets t
         LEFT JOIN companies c ON c.id = t.company_id
         LEFT JOIN products p ON p.id = t.product_id
         WHERE t.id = $1 AND t.mill_id = $2 AND t.deleted_at IS NULL"
    );

    let row = sqlx::query(&sql)
        .bind(ticket_id)
        .bind(auth.mill_id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| ServerError::NotFound("ไม่พบใบชั่งที่ระบุ".into()))?;

    let ticket = map_ticket_row(&row);
    if ticket.transaction_type == "buy" {
        auth.require_any_permission(&["buy.view", "payments.view", "reports.view"])?;
    } else {
        auth.require_any_permission(&["sell.view", "payments.view", "reports.view"])?;
    }

    Ok(Json(ticket))
}

pub async fn mark_ticket_paid(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(ticket_id): Path<Uuid>,
    Json(req): Json<CloudMarkPaidRequest>,
) -> ServerResult<Json<CloudWeighTicket>> {
    auth.require_permission("payments.pay")?;
    auth.ensure_web_write_allowed(state.config.web_write_enabled)?;
    validate_payment_method(req.payment_method.trim())?;

    let mut tx = state.pool.begin().await?;
    let row = sqlx::query(
        "SELECT status, payment_status, version
         FROM weigh_tickets
         WHERE id = $1 AND mill_id = $2 AND deleted_at IS NULL
         FOR UPDATE",
    )
    .bind(ticket_id)
    .bind(auth.mill_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ServerError::NotFound("ไม่พบใบชั่งที่ระบุ".into()))?;

    let status_str: String = row.get("status");
    let payment_str: String = row.get("payment_status");
    let ticket_status = TicketStatus::from_str(&status_str)?;
    let current_payment = PaymentStatus::from_str(&payment_str)?;

    validate_payment_transition(ticket_status, current_payment, PaymentStatus::Paid, false)?;

    let now = Utc::now();
    let origin = auth.device_id.as_deref().unwrap_or("cloud");

    sqlx::query(
        "UPDATE weigh_tickets
         SET payment_status = 'paid',
             payment_method = $3,
             payment_reference = $4,
             paid_at = $5,
             paid_by = $6,
             version = version + 1,
             updated_at = $5,
             synced_at = $5,
             origin_device_id = $7
         WHERE id = $1 AND mill_id = $2",
    )
    .bind(ticket_id)
    .bind(auth.mill_id)
    .bind(req.payment_method.trim())
    .bind(req.payment_reference.trim())
    .bind(now)
    .bind(&auth.username)
    .bind(origin)
    .execute(&mut *tx)
    .await?;

    let snapshot: serde_json::Value = sqlx::query_scalar(
        "SELECT row_to_json(weigh_tickets.*) FROM weigh_tickets WHERE id = $1 AND mill_id = $2",
    )
    .bind(ticket_id)
    .bind(auth.mill_id)
    .fetch_one(&mut *tx)
    .await?;

    let seq = append_sync_event(
        &mut tx,
        Uuid::now_v7(),
        auth.mill_id,
        "weigh_tickets",
        ticket_id,
        "update",
        &snapshot,
        origin,
    )
    .await?;

    sqlx::query(
        "INSERT INTO audit_logs (id, mill_id, user_id, username, action, entity_type, entity_id, after_json, origin_device_id)
         VALUES ($1, $2, $3, $4, 'MARK_TICKET_PAID', 'weigh_ticket', $5, $6, $7)",
    )
    .bind(Uuid::now_v7())
    .bind(auth.mill_id)
    .bind(auth.user_id)
    .bind(&auth.username)
    .bind(ticket_id.to_string())
    .bind(json!({
        "payment_status": "paid",
        "payment_method": req.payment_method.trim(),
        "payment_reference": req.payment_reference.trim(),
    }))
    .bind(origin)
    .execute(&mut *tx)
    .await?;

    let select_sql = format!(
        "SELECT {TICKET_SELECT_COLS}
         FROM weigh_tickets t
         LEFT JOIN companies c ON c.id = t.company_id
         LEFT JOIN products p ON p.id = t.product_id
         WHERE t.id = $1 AND t.mill_id = $2"
    );
    let updated_row = sqlx::query(&select_sql)
        .bind(ticket_id)
        .bind(auth.mill_id)
        .fetch_one(&mut *tx)
        .await?;

    tx.commit().await?;

    state.broadcaster.notify(auth.mill_id, seq, origin);

    Ok(Json(map_ticket_row(&updated_row)))
}
