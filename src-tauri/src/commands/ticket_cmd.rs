use chrono::Local;
use rusqlite::{params, Connection, Row};
use tauri::State;
use the_rice_core::sync_rules::{
    validate_payment_transition, validate_ticket_transition, PaymentStatus, TicketStatus,
};
use the_rice_core::validation::{
    normalize_queue_code_query, validate_complete_ticket_request, validate_payment_method,
    validate_transaction_type,
};

use crate::commands::warehouse_cmd::record_stock_movement;
use crate::db::{
    active_station_code, next_queue_code_in, next_ticket_number_in, outbox,
    parse_date_exclusive_upper_bound, parse_date_lower_bound, with_transaction, write_audit_log,
};
use crate::domain::calculator::{
    calculate_ticket, CalculationInput, MoneyDeductMode, PriceUnit, RoundingMode, WeightDeductMode,
};
use crate::error::{AppError, AppResult};
use crate::security::auth::SessionUser;
use crate::security::rbac::{
    permission_label, require_active_auth, require_any_permission, require_permission,
};
use crate::state::AppState;

pub use the_rice_core::models::{
    CompleteTicketRequest, MarkPaidRequest, SavePendingTicketRequest, TicketFilter, WeighTicket,
};

fn map_ticket(r: &Row) -> rusqlite::Result<WeighTicket> {
    Ok(WeighTicket {
        id: r.get(0)?,
        ticket_no: r.get(1)?,
        queue_code: r.get(2)?,
        transaction_type: r.get(3)?,
        status: r.get(4)?,
        license_plate: r.get(5)?,
        company_id: r.get(6)?,
        company_code: r.get(7)?,
        company_name_snapshot: r.get(8)?,
        product_id: r.get(9)?,
        product_code: r.get(10)?,
        product_name_snapshot: r.get(11)?,
        product_category_snapshot: r.get(12)?,
        warehouse_id: r.get(13)?,
        warehouse_name_snapshot: r.get(14)?,
        time_in: r.get(15)?,
        time_out: r.get(16)?,
        weight_deduct_value: r.get(17)?,
        weight_deduct_mode: r.get(18)?,
        unit_price: r.get(19)?,
        price_unit: r.get(20)?,
        money_deduct_value: r.get(21)?,
        money_deduct_mode: r.get(22)?,
        weight_in: r.get(23)?,
        weight_out: r.get(24)?,
        net_weight: r.get(25)?,
        weight_deduct_amount: r.get(26)?,
        remaining_weight: r.get(27)?,
        gross_amount: r.get(28)?,
        money_deduct_amount: r.get(29)?,
        net_amount: r.get(30)?,
        remarks: r.get(31)?,
        payment_status: r.get(32)?,
        payment_method: r.get(33)?,
        payment_reference: r.get(34)?,
        paid_at: r.get(35)?,
        paid_by: r.get(36)?,
        void_reason: r.get(37)?,
        voided_by: r.get(38)?,
        voided_at: r.get(39)?,
        created_by: r.get(40)?,
        created_at: r.get(41)?,
        updated_at: r.get(42)?,
    })
}

const TICKET_SELECT: &str = "
    SELECT t.id, t.ticket_no, t.queue_code, t.transaction_type, t.status, t.license_plate,
           t.company_id, COALESCE(c.code, ''), t.company_name_snapshot,
           t.product_id, COALESCE(p.code, ''), t.product_name_snapshot, t.product_category_snapshot,
           t.warehouse_id, t.warehouse_name_snapshot,
           t.time_in, t.time_out, t.weight_deduct_value, t.weight_deduct_mode,
           t.unit_price, t.price_unit, t.money_deduct_value, t.money_deduct_mode,
           t.weight_in, t.weight_out, t.net_weight, t.weight_deduct_amount, t.remaining_weight,
           t.gross_amount, t.money_deduct_amount, t.net_amount, t.remarks,
           t.payment_status, t.payment_method, t.payment_reference, t.paid_at, t.paid_by,
           t.void_reason, t.voided_by, t.voided_at, t.created_by, t.created_at, t.updated_at
    FROM weigh_tickets t
    LEFT JOIN companies c ON c.id = t.company_id
    LEFT JOIN products p ON p.id = t.product_id
";

fn load_ticket_by_id(conn: &Connection, id: i64) -> AppResult<WeighTicket> {
    let sql = format!("{TICKET_SELECT} WHERE t.id = ?1");
    conn.query_row(&sql, params![id], map_ticket)
        .map_err(|_| AppError::NotFound(format!("ไม่พบใบเสร็จรหัส {id}")))
}

fn get_rounding_mode(conn: &Connection) -> RoundingMode {
    let val: String = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'rounding_mode'",
            [],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| "two_decimals".to_string());
    RoundingMode::from_str(&val)
}

