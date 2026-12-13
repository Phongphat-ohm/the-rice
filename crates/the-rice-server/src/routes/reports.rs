use axum::{
    extract::{Query, State},
    Json,
};
use chrono::{DateTime, FixedOffset, NaiveDate, TimeZone, Utc};
use serde::Deserialize;
use sqlx::Row;
use the_rice_core::{
    models::{DashboardSummary, GroupSummaryRow, ReportSummary},
    validation::{
        parse_date_exclusive_upper_bound, parse_date_lower_bound, validate_transaction_type,
    },
};

use crate::error::{ServerError, ServerResult};
use crate::middleware::auth::AuthContext;
use crate::state::AppState;

const BANGKOK_OFFSET_SECS: i32 = 7 * 3600;

fn bangkok_offset() -> FixedOffset {
    FixedOffset::east_opt(BANGKOK_OFFSET_SECS).expect("valid +07:00 offset")
}

fn bangkok_day_bounds(date_str: &str) -> ServerResult<(DateTime<Utc>, DateTime<Utc>)> {
    let lower_str = parse_date_lower_bound(date_str)?;
    let upper_str = parse_date_exclusive_upper_bound(date_str)?;
    let d1 = NaiveDate::parse_from_str(&lower_str, "%Y-%m-%d")
        .map_err(|_| ServerError::BadRequest("รูปแบบวันที่ไม่ถูกต้อง".into()))?;
    let d2 = NaiveDate::parse_from_str(&upper_str, "%Y-%m-%d")
        .map_err(|_| ServerError::BadRequest("รูปแบบวันที่ไม่ถูกต้อง".into()))?;
    let tz = bangkok_offset();
    let start = tz
        .from_local_datetime(&d1.and_hms_opt(0, 0, 0).unwrap())
        .single()
        .unwrap()
        .with_timezone(&Utc);
    let end = tz
        .from_local_datetime(&d2.and_hms_opt(0, 0, 0).unwrap())
        .single()
        .unwrap()
        .with_timezone(&Utc);
    Ok((start, end))
}

fn bangkok_range_bounds(
    date_from: &str,
    date_to: &str,
) -> ServerResult<(DateTime<Utc>, DateTime<Utc>)> {
    let (start, _) = bangkok_day_bounds(date_from)?;
    let (_, end) = bangkok_day_bounds(date_to)?;
    if start >= end {
        return Err(ServerError::BadRequest(
            "วันที่เริ่มต้นต้องไม่มากกว่าวันที่สิ้นสุด".into(),
        ));
    }
    Ok((start, end))
}

pub async fn get_dashboard(
    State(state): State<AppState>,
    auth: AuthContext,
) -> ServerResult<Json<DashboardSummary>> {
    auth.require_permission("dashboard.view")?;

    let today_bkk = Utc::now()
        .with_timezone(&bangkok_offset())
        .format("%Y-%m-%d")
        .to_string();
    let (start_utc, end_utc) = bangkok_day_bounds(&today_bkk)?;

    let buy_row = sqlx::query(
        "SELECT COUNT(*) AS cnt,
                COALESCE(SUM(remaining_weight), 0)::FLOAT8 AS w,
                COALESCE(SUM(net_amount), 0)::FLOAT8 AS amt
         FROM weigh_tickets
         WHERE mill_id = $1 AND deleted_at IS NULL
           AND transaction_type = 'buy' AND status = 'completed'
           AND created_at >= $2 AND created_at < $3",
    )
    .bind(auth.mill_id)
    .bind(start_utc)
    .bind(end_utc)
    .fetch_one(&state.pool)
    .await?;

    let sell_row = sqlx::query(
        "SELECT COUNT(*) AS cnt,
                COALESCE(SUM(remaining_weight), 0)::FLOAT8 AS w,
                COALESCE(SUM(net_amount), 0)::FLOAT8 AS amt
         FROM weigh_tickets
         WHERE mill_id = $1 AND deleted_at IS NULL
           AND transaction_type = 'sell' AND status = 'completed'
           AND created_at >= $2 AND created_at < $3",
    )
    .bind(auth.mill_id)
    .bind(start_utc)
    .bind(end_utc)
    .fetch_one(&state.pool)
    .await?;

    let pending_trucks_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)
         FROM weigh_tickets
         WHERE mill_id = $1 AND deleted_at IS NULL AND status = 'pending_out'",
    )
    .bind(auth.mill_id)
    .fetch_one(&state.pool)
    .await?;

    Ok(Json(DashboardSummary {
        today_date: today_bkk,
        today_buy_count: buy_row.get("cnt"),
        today_buy_weight: buy_row.get("w"),
        today_buy_amount: buy_row.get("amt"),
        today_sell_count: sell_row.get("cnt"),
        today_sell_weight: sell_row.get("w"),
        today_sell_amount: sell_row.get("amt"),
        pending_trucks_count,
    }))
}

