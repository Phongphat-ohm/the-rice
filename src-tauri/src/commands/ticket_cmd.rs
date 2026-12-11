use chrono::Local;
use rusqlite::{params, Connection, Row};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::commands::warehouse_cmd::record_stock_movement;
use crate::db::{next_queue_code, next_ticket_number, with_transaction, write_audit_log};
use crate::domain::calculator::{
    calculate_ticket, CalculationInput, MoneyDeductMode, PriceUnit, RoundingMode, WeightDeductMode,
};
use crate::error::{AppError, AppResult};
use crate::security::rbac::{require_any_permission, require_permission};
use crate::state::AppState;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WeighTicket {
    pub id: i64,
    pub ticket_no: String,
    pub queue_code: String,
    pub transaction_type: String,
    pub status: String,
    pub license_plate: String,
    pub company_id: Option<i64>,
    pub company_code: String,
    pub company_name_snapshot: String,
    pub product_id: Option<i64>,
    pub product_code: String,
    pub product_name_snapshot: String,
    pub product_category_snapshot: String,
    pub warehouse_id: Option<i64>,
    pub warehouse_name_snapshot: String,
    pub time_in: String,
    pub time_out: Option<String>,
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
    pub paid_at: Option<String>,
    pub paid_by: Option<String>,
    pub void_reason: Option<String>,
    pub voided_by: Option<String>,
    pub voided_at: Option<String>,
    pub created_by: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct SavePendingTicketRequest {
    pub transaction_type: String,
    pub license_plate: String,
    pub company_id: Option<i64>,
    pub company_name: String,
    pub product_id: Option<i64>,
    pub product_name: String,
    pub product_category: String,
    pub warehouse_id: Option<i64>,
    pub warehouse_name: String,
    pub time_in: Option<String>,
    pub weight_in: f64,
    pub unit_price: f64,
    pub price_unit: String,
    pub weight_deduct_value: f64,
    pub weight_deduct_mode: String,
    pub money_deduct_value: f64,
    pub money_deduct_mode: String,
    pub remarks: String,
}

#[derive(Debug, Deserialize)]
pub struct CompleteTicketRequest {
    pub ticket_id: Option<i64>,
    pub transaction_type: String,
    pub license_plate: String,
    pub company_id: Option<i64>,
    pub company_name: String,
    pub product_id: Option<i64>,
    pub product_name: String,
    pub product_category: String,
    pub warehouse_id: Option<i64>,
    pub warehouse_name: String,
    pub time_in: Option<String>,
    pub time_out: Option<String>,
    pub weight_in: f64,
    pub weight_out: f64,
    pub weight_deduct_value: f64,
    pub weight_deduct_mode: String,
    pub unit_price: f64,
    pub price_unit: String,
    pub money_deduct_value: f64,
    pub money_deduct_mode: String,
    pub remarks: String,
}

#[derive(Debug, Deserialize)]
pub struct TicketFilter {
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub transaction_type: Option<String>,
    pub status: Option<String>,
    pub search: Option<String>,
    pub limit: Option<i64>,
}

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
    if req.transaction_type != "buy" && req.transaction_type != "sell" {
        return Err(AppError::Validation("ประเภทรายการต้องเป็น buy หรือ sell".into()));
    }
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

    with_transaction(&mut conn, &state.paths.logs_dir, "SAVE_PENDING_TICKET", &user.username, |tx| {
        let ticket_no = next_ticket_number(tx, &req.transaction_type)?;
        let queue_code = next_queue_code(tx)?;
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
    })
}

#[tauri::command]
pub fn complete_ticket(
    state: State<AppState>,
    req: CompleteTicketRequest,
) -> AppResult<WeighTicket> {
    if req.transaction_type != "buy" && req.transaction_type != "sell" {
        return Err(AppError::Validation("ประเภทรายการต้องเป็น buy หรือ sell".into()));
    }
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

    let wd_mode = WeightDeductMode::from_str(&req.weight_deduct_mode)?;
    let p_unit = PriceUnit::from_str(&req.price_unit)?;
    let md_mode = MoneyDeductMode::from_str(&req.money_deduct_mode)?;

    with_transaction(&mut conn, &state.paths.logs_dir, "COMPLETE_TICKET", &user.username, |tx| {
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
            if before.status != "pending_out" {
                return Err(AppError::Validation("รายการนี้ไม่ได้อยู่ในสถานะรอชั่งออก".into()));
            }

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
            let ticket_no = next_ticket_number(tx, &req.transaction_type)?;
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
    })
}