#[tauri::command]
pub fn save_pending_ticket(
    state: State<AppState>,
    req: SavePendingTicketRequest,
) -> AppResult<WeighTicket> {
    validate_transaction_type(&req.transaction_type)?;
    let perm = if req.transaction_type == "buy" {
        "buy.create"
    } else {
        "sell.create"
    };

    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, perm)?
    };

    if req.license_plate.trim().is_empty() {
        return Err(AppError::Validation("กรุณากรอกทะเบียนรถ".into()));
    }
    if req.company_name.trim().is_empty() || req.product_name.trim().is_empty() {
        return Err(AppError::Validation("กรุณาเลือกบริษัทและสินค้า".into()));
    }
    if req.warehouse_id.is_none() {
        return Err(AppError::Validation("กรุณาเลือกโกดัง / คลังสินค้า".into()));
    }
    if req.weight_in <= 0.0 {
        return Err(AppError::Validation("น้ำหนักเข้าต้องมากกว่า 0 กก.".into()));
    }

    WeightDeductMode::from_str(&req.weight_deduct_mode)?;
    PriceUnit::from_str(&req.price_unit)?;
    MoneyDeductMode::from_str(&req.money_deduct_mode)?;

    let ticket = with_transaction(&mut conn, &state.paths.logs_dir, "SAVE_PENDING_TICKET", &user.username, |tx| {
        let station_code = active_station_code(tx);
        let ticket_no =
            next_ticket_number_in(tx, &req.transaction_type, station_code.as_deref())?;
        let queue_code = next_queue_code_in(tx, station_code.as_deref())?;
        let now = Local::now().to_rfc3339();
        let time_in = req
            .time_in
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| now.clone());

        tx.execute(
            "INSERT INTO weigh_tickets (
                ticket_no, queue_code, transaction_type, status, license_plate,
                company_id, company_name_snapshot, product_id, product_name_snapshot, product_category_snapshot,
                warehouse_id, warehouse_name_snapshot,
                time_in, time_out, weight_deduct_value, weight_deduct_mode,
                unit_price, price_unit, money_deduct_value, money_deduct_mode,
                weight_in, weight_out, net_weight, weight_deduct_amount, remaining_weight,
                gross_amount, money_deduct_amount, net_amount, remarks,
                created_by, created_at, updated_at
            ) VALUES (
                ?1, ?2, ?3, 'pending_out', ?4,
                ?5, ?6, ?7, ?8, ?9,
                ?10, ?11,
                ?12, NULL, ?13, ?14,
                ?15, ?16, ?17, ?18,
                ?19, 0, 0, 0, 0,
                0, 0, 0, ?20,
                ?21, ?22, ?22
            )",
            params![
                ticket_no,
                queue_code,
                req.transaction_type,
                req.license_plate.trim(),
                req.company_id,
                req.company_name.trim(),
                req.product_id,
                req.product_name.trim(),
                req.product_category.trim(),
                req.warehouse_id,
                req.warehouse_name.trim(),
                time_in,
                req.weight_deduct_value,
                req.weight_deduct_mode,
                req.unit_price,
                req.price_unit,
                req.money_deduct_value,
                req.money_deduct_mode,
                req.weight_in,
                req.remarks.trim(),
                user.full_name,
                now
            ],
        )?;

        let id = tx.last_insert_rowid();
        outbox::enqueue_weigh_ticket(tx, id, "insert")?;
        let ticket = load_ticket_by_id(tx, id)?;
        write_audit_log(
            tx,
            &user,
            "CREATE_PENDING_TICKET",
            "weigh_ticket",
            &ticket.ticket_no,
            None,
            serde_json::to_string(&ticket).ok(),
        )?;

        Ok(ticket)
    })?;
    state.notify_sync();
    Ok(ticket)
}