#[derive(Debug, Deserialize)]
pub struct ReportQuery {
    pub date_from: String,
    pub date_to: String,
    pub transaction_type: Option<String>,
}

pub async fn get_reports(
    State(state): State<AppState>,
    auth: AuthContext,
    Query(q): Query<ReportQuery>,
) -> ServerResult<Json<ReportSummary>> {
    auth.require_permission("reports.view")?;

    let tx_type = q
        .transaction_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(t) = tx_type {
        validate_transaction_type(t)?;
    }

    let (start_utc, end_utc) = bangkok_range_bounds(&q.date_from, &q.date_to)?;

    let totals_rows = sqlx::query(
        "SELECT transaction_type,
                COUNT(*) AS cnt,
                COALESCE(SUM(remaining_weight), 0)::FLOAT8 AS w,
                COALESCE(SUM(net_amount), 0)::FLOAT8 AS amt
         FROM weigh_tickets
         WHERE mill_id = $1 AND deleted_at IS NULL AND status = 'completed'
           AND created_at >= $2 AND created_at < $3
           AND ($4::TEXT IS NULL OR transaction_type = $4)
         GROUP BY transaction_type",
    )
    .bind(auth.mill_id)
    .bind(start_utc)
    .bind(end_utc)
    .bind(tx_type)
    .fetch_all(&state.pool)
    .await?;

    let mut buy_count = 0i64;
    let mut buy_remaining_weight = 0.0f64;
    let mut buy_net_amount = 0.0f64;
    let mut sell_count = 0i64;
    let mut sell_remaining_weight = 0.0f64;
    let mut sell_net_amount = 0.0f64;

    for r in totals_rows {
        let t: String = r.get("transaction_type");
        if t == "buy" {
            buy_count = r.get("cnt");
            buy_remaining_weight = r.get("w");
            buy_net_amount = r.get("amt");
        } else if t == "sell" {
            sell_count = r.get("cnt");
            sell_remaining_weight = r.get("w");
            sell_net_amount = r.get("amt");
        }
    }

    let by_product = query_group_summary(
        &state.pool,
        auth.mill_id,
        start_utc,
        end_utc,
        tx_type,
        "product_name_snapshot",
        "total_net_amount DESC",
    )
    .await?;

    let by_company = query_group_summary(
        &state.pool,
        auth.mill_id,
        start_utc,
        end_utc,
        tx_type,
        "company_name_snapshot",
        "total_net_amount DESC",
    )
    .await?;

    let by_day = query_group_summary(
        &state.pool,
        auth.mill_id,
        start_utc,
        end_utc,
        tx_type,
        "to_char(created_at AT TIME ZONE 'Asia/Bangkok', 'YYYY-MM-DD')",
        "label ASC",
    )
    .await?;

    Ok(Json(ReportSummary {
        buy_count,
        buy_remaining_weight,
        buy_net_amount,
        sell_count,
        sell_remaining_weight,
        sell_net_amount,
        by_product,
        by_company,
        by_day,
    }))
}

async fn query_group_summary(
    pool: &sqlx::PgPool,
    mill_id: uuid::Uuid,
    start_utc: DateTime<Utc>,
    end_utc: DateTime<Utc>,
    tx_type: Option<&str>,
    label_expr: &str,
    order_expr: &str,
) -> ServerResult<Vec<GroupSummaryRow>> {
    let sql = format!(
        "SELECT {label_expr} AS label,
                transaction_type,
                COUNT(*) AS ticket_count,
                COALESCE(SUM(net_weight), 0)::FLOAT8 AS total_net_weight,
                COALESCE(SUM(remaining_weight), 0)::FLOAT8 AS total_remaining_weight,
                COALESCE(SUM(gross_amount), 0)::FLOAT8 AS total_gross_amount,
                COALESCE(SUM(money_deduct_amount), 0)::FLOAT8 AS total_money_deduct,
                COALESCE(SUM(net_amount), 0)::FLOAT8 AS total_net_amount
         FROM weigh_tickets
         WHERE mill_id = $1 AND deleted_at IS NULL AND status = 'completed'
           AND created_at >= $2 AND created_at < $3
           AND ($4::TEXT IS NULL OR transaction_type = $4)
         GROUP BY label, transaction_type
         ORDER BY {order_expr}"
    );

    let rows = sqlx::query(&sql)
        .bind(mill_id)
        .bind(start_utc)
        .bind(end_utc)
        .bind(tx_type)
        .fetch_all(pool)
        .await?;

    Ok(rows
        .into_iter()
        .map(|r| GroupSummaryRow {
            label: r.get("label"),
            transaction_type: r.get("transaction_type"),
            ticket_count: r.get("ticket_count"),
            total_net_weight: r.get("total_net_weight"),
            total_remaining_weight: r.get("total_remaining_weight"),
            total_gross_amount: r.get("total_gross_amount"),
            total_money_deduct: r.get("total_money_deduct"),
            total_net_amount: r.get("total_net_amount"),
        })
        .collect())
}