#[tauri::command]
pub fn list_pending_tickets(
    state: State<AppState>,
    transaction_type: Option<String>,
) -> AppResult<Vec<WeighTicket>> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        match transaction_type.as_deref() {
            Some("buy") => require_any_permission(&conn, &session, &["buy.view", "dashboard.view"])?,
            Some("sell") => require_any_permission(&conn, &session, &["sell.view", "dashboard.view"])?,
            _ => require_any_permission(&conn, &session, &["dashboard.view", "buy.view", "sell.view"])?,
        };
    }
    let list = if let Some(tt) = transaction_type.filter(|s| s == "buy" || s == "sell") {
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

#[tauri::command]
pub fn list_tickets(state: State<AppState>, filter: TicketFilter) -> AppResult<Vec<WeighTicket>> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        match filter.transaction_type.as_deref() {
            Some("buy") => require_any_permission(
                &conn,
                &session,
                &["buy.view", "payments.view", "reports.view", "dashboard.view"],
            )?,
            Some("sell") => require_any_permission(
                &conn,
                &session,
                &["sell.view", "payments.view", "reports.view", "dashboard.view"],
            )?,
            _ => require_any_permission(
                &conn,
                &session,
                &["dashboard.view", "payments.view", "reports.view", "buy.view", "sell.view"],
            )?,
        };
    }
    let mut conditions = Vec::new();
    let mut bound: Vec<String> = Vec::new();

    if let Some(df) = filter.date_from.filter(|s| !s.trim().is_empty()) {
        conditions.push(format!("substr(t.created_at, 1, 10) >= ?{}", bound.len() + 1));
        bound.push(df);
    }
    if let Some(dt) = filter.date_to.filter(|s| !s.trim().is_empty()) {
        conditions.push(format!("substr(t.created_at, 1, 10) <= ?{}", bound.len() + 1));
        bound.push(dt);
    }
    if let Some(tt) = filter.transaction_type.filter(|s| s == "buy" || s == "sell") {
        conditions.push(format!("t.transaction_type = ?{}", bound.len() + 1));
        bound.push(tt);
    }
    if let Some(st) = filter
        .status
        .filter(|s| s == "pending_out" || s == "completed" || s == "voided")
    {
        conditions.push(format!("t.status = ?{}", bound.len() + 1));
        bound.push(st);
    }
    if let Some(q) = filter.search.filter(|s| !s.trim().is_empty()) {
        let like = format!("%{}%", q.trim());
        let p = bound.len() + 1;
        conditions.push(format!(
            "(t.ticket_no LIKE ?{p} OR t.license_plate LIKE ?{p} OR t.company_name_snapshot LIKE ?{p} OR t.product_name_snapshot LIKE ?{p})"
        ));
        bound.push(like);
    }

    let where_clause = if conditions.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conditions.join(" AND "))
    };
    let limit = filter.limit.unwrap_or(500).clamp(1, 5000);
    let sql = format!("{TICKET_SELECT}{where_clause} ORDER BY t.created_at DESC LIMIT {limit}");

    let mut stmt = conn.prepare(&sql)?;
    let refs: Vec<&dyn rusqlite::ToSql> = bound.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
    let list = stmt
        .query_map(refs.as_slice(), map_ticket)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(list)
}

#[tauri::command]
pub fn get_ticket(state: State<AppState>, ticket_id: i64) -> AppResult<WeighTicket> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let ticket = load_ticket_by_id(&conn, ticket_id)?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        let primary = if ticket.transaction_type == "buy" {
            "buy.view"
        } else {
            "sell.view"
        };
        require_any_permission(&conn, &session, &[primary, "payments.view", "dashboard.view", "reports.view"])?;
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
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        match transaction_type.as_deref() {
            Some("buy") => require_any_permission(&conn, &session, &["buy.view", "buy.create"])?,
            Some("sell") => require_any_permission(&conn, &session, &["sell.view", "sell.create"])?,
            _ => require_any_permission(&conn, &session, &["buy.view", "sell.view", "buy.create", "sell.create"])?,
        };
    }

    let raw = code.trim();
    if raw.is_empty() {
        return Err(AppError::Validation("กรุณากรอกหรือสแกนรหัสบัตรคิว".into()));
    }

    // Normalize numeric shorthand e.g. "1" -> "Q001"
    let normalized_q = if raw.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(n) = raw.parse::<u32>() {
            format!("Q{:03}", n)
        } else {
            raw.to_uppercase()
        }
    } else {
        raw.to_uppercase()
    };

    let res = if let Some(tt) = transaction_type.filter(|s| s == "buy" || s == "sell") {
        let sql = format!(
            "{TICKET_SELECT} WHERE t.status = 'pending_out' AND t.transaction_type = ?1
             AND (UPPER(t.queue_code) = ?2 OR UPPER(t.ticket_no) = ?3 OR UPPER(t.license_plate) = ?3)
             ORDER BY t.created_at DESC LIMIT 1"
        );
        conn.query_row(&sql, params![tt, normalized_q, raw.to_uppercase()], map_ticket)
    } else {
        let sql = format!(
            "{TICKET_SELECT} WHERE t.status = 'pending_out'
             AND (UPPER(t.queue_code) = ?1 OR UPPER(t.ticket_no) = ?2 OR UPPER(t.license_plate) = ?2)
             ORDER BY t.created_at DESC LIMIT 1"
        );
        conn.query_row(&sql, params![normalized_q, raw.to_uppercase()], map_ticket)
    };

    res.map_err(|_| AppError::NotFound(format!("ไม่พบรถค้างชั่งสำหรับรหัส \"{raw}\"")))
}