#[tauri::command]
pub fn complete_ticket(
    state: State<AppState>,
    req: CompleteTicketRequest,
) -> AppResult<WeighTicket> {
    let (wd_mode, p_unit, md_mode) = validate_complete_ticket_request(&req)?;
    let perm = if req.transaction_type == "buy" {
        "buy.create"
    } else {
        "sell.create"
    };

    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, perm)?
    };

    let completed = with_transaction(&mut conn, &state.paths.logs_dir, "COMPLETE_TICKET", &user.username, |tx| {
        let rounding_mode = get_rounding_mode(tx);

        let calc = calculate_ticket(&CalculationInput {
            weight_in: req.weight_in,
            weight_out: req.weight_out,
            weight_deduct_value: req.weight_deduct_value,
            weight_deduct_mode: wd_mode,
            unit_price: req.unit_price,
            price_unit: p_unit,
            money_deduct_value: req.money_deduct_value,
            money_deduct_mode: md_mode,
            rounding_mode,
        })?;

        if calc.net_weight <= 0.0 {
            return Err(AppError::Validation("น้ำหนักสุทธิต้องมากกว่า 0 กก.".into()));
        }

        let now = Local::now().to_rfc3339();
        let time_in = req
            .time_in
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| now.clone());
        let time_out = req
            .time_out
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| now.clone());

        let id = if let Some(existing_id) = req.ticket_id {
            let before = load_ticket_by_id(tx, existing_id)?;
            if before.transaction_type != req.transaction_type {
                return Err(AppError::Forbidden(
                    "ประเภทบิลไม่ตรงกับรายการรอชั่งที่เลือก".into(),
                ));
            }
            let current_status = TicketStatus::from_str(&before.status)?;
            validate_ticket_transition(current_status, TicketStatus::Completed)?;

            tx.execute(
                "UPDATE weigh_tickets SET
                    status = 'completed',
                    license_plate = ?1,
                    company_id = ?2,
                    company_name_snapshot = ?3,
                    product_id = ?4,
                    product_name_snapshot = ?5,
                    product_category_snapshot = ?6,
                    warehouse_id = ?7,
                    warehouse_name_snapshot = ?8,
                    time_in = ?9,
                    time_out = ?10,
                    weight_deduct_value = ?11,
                    weight_deduct_mode = ?12,
                    unit_price = ?13,
                    price_unit = ?14,
                    money_deduct_value = ?15,
                    money_deduct_mode = ?16,
                    weight_in = ?17,
                    weight_out = ?18,
                    net_weight = ?19,
                    weight_deduct_amount = ?20,
                    remaining_weight = ?21,
                    gross_amount = ?22,
                    money_deduct_amount = ?23,
                    net_amount = ?24,
                    remarks = ?25,
                    updated_at = ?26
                 WHERE id = ?27",
                params![
                    req.license_plate.trim(),
                    req.company_id,
                    req.company_name.trim(),
                    req.product_id,
                    req.product_name.trim(),
                    req.product_category.trim(),
                    req.warehouse_id,
                    req.warehouse_name.trim(),
                    time_in,
                    time_out,
                    req.weight_deduct_value,
                    wd_mode.as_str(),
                    req.unit_price,
                    p_unit.as_str(),
                    req.money_deduct_value,
                    md_mode.as_str(),
                    req.weight_in,
                    req.weight_out,
                    calc.net_weight,
                    calc.weight_deduct_amount,
                    calc.remaining_weight,
                    calc.gross_amount,
                    calc.money_deduct_amount,
                    calc.net_amount,
                    req.remarks.trim(),
                    now,
                    existing_id
                ],
            )?;

            let after = load_ticket_by_id(tx, existing_id)?;
            write_audit_log(
                tx,
                &user,
                "COMPLETE_PENDING_TICKET",
                "weigh_ticket",
                &after.ticket_no,
                serde_json::to_string(&before).ok(),
                serde_json::to_string(&after).ok(),
            )?;
            existing_id
        } else {
            let station_code = active_station_code(tx);
            let ticket_no =
                next_ticket_number_in(tx, &req.transaction_type, station_code.as_deref())?;
            tx.execute(
                "INSERT INTO weigh_tickets (
                    ticket_no, transaction_type, status, license_plate,
                    company_id, company_name_snapshot, product_id, product_name_snapshot, product_category_snapshot,
                    warehouse_id, warehouse_name_snapshot,
                    time_in, time_out, weight_deduct_value, weight_deduct_mode,
                    unit_price, price_unit, money_deduct_value, money_deduct_mode,
                    weight_in, weight_out, net_weight, weight_deduct_amount, remaining_weight,
                    gross_amount, money_deduct_amount, net_amount, remarks,
                    created_by, created_at, updated_at
                ) VALUES (
                    ?1, ?2, 'completed', ?3,
                    ?4, ?5, ?6, ?7, ?8,
                    ?9, ?10,
                    ?11, ?12, ?13, ?14,
                    ?15, ?16, ?17, ?18,
                    ?19, ?20, ?21, ?22, ?23,
                    ?24, ?25, ?26, ?27,
                    ?28, ?29, ?29
                )",
                params![
                    ticket_no,
                    req.transaction_type,
                    req.license_plate.trim(),
                    req.company_id,
                    req.company_name.trim(),
                    req.product_id,
                    req.product_name.trim(),
                    req.product_category.trim(),
                    req.warehouse_id,
                    req.warehouse_name.trim(),
                    time_in,
                    time_out,
                    req.weight_deduct_value,
                    wd_mode.as_str(),
                    req.unit_price,
                    p_unit.as_str(),
                    req.money_deduct_value,
                    md_mode.as_str(),
                    req.weight_in,
                    req.weight_out,
                    calc.net_weight,
                    calc.weight_deduct_amount,
                    calc.remaining_weight,
                    calc.gross_amount,
                    calc.money_deduct_amount,
                    calc.net_amount,
                    req.remarks.trim(),
                    user.full_name,
                    now
                ],
            )?;
            let new_id = tx.last_insert_rowid();
            let after = load_ticket_by_id(tx, new_id)?;
            write_audit_log(
                tx,
                &user,
                "CREATE_COMPLETED_TICKET",
                "weigh_ticket",
                &after.ticket_no,
                None,
                serde_json::to_string(&after).ok(),
            )?;
            new_id
        };

        let op = if req.ticket_id.is_some() { "update" } else { "insert" };
        outbox::enqueue_weigh_ticket(tx, id, op)?;

        let completed = load_ticket_by_id(tx, id)?;

        if let Some(wh_id) = completed.warehouse_id {
            let (mv_type, signed_qty, note) = if completed.transaction_type == "buy" {
                ("in", completed.remaining_weight, "รับซื้อเข้าคลังอัตโนมัติ")
            } else {
                ("out", -completed.remaining_weight, "ตัดสต็อกขายออกอัตโนมัติ")
            };
            record_stock_movement(
                tx,
                wh_id,
                &completed.warehouse_name_snapshot,
                completed.product_id,
                &completed.product_name_snapshot,
                &completed.product_category_snapshot,
                mv_type,
                signed_qty,
                &completed.ticket_no,
                note,
                &user.full_name,
            )?;
        }

        Ok(completed)
    })?;
    state.notify_sync();
    Ok(completed)
}

