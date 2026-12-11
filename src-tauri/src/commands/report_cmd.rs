use chrono::Local;
use rusqlite::params;
use tauri::State;

use crate::db::{parse_date_exclusive_upper_bound, parse_date_lower_bound};
use crate::error::{AppError, AppResult};
use crate::security::rbac::require_permission;
use crate::state::AppState;

pub use the_rice_core::models::{DashboardSummary, GroupSummaryRow, ReportFilter, ReportSummary};

#[tauri::command]
pub fn get_dashboard_summary(state: State<AppState>) -> AppResult<DashboardSummary> {
    let today = Local::now().format("%Y-%m-%d").to_string();
    let tomorrow = parse_date_exclusive_upper_bound(&today)?;
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "dashboard.view")?;
    }

    let (today_buy_count, today_buy_weight, today_buy_amount): (i64, f64, f64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(remaining_weight), 0), COALESCE(SUM(net_amount), 0)
         FROM weigh_tickets
         WHERE status = 'completed' AND transaction_type = 'buy'
           AND created_at >= ?1 AND created_at < ?2",
        params![today, tomorrow],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;

    let (today_sell_count, today_sell_weight, today_sell_amount): (i64, f64, f64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(remaining_weight), 0), COALESCE(SUM(net_amount), 0)
         FROM weigh_tickets
         WHERE status = 'completed' AND transaction_type = 'sell'
           AND created_at >= ?1 AND created_at < ?2",
        params![today, tomorrow],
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

    let date_start = parse_date_lower_bound(&filter.date_from)?;
    let date_end_excl = parse_date_exclusive_upper_bound(&filter.date_to)?;

    let (buy_count, buy_remaining_weight, buy_net_amount): (i64, f64, f64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(remaining_weight), 0), COALESCE(SUM(net_amount), 0)
         FROM weigh_tickets
         WHERE status = 'completed' AND transaction_type = 'buy'
           AND created_at >= ?1 AND created_at < ?2",
        params![date_start, date_end_excl],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;

    let (sell_count, sell_remaining_weight, sell_net_amount): (i64, f64, f64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(remaining_weight), 0), COALESCE(SUM(net_amount), 0)
         FROM weigh_tickets
         WHERE status = 'completed' AND transaction_type = 'sell'
           AND created_at >= ?1 AND created_at < ?2",
        params![date_start, date_end_excl],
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
                   AND created_at >= ?1 AND created_at < ?2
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
                   AND created_at >= ?1 AND created_at < ?2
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
            stmt.query_map(params![date_start, date_end_excl, tf], map_row)?
                .collect::<Result<Vec<_>, _>>()?
        } else {
            stmt.query_map(params![date_start, date_end_excl], map_row)?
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{open_connection, AppPaths};
    use std::env;
    use std::fs;

    #[test]
    fn test_report_date_range_uses_idx_tickets_type_date() {
        let tmp = env::temp_dir().join(format!(
            "therice_report_idx_test_{}",
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let paths = AppPaths::initialize(tmp.clone()).unwrap();
        let conn = open_connection(&paths.db_path).unwrap();

        let start = parse_date_lower_bound("2026-12-01").unwrap();
        let end_excl = parse_date_exclusive_upper_bound("2026-12-31").unwrap();

        let mut stmt = conn
            .prepare(
                "EXPLAIN QUERY PLAN
                 SELECT COUNT(*), COALESCE(SUM(remaining_weight), 0), COALESCE(SUM(net_amount), 0)
                 FROM weigh_tickets
                 WHERE status = 'completed' AND transaction_type = 'buy'
                   AND created_at >= ?1 AND created_at < ?2",
            )
            .unwrap();

        let plan_lines: Vec<String> = stmt
            .query_map(params![start, end_excl], |r| r.get::<_, String>(3))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();

        assert!(
            plan_lines.iter().any(|l| l.contains("idx_tickets_type_date")),
            "Expected idx_tickets_type_date in report query plan, got: {plan_lines:?}"
        );

        drop(stmt);
        drop(conn);
        let _ = fs::remove_dir_all(tmp);
    }
}
