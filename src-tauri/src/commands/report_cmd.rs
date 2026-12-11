use chrono::Local;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::security::rbac::require_permission;
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct DashboardSummary {
    pub today_date: String,
    pub today_buy_count: i64,
    pub today_buy_weight: f64,
    pub today_buy_amount: f64,
    pub today_sell_count: i64,
    pub today_sell_weight: f64,
    pub today_sell_amount: f64,
    pub pending_trucks_count: i64,
}

#[derive(Debug, Deserialize)]
pub struct ReportFilter {
    pub date_from: String,
    pub date_to: String,
    pub transaction_type: Option<String>, // None | "buy" | "sell"
}

#[derive(Debug, Serialize)]
pub struct GroupSummaryRow {
    pub label: String,
    pub transaction_type: String,
    pub ticket_count: i64,
    pub total_net_weight: f64,
    pub total_remaining_weight: f64,
    pub total_gross_amount: f64,
    pub total_money_deduct: f64,
    pub total_net_amount: f64,
}

#[derive(Debug, Serialize)]
pub struct ReportSummary {
    pub buy_count: i64,
    pub buy_remaining_weight: f64,
    pub buy_net_amount: f64,
    pub sell_count: i64,
    pub sell_remaining_weight: f64,
    pub sell_net_amount: f64,
    pub by_product: Vec<GroupSummaryRow>,
    pub by_company: Vec<GroupSummaryRow>,
    pub by_day: Vec<GroupSummaryRow>,
}

#[tauri::command]
pub fn get_dashboard_summary(state: State<AppState>) -> AppResult<DashboardSummary> {
    let today = Local::now().format("%Y-%m-%d").to_string();
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "dashboard.view")?;
    }

    let (today_buy_count, today_buy_weight, today_buy_amount): (i64, f64, f64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(remaining_weight), 0), COALESCE(SUM(net_amount), 0)
         FROM weigh_tickets
         WHERE status = 'completed' AND transaction_type = 'buy' AND substr(created_at, 1, 10) = ?1",
        params![today],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;

    let (today_sell_count, today_sell_weight, today_sell_amount): (i64, f64, f64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(remaining_weight), 0), COALESCE(SUM(net_amount), 0)
         FROM weigh_tickets
         WHERE status = 'completed' AND transaction_type = 'sell' AND substr(created_at, 1, 10) = ?1",
        params![today],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;

    let pending_trucks_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM weigh_tickets WHERE status = 'pending_out'",
        [],
        |r| r.get(0),
    )?;

    Ok(DashboardSummary {
        today_date: today,
        today_buy_count,
        today_buy_weight,
        today_buy_amount,
        today_sell_count,
        today_sell_weight,
        today_sell_amount,
        pending_trucks_count,
    })
}

#[tauri::command]
pub fn get_report_summary(state: State<AppState>, filter: ReportFilter) -> AppResult<ReportSummary> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "reports.view")?;
    }

    let (buy_count, buy_remaining_weight, buy_net_amount): (i64, f64, f64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(remaining_weight), 0), COALESCE(SUM(net_amount), 0)
         FROM weigh_tickets
         WHERE status = 'completed' AND transaction_type = 'buy'
           AND substr(created_at, 1, 10) >= ?1 AND substr(created_at, 1, 10) <= ?2",
        params![filter.date_from, filter.date_to],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;

    let (sell_count, sell_remaining_weight, sell_net_amount): (i64, f64, f64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(remaining_weight), 0), COALESCE(SUM(net_amount), 0)
         FROM weigh_tickets
         WHERE status = 'completed' AND transaction_type = 'sell'
           AND substr(created_at, 1, 10) >= ?1 AND substr(created_at, 1, 10) <= ?2",
        params![filter.date_from, filter.date_to],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;

    let type_filter = filter
        .transaction_type
        .as_deref()
        .filter(|t| *t == "buy" || *t == "sell");

    let run_group = |group_expr: &str, order_expr: &str| -> AppResult<Vec<GroupSummaryRow>> {
        let sql = if type_filter.is_some() {
            format!(
                "SELECT {group_expr} AS grp, transaction_type, COUNT(*),
                        COALESCE(SUM(net_weight), 0), COALESCE(SUM(remaining_weight), 0),
                        COALESCE(SUM(gross_amount), 0), COALESCE(SUM(money_deduct_amount), 0),
                        COALESCE(SUM(net_amount), 0)
                 FROM weigh_tickets
                 WHERE status = 'completed'
                   AND substr(created_at, 1, 10) >= ?1 AND substr(created_at, 1, 10) <= ?2
                   AND transaction_type = ?3
                 GROUP BY grp, transaction_type
                 ORDER BY {order_expr}"
            )
        } else {
            format!(
                "SELECT {group_expr} AS grp, transaction_type, COUNT(*),
                        COALESCE(SUM(net_weight), 0), COALESCE(SUM(remaining_weight), 0),
                        COALESCE(SUM(gross_amount), 0), COALESCE(SUM(money_deduct_amount), 0),
                        COALESCE(SUM(net_amount), 0)
                 FROM weigh_tickets
                 WHERE status = 'completed'
                   AND substr(created_at, 1, 10) >= ?1 AND substr(created_at, 1, 10) <= ?2
                 GROUP BY grp, transaction_type
                 ORDER BY {order_expr}"
            )
        };

        let mut stmt = conn.prepare(&sql)?;
        let map_row = |r: &rusqlite::Row| -> rusqlite::Result<GroupSummaryRow> {
            Ok(GroupSummaryRow {
                label: r.get(0)?,
                transaction_type: r.get(1)?,
                ticket_count: r.get(2)?,
                total_net_weight: r.get(3)?,
                total_remaining_weight: r.get(4)?,
                total_gross_amount: r.get(5)?,
                total_money_deduct: r.get(6)?,
                total_net_amount: r.get(7)?,
            })
        };

        let rows = if let Some(tf) = type_filter {
            stmt.query_map(params![filter.date_from, filter.date_to, tf], map_row)?
                .collect::<Result<Vec<_>, _>>()?
        } else {
            stmt.query_map(params![filter.date_from, filter.date_to], map_row)?
                .collect::<Result<Vec<_>, _>>()?
        };
        Ok(rows)
    };

    let by_product = run_group("product_name_snapshot", "SUM(net_amount) DESC")?;
    let by_company = run_group("company_name_snapshot", "SUM(net_amount) DESC")?;
    let by_day = run_group("substr(created_at, 1, 10)", "grp DESC, transaction_type ASC")?;

    Ok(ReportSummary {
        buy_count,
        buy_remaining_weight,
        buy_net_amount,
        sell_count,
        sell_remaining_weight,
        sell_net_amount,
        by_product,
        by_company,
        by_day,
    })
}