#[tauri::command]
pub fn list_pending_tickets(
    state: State<AppState>,
    transaction_type: Option<String>,
) -> AppResult<Vec<WeighTicket>> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let scoped_tt = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        match transaction_type.as_deref() {
            Some("buy") => {
                require_any_permission(&conn, &session, &["buy.view", "buy.create", "dashboard.view"])?;
                Some("buy".to_string())
            }
            Some("sell") => {
                require_any_permission(&conn, &session, &["sell.view", "sell.create", "dashboard.view"])?;
                Some("sell".to_string())
            }
            _ => {
                let actor = require_any_permission(
                    &conn,
                    &session,
                    &["dashboard.view", "buy.view", "sell.view", "buy.create", "sell.create"],
                )?;
                let has = |k: &str| actor.is_super_admin || actor.permissions.iter().any(|p| p == k);
                let can_buy = has("buy.view") || has("buy.create");
                let can_sell = has("sell.view") || has("sell.create");
                if has("dashboard.view") || (can_buy && can_sell) {
                    None
                } else if can_buy {
                    Some("buy".to_string())
                } else {
                    Some("sell".to_string())
                }
            }
        }
    };
    let list = if let Some(tt) = scoped_tt {
        let sql = format!(
            "{TICKET_SELECT} WHERE t.status = 'pending_out' AND t.transaction_type = ?1 ORDER BY t.created_at DESC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let res = stmt.query_map(params![tt], map_ticket)?
            .collect::<Result<Vec<_>, _>>()?;
        res
    } else {
        let sql = format!("{TICKET_SELECT} WHERE t.status = 'pending_out' ORDER BY t.created_at DESC");
        let mut stmt = conn.prepare(&sql)?;
        let res = stmt.query_map([], map_ticket)?
            .collect::<Result<Vec<_>, _>>()?;
        res
    };
    Ok(list)
}

pub(crate) fn build_list_tickets_query(
    filter: &TicketFilter,
) -> AppResult<(String, Vec<rusqlite::types::Value>)> {
    let mut conditions = Vec::new();
    let mut bound: Vec<rusqlite::types::Value> = Vec::new();

    if let Some(df) = filter.date_from.as_deref().filter(|s| !s.trim().is_empty()) {
        let lower = parse_date_lower_bound(df)?;
        conditions.push(format!("t.created_at >= ?{}", bound.len() + 1));
        bound.push(rusqlite::types::Value::Text(lower));
    }
    if let Some(dt) = filter.date_to.as_deref().filter(|s| !s.trim().is_empty()) {
        let upper_excl = parse_date_exclusive_upper_bound(dt)?;
        conditions.push(format!("t.created_at < ?{}", bound.len() + 1));
        bound.push(rusqlite::types::Value::Text(upper_excl));
    }
    if let Some(tt) = filter
        .transaction_type
        .as_deref()
        .filter(|s| *s == "buy" || *s == "sell")
    {
        conditions.push(format!("t.transaction_type = ?{}", bound.len() + 1));
        bound.push(rusqlite::types::Value::Text(tt.to_string()));
    }
    if let Some(st) = filter
        .status
        .as_deref()
        .filter(|s| *s == "pending_out" || *s == "completed" || *s == "voided")
    {
        conditions.push(format!("t.status = ?{}", bound.len() + 1));
        bound.push(rusqlite::types::Value::Text(st.to_string()));
    }
    if let Some(q) = filter.search.as_deref().filter(|s| !s.trim().is_empty()) {
        let like = format!("%{}%", q.trim());
        let p = bound.len() + 1;
        conditions.push(format!(
            "(t.ticket_no LIKE ?{p} OR t.license_plate LIKE ?{p} OR t.company_name_snapshot LIKE ?{p} OR t.product_name_snapshot LIKE ?{p})"
        ));
        bound.push(rusqlite::types::Value::Text(like));
    }

    let where_clause = if conditions.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conditions.join(" AND "))
    };
    let limit = filter.limit.unwrap_or(500).clamp(1, 5000);
    let offset = filter.offset.unwrap_or(0).max(0);
    let lim_idx = bound.len() + 1;
    let off_idx = bound.len() + 2;
    bound.push(rusqlite::types::Value::Integer(limit));
    bound.push(rusqlite::types::Value::Integer(offset));

    let sql = format!(
        "{TICKET_SELECT}{where_clause} ORDER BY t.created_at DESC LIMIT ?{lim_idx} OFFSET ?{off_idx}"
    );
    Ok((sql, bound))
}

pub(crate) fn query_tickets(conn: &Connection, filter: &TicketFilter) -> AppResult<Vec<WeighTicket>> {
    let (sql, bound) = build_list_tickets_query(filter)?;
    let mut stmt = conn.prepare(&sql)?;
    let refs: Vec<&dyn rusqlite::ToSql> = bound.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
    let list = stmt
        .query_map(refs.as_slice(), map_ticket)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(list)
}