#[derive(Debug, Deserialize)]
pub struct MarkPaidRequest {
    pub ticket_id: i64,
    pub payment_method: String, // "cash" | "transfer" | "cheque"
    pub payment_reference: String,
}

#[tauri::command]
pub fn find_completed_by_code(state: State<AppState>, code: String) -> AppResult<WeighTicket> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_any_permission(&conn, &session, &["payments.view", "buy.view", "sell.view"])?;
    }

    let raw = code.trim();
    if raw.is_empty() {
        return Err(AppError::Validation("กรุณากรอกรหัสบิล เลขคิว หรือทะเบียนรถ".into()));
    }

    let normalized_q = if raw.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(n) = raw.parse::<u32>() {
            format!("Q{:03}", n)
        } else {
            raw.to_uppercase()
        }
    } else {
        raw.to_uppercase()
    };

    let sql = format!(
        "{TICKET_SELECT} WHERE t.status = 'completed'
         AND (UPPER(t.ticket_no) = ?1 OR UPPER(t.queue_code) = ?2 OR UPPER(t.license_plate) = ?1)
         ORDER BY t.created_at DESC LIMIT 1"
    );
    conn.query_row(&sql, params![raw.to_uppercase(), normalized_q], map_ticket)
        .map_err(|_| AppError::NotFound(format!("ไม่พบบิลที่ชั่งสำเร็จสำหรับรหัส \"{raw}\"")))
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

    if req.payment_method != "cash"
        && req.payment_method != "transfer"
        && req.payment_method != "cheque"
    {
        return Err(AppError::Validation("กรุณาเลือกวิธีชำระเงินให้ถูกต้อง".into()));
    }

    with_transaction(&mut conn, &state.paths.logs_dir, "MARK_TICKET_PAID", &user.username, |tx| {
        let before = load_ticket_by_id(tx, req.ticket_id)?;

        if before.status != "completed" {
            return Err(AppError::Validation(
                "สามารถทำรายการจ่าย/รับเงินได้เฉพาะบิลที่ชั่งออกสำเร็จแล้วเท่านั้น".into(),
            ));
        }
        if before.payment_status == "paid" {
            return Err(AppError::Validation("บิลนี้ทำรายการจ่าย/รับเงินไปแล้ว".into()));
        }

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
    })
}

#[tauri::command]
pub fn void_ticket(state: State<AppState>, ticket_id: i64, reason: String) -> AppResult<WeighTicket> {
    let trimmed = reason.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("กรุณาระบุเหตุผลในการยกเลิกเอกสาร".into()));
    }

    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let existing = load_ticket_by_id(&conn, ticket_id)?;
    let perm = if existing.transaction_type == "buy" {
        "buy.void"
    } else {
        "sell.void"
    };
    let admin = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, perm)?
    };

    with_transaction(&mut conn, &state.paths.logs_dir, "VOID_TICKET", &admin.username, |tx| {
        let before = load_ticket_by_id(tx, ticket_id)?;
        if before.status == "voided" {
            return Err(AppError::Validation("เอกสารนี้ถูกยกเลิกไปแล้ว".into()));
        }

        let now = Local::now().to_rfc3339();
        tx.execute(
            "UPDATE weigh_tickets
             SET status = 'voided', void_reason = ?1, voided_by = ?2, voided_at = ?3, updated_at = ?3
             WHERE id = ?4",
            params![trimmed, admin.full_name, now, ticket_id],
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
                    &format!("คืนยอดสต็อกจากการยกเลิกบิล: {trimmed}"),
                    &admin.full_name,
                )?;
            }
        }

        let after = load_ticket_by_id(tx, ticket_id)?;
        write_audit_log(
            tx,
            &admin,
            "VOID_TICKET",
            "weigh_ticket",
            &after.ticket_no,
            serde_json::to_string(&before).ok(),
            serde_json::to_string(&after).ok(),
        )?;

        Ok(after)
    })
}