#[tauri::command]
pub fn list_tickets(state: State<AppState>, mut filter: TicketFilter) -> AppResult<Vec<WeighTicket>> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        match filter.transaction_type.as_deref() {
            Some("buy") => {
                require_any_permission(
                    &conn,
                    &session,
                    &["buy.view", "payments.view", "reports.view", "dashboard.view"],
                )?;
            }
            Some("sell") => {
                require_any_permission(
                    &conn,
                    &session,
                    &["sell.view", "payments.view", "reports.view", "dashboard.view"],
                )?;
            }
            _ => {
                let actor = require_any_permission(
                    &conn,
                    &session,
                    &["dashboard.view", "payments.view", "reports.view", "buy.view", "sell.view"],
                )?;
                let has = |k: &str| actor.is_super_admin || actor.permissions.iter().any(|p| p == k);
                let cross_type = has("dashboard.view")
                    || has("payments.view")
                    || has("reports.view")
                    || (has("buy.view") && has("sell.view"));
                if !cross_type {
                    if has("buy.view") {
                        filter.transaction_type = Some("buy".to_string());
                    } else {
                        filter.transaction_type = Some("sell".to_string());
                    }
                }
            }
        }
    }
    query_tickets(&conn, &filter)
}

#[tauri::command]
pub fn get_ticket(state: State<AppState>, ticket_id: i64) -> AppResult<WeighTicket> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let access = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        let (_, access) = require_active_auth(&conn, &session)?;
        access
    };
    if !access.has_any_permission(&[
        "buy.view",
        "sell.view",
        "payments.view",
        "dashboard.view",
        "reports.view",
    ]) {
        return Err(AppError::Forbidden(permission_label("buy.view").to_string()));
    }
    let ticket = load_ticket_by_id(&conn, ticket_id)?;
    let primary = if ticket.transaction_type == "buy" {
        "buy.view"
    } else {
        "sell.view"
    };
    if !access.has_any_permission(&[primary, "payments.view", "dashboard.view", "reports.view"]) {
        return Err(AppError::Forbidden(permission_label(primary).to_string()));
    }
    Ok(ticket)
}

#[tauri::command]
pub fn find_pending_by_code(
    state: State<AppState>,
    code: String,
    transaction_type: Option<String>,
) -> AppResult<WeighTicket> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let scoped_tt = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        match transaction_type.as_deref() {
            Some("buy") => {
                require_any_permission(&conn, &session, &["buy.view", "buy.create"])?;
                Some("buy".to_string())
            }
            Some("sell") => {
                require_any_permission(&conn, &session, &["sell.view", "sell.create"])?;
                Some("sell".to_string())
            }
            _ => {
                let actor = require_any_permission(
                    &conn,
                    &session,
                    &["buy.view", "sell.view", "buy.create", "sell.create"],
                )?;
                let has = |k: &str| actor.is_super_admin || actor.permissions.iter().any(|p| p == k);
                let can_buy = has("buy.view") || has("buy.create");
                let can_sell = has("sell.view") || has("sell.create");
                if can_buy && can_sell {
                    None
                } else if can_buy {
                    Some("buy".to_string())
                } else {
                    Some("sell".to_string())
                }
            }
        }
    };

    query_pending_by_code(&conn, &code, scoped_tt)
}

/// Looks up a `pending_out` ticket by queue code (`1`, `Q001`, `S1-Q001`),
/// ticket number or licence plate. An exact queue-code match wins over a
/// station-agnostic match, so `S2-Q001` typed in full never returns `S1-Q001`.
pub(crate) fn query_pending_by_code(
    conn: &Connection,
    code: &str,
    transaction_type: Option<String>,
) -> AppResult<WeighTicket> {
    let raw = code.trim();
    if raw.is_empty() {
        return Err(AppError::Validation("กรุณากรอกหรือสแกนรหัสบัตรคิว".into()));
    }

    // Normalize numeric shorthand e.g. "1" -> "Q001" and strip a station
    // prefix e.g. "S1-Q001" -> "Q001" so stamped queue slips stay findable.
    let normalized_q = normalize_queue_code_query(raw);

    let raw_upper = raw.to_uppercase();
    let res = if let Some(tt) = transaction_type.filter(|s| s == "buy" || s == "sell") {
        let sql = format!(
            "{TICKET_SELECT} WHERE t.status = 'pending_out' AND t.transaction_type = ?1
             AND (UPPER(t.queue_code) = ?2 OR UPPER(t.queue_code) LIKE '%-' || ?2
                  OR UPPER(t.queue_code) = ?3 OR UPPER(t.ticket_no) = ?3 OR UPPER(t.license_plate) = ?3)
             ORDER BY CASE WHEN UPPER(t.queue_code) = ?3 THEN 0 ELSE 1 END, t.created_at DESC LIMIT 1"
        );
        conn.query_row(&sql, params![tt, normalized_q, raw_upper], map_ticket)
    } else {
        let sql = format!(
            "{TICKET_SELECT} WHERE t.status = 'pending_out'
             AND (UPPER(t.queue_code) = ?1 OR UPPER(t.queue_code) LIKE '%-' || ?1
                  OR UPPER(t.queue_code) = ?2 OR UPPER(t.ticket_no) = ?2 OR UPPER(t.license_plate) = ?2)
             ORDER BY CASE WHEN UPPER(t.queue_code) = ?2 THEN 0 ELSE 1 END, t.created_at DESC LIMIT 1"
        );
        conn.query_row(&sql, params![normalized_q, raw_upper], map_ticket)
    };

    res.map_err(|_| AppError::NotFound(format!("ไม่พบรถค้างชั่งสำหรับรหัส \"{raw}\"")))
}

#[tauri::command]
pub fn find_completed_by_code(state: State<AppState>, code: String) -> AppResult<WeighTicket> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let scoped_tt = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        let actor = require_any_permission(&conn, &session, &["payments.view", "buy.view", "sell.view"])?;
        let has = |k: &str| actor.is_super_admin || actor.permissions.iter().any(|p| p == k);
        if has("payments.view") || (has("buy.view") && has("sell.view")) {
            None
        } else if has("buy.view") {
            Some("buy".to_string())
        } else {
            Some("sell".to_string())
        }
    };

    let raw = code.trim();
    if raw.is_empty() {
        return Err(AppError::Validation("กรุณากรอกรหัสบิล เลขคิว หรือทะเบียนรถ".into()));
    }

    // Strip station prefix e.g. "S1-Q001" -> "Q001" so searches stay consistent.
    let normalized_q = normalize_queue_code_query(raw);

    let raw_upper = raw.to_uppercase();
    let res = if let Some(tt) = scoped_tt {
        let sql = format!(
            "{TICKET_SELECT} WHERE t.status = 'completed' AND t.transaction_type = ?3
             AND (UPPER(t.ticket_no) = ?1 OR UPPER(t.queue_code) = ?2 OR UPPER(t.queue_code) LIKE '%-' || ?2
                  OR UPPER(t.queue_code) = ?1 OR UPPER(t.license_plate) = ?1)
             ORDER BY CASE WHEN UPPER(t.queue_code) = ?1 THEN 0 ELSE 1 END, t.created_at DESC LIMIT 1"
        );
        conn.query_row(&sql, params![raw_upper, normalized_q, tt], map_ticket)
    } else {
        let sql = format!(
            "{TICKET_SELECT} WHERE t.status = 'completed'
             AND (UPPER(t.ticket_no) = ?1 OR UPPER(t.queue_code) = ?2 OR UPPER(t.queue_code) LIKE '%-' || ?2
                  OR UPPER(t.queue_code) = ?1 OR UPPER(t.license_plate) = ?1)
             ORDER BY CASE WHEN UPPER(t.queue_code) = ?1 THEN 0 ELSE 1 END, t.created_at DESC LIMIT 1"
        );
        conn.query_row(&sql, params![raw_upper, normalized_q], map_ticket)
    };
    res.map_err(|_| AppError::NotFound(format!("ไม่พบบิลที่ชั่งสำเร็จสำหรับรหัส \"{raw}\"")))
}

#[tauri::command]
pub fn mark_ticket_paid(
    state: State<AppState>,
    req: MarkPaidRequest,
) -> AppResult<WeighTicket> {
    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "payments.pay")?
    };

    validate_payment_method(&req.payment_method)?;

    let after = with_transaction(&mut conn, &state.paths.logs_dir, "MARK_TICKET_PAID", &user.username, |tx| {
        let before = load_ticket_by_id(tx, req.ticket_id)?;

        let current_status = TicketStatus::from_str(&before.status)?;
        let current_payment = PaymentStatus::from_str(&before.payment_status)?;
        validate_payment_transition(current_status, current_payment, PaymentStatus::Paid, false)?;

        let now = Local::now().to_rfc3339();
        tx.execute(
            "UPDATE weigh_tickets
             SET payment_status = 'paid',
                 payment_method = ?1,
                 payment_reference = ?2,
                 paid_at = ?3,
                 paid_by = ?4,
                 updated_at = ?3
             WHERE id = ?5",
            params![
                req.payment_method,
                req.payment_reference.trim(),
                now,
                user.full_name,
                req.ticket_id
            ],
        )?;

        outbox::enqueue_weigh_ticket(tx, req.ticket_id, "update")?;
        let after = load_ticket_by_id(tx, req.ticket_id)?;
        write_audit_log(
            tx,
            &user,
            "MARK_TICKET_PAID",
            "weigh_ticket",
            &after.ticket_no,
            serde_json::to_string(&before).ok(),
            serde_json::to_string(&after).ok(),
        )?;

        Ok(after)
    })?;
    state.notify_sync();
    Ok(after)
}

pub(crate) fn void_ticket_in_tx(
    tx: &rusqlite::Transaction<'_>,
    admin: &SessionUser,
    ticket_id: i64,
    trimmed_reason: &str,
    confirm_paid_void: bool,
) -> AppResult<WeighTicket> {
    let before = load_ticket_by_id(tx, ticket_id)?;
    let current_status = TicketStatus::from_str(&before.status)?;
    let current_payment = PaymentStatus::from_str(&before.payment_status)?;
    validate_ticket_transition(current_status, TicketStatus::Voided)?;
    let was_paid = current_payment == PaymentStatus::Paid;
    validate_payment_transition(
        current_status,
        current_payment,
        PaymentStatus::Voided,
        confirm_paid_void,
    )?;

    let now = Local::now().to_rfc3339();
    tx.execute(
        "UPDATE weigh_tickets
         SET status = 'voided',
             payment_status = 'voided',
             void_reason = ?1,
             voided_by = ?2,
             voided_at = ?3,
             updated_at = ?3
         WHERE id = ?4",
        params![trimmed_reason, admin.full_name, now, ticket_id],
    )?;

    if before.status == "completed" {
        if let Some(wh_id) = before.warehouse_id {
            let reverse_qty = if before.transaction_type == "buy" {
                -before.remaining_weight
            } else {
                before.remaining_weight
            };
            record_stock_movement(
                tx,
                wh_id,
                &before.warehouse_name_snapshot,
                before.product_id,
                &before.product_name_snapshot,
                &before.product_category_snapshot,
                "void_reversal",
                reverse_qty,
                &before.ticket_no,
                &format!("คืนยอดสต็อกจากการยกเลิกบิล: {trimmed_reason}"),
                &admin.full_name,
            )?;
        }
    }

    outbox::enqueue_weigh_ticket(tx, ticket_id, "update")?;
    let after = load_ticket_by_id(tx, ticket_id)?;
    let audit_action = if was_paid {
        "VOID_PAID_TICKET"
    } else {
        "VOID_TICKET"
    };
    write_audit_log(
        tx,
        admin,
        audit_action,
        "weigh_ticket",
        &after.ticket_no,
        serde_json::to_string(&before).ok(),
        serde_json::to_string(&after).ok(),
    )?;

    Ok(after)
}

#[tauri::command]
pub fn void_ticket(
    state: State<AppState>,
    ticket_id: i64,
    reason: String,
    confirm_paid_void: Option<bool>,
) -> AppResult<WeighTicket> {
    let trimmed = reason.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("กรุณาระบุเหตุผลในการยกเลิกเอกสาร".into()));
    }

    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let (admin, access) = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_active_auth(&conn, &session)?
    };
    if !access.has_any_permission(&["buy.void", "sell.void"]) {
        return Err(AppError::Forbidden(permission_label("buy.void").to_string()));
    }
    let existing = load_ticket_by_id(&conn, ticket_id)?;
    let perm = if existing.transaction_type == "buy" {
        "buy.void"
    } else {
        "sell.void"
    };
    if !access.has_permission(perm) {
        return Err(AppError::Forbidden(permission_label(perm).to_string()));
    }

    let confirmed = confirm_paid_void.unwrap_or(false);
    let ticket = with_transaction(&mut conn, &state.paths.logs_dir, "VOID_TICKET", &admin.username, |tx| {
        void_ticket_in_tx(tx, &admin, ticket_id, trimmed, confirmed)
    })?;
    state.notify_sync();
    Ok(ticket)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{open_connection, AppPaths};
    use std::env;
    use std::fs;

    fn insert_pending(conn: &Connection, ticket_no: &str, queue_code: &str, plate: &str, at: &str) {
        conn.execute(
            "INSERT INTO weigh_tickets (
                ticket_no, queue_code, transaction_type, status, license_plate,
                company_name_snapshot, product_name_snapshot, time_in, created_by, created_at, updated_at
            ) VALUES (?1, ?2, 'buy', 'pending_out', ?3, 'ชาวนา', 'ข้าวเปลือก', ?4, 'admin', ?4, ?4)",
            params![ticket_no, queue_code, plate, at],
        )
        .unwrap();
    }

    #[test]
    fn test_find_pending_matches_station_prefixed_queue_codes() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrations::run_migrations(&conn).unwrap();
        insert_pending(&conn, "BUY-S1-256912-0001", "S1-Q001", "80-1111", "2026-12-01T08:00:00+07:00");
        insert_pending(&conn, "BUY-S2-256912-0001", "S2-Q001", "80-2222", "2026-12-01T09:00:00+07:00");
        insert_pending(&conn, "BUY-256912-0001", "Q002", "80-3333", "2026-12-01T10:00:00+07:00");

        // Full code finds exactly its own station, even though S2 is newer.
        let t = query_pending_by_code(&conn, "S1-Q001", None).unwrap();
        assert_eq!(t.ticket_no, "BUY-S1-256912-0001");
        let t = query_pending_by_code(&conn, "s2-q001", None).unwrap();
        assert_eq!(t.ticket_no, "BUY-S2-256912-0001");

        // Bare shorthand finds a station-stamped code (newest wins when ambiguous).
        let t = query_pending_by_code(&conn, "1", None).unwrap();
        assert_eq!(t.queue_code, "S2-Q001");

        // Legacy un-prefixed codes, plates and ticket numbers still work.
        assert_eq!(query_pending_by_code(&conn, "2", None).unwrap().queue_code, "Q002");
        assert_eq!(query_pending_by_code(&conn, "80-1111", None).unwrap().queue_code, "S1-Q001");
        assert_eq!(
            query_pending_by_code(&conn, "BUY-S1-256912-0001", None).unwrap().queue_code,
            "S1-Q001"
        );

        assert!(matches!(
            query_pending_by_code(&conn, "9", None),
            Err(AppError::NotFound(_))
        ));
        assert!(matches!(
            query_pending_by_code(&conn, "  ", None),
            Err(AppError::Validation(_))
        ));
    }

    fn test_admin() -> SessionUser {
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
    fn test_complete_ticket_requires_warehouse_id() {
        let req = CompleteTicketRequest {
            ticket_id: None,
            transaction_type: "buy".into(),
            license_plate: "80-1234".into(),
            company_id: None,
            company_name: "ชาวนา".into(),
            product_id: None,
            product_name: "ข้าวเปลือก".into(),
            product_category: "paddy".into(),
            warehouse_id: None,
            warehouse_name: "".into(),
            time_in: None,
            time_out: None,
            weight_in: 10000.0,
            weight_out: 4000.0,
            weight_deduct_value: 0.0,
            weight_deduct_mode: "percent".into(),
            unit_price: 15.0,
            price_unit: "kg".into(),
            money_deduct_value: 0.0,
            money_deduct_mode: "flat".into(),
            remarks: "".into(),
        };

        let err = validate_complete_ticket_request(&req).unwrap_err();
        assert!(matches!(err, the_rice_core::error::CoreError::Validation(_)));
    }

    #[test]
    fn test_void_paid_ticket_requires_confirmation_and_updates_payment_status() {
        let tmp = env::temp_dir().join(format!(
            "therice_void_paid_test_{}",
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let paths = AppPaths::initialize(tmp.clone()).unwrap();
        let mut conn = open_connection(&paths.db_path).unwrap();

        conn.execute(
            "INSERT INTO warehouses (code, name, location, capacity_tons, is_active, created_at)
             VALUES ('WH01', 'โกดัง 1', '', 500, 1, '2026-01-01')",
            [],
        )
        .unwrap();
        let wh_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO weigh_tickets (
                ticket_no, transaction_type, status, license_plate,
                company_name_snapshot, product_name_snapshot, warehouse_id, warehouse_name_snapshot,
                time_in, remaining_weight, net_amount, payment_status, created_by, created_at, updated_at
            ) VALUES (
                'BUY-256912-0001', 'buy', 'completed', '80-1234',
                'ชาวนา', 'ข้าวเปลือก', ?1, 'โกดัง 1',
                '2026-12-01T09:00:00+07:00', 5000.0, 75000.0, 'paid', 'admin',
                '2026-12-01T09:00:00+07:00', '2026-12-01T09:00:00+07:00'
            )",
            params![wh_id],
        )
        .unwrap();
        let ticket_id = conn.last_insert_rowid();
        let admin = test_admin();

        // Without confirm_paid_void, voiding a paid ticket must fail
        let blocked = with_transaction(&mut conn, &paths.logs_dir, "VOID_TICKET", "admin", |tx| {
            void_ticket_in_tx(tx, &admin, ticket_id, "กรอกราคาผิด", false)
        });
        assert!(matches!(blocked, Err(AppError::Validation(_))));

        // With confirm_paid_void = true, voiding succeeds and sets payment_status = 'voided'
        let voided = with_transaction(&mut conn, &paths.logs_dir, "VOID_TICKET", "admin", |tx| {
            void_ticket_in_tx(tx, &admin, ticket_id, "คืนเงินสดเรียบร้อย", true)
        })
        .unwrap();
        assert_eq!(voided.status, "voided");
        assert_eq!(voided.payment_status, "voided");

        let audit_action: String = conn
            .query_row(
                "SELECT action FROM audit_logs WHERE entity_id = 'BUY-256912-0001' ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(audit_action, "VOID_PAID_TICKET");

        drop(conn);
        let _ = fs::remove_dir_all(tmp);
    }

    #[test]
    fn test_list_tickets_uses_index_and_pagination() {
        let tmp = env::temp_dir().join(format!(
            "therice_ticket_idx_test_{}",
            Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let paths = AppPaths::initialize(tmp.clone()).unwrap();
        let conn = open_connection(&paths.db_path).unwrap();

        for i in 1..=5 {
            conn.execute(
                "INSERT INTO weigh_tickets (
                    ticket_no, transaction_type, status, license_plate,
                    company_name_snapshot, product_name_snapshot, time_in,
                    created_by, created_at, updated_at
                ) VALUES (?1, 'buy', 'completed', '80-1234', 'ชาวนา', 'ข้าวเปลือก', ?2, 'admin', ?2, ?2)",
                params![
                    format!("BUY-256912-{i:04}"),
                    format!("2026-12-0{i}T10:00:00+07:00"),
                ],
            )
            .unwrap();
        }

        let filter = TicketFilter {
            date_from: Some("2026-12-01".into()),
            date_to: Some("2026-12-05".into()),
            transaction_type: Some("buy".into()),
            status: Some("completed".into()),
            search: None,
            limit: Some(2),
            offset: Some(2),
        };

        // Verify EXPLAIN QUERY PLAN uses idx_tickets_type_date
        let (sql, bound) = build_list_tickets_query(&filter).unwrap();
        let explain_sql = format!("EXPLAIN QUERY PLAN {sql}");
        let mut stmt = conn.prepare(&explain_sql).unwrap();
        let refs: Vec<&dyn rusqlite::ToSql> =
            bound.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
        let plan_lines: Vec<String> = stmt
            .query_map(refs.as_slice(), |r| r.get::<_, String>(3))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();
        assert!(
            plan_lines.iter().any(|l| l.contains("idx_tickets_type_date")),
            "Expected idx_tickets_type_date in plan, got: {plan_lines:?}"
        );

        // Verify offset/limit pagination
        let page2 = query_tickets(&conn, &filter).unwrap();
        assert_eq!(page2.len(), 2);
        assert_eq!(page2[0].ticket_no, "BUY-256912-0003");
        assert_eq!(page2[1].ticket_no, "BUY-256912-0002");

        drop(stmt);
        drop(conn);
        let _ = fs::remove_dir_all(tmp);
    }
}
