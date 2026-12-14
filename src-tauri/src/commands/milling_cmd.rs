use std::collections::HashMap;

use chrono::Local;
use rusqlite::{params, Connection};
use serde::Deserialize;
use tauri::State;

use crate::commands::warehouse_cmd::record_stock_movement;
use crate::db::{active_station_code, next_ticket_number_in, outbox, with_transaction, write_audit_log};
use crate::domain::milling::{calculate_milling, round2, MillingOutputCalcInput};
use crate::error::{AppError, AppResult};
use crate::security::rbac::require_permission;
use crate::state::AppState;

pub use the_rice_core::models::{
    CompleteMillingBatchRequest, EditMillingBatchRequest, MillingBatch, MillingInputItem,
    MillingInputRowReq, MillingOutputItem, MillingOutputRowReq, MillingRevision,
    StartMillingBatchRequest,
};

#[derive(Debug, Deserialize, Default)]
pub struct ListMillingFilter {
    pub status: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub search: Option<String>,
    pub limit: Option<i64>,
}

struct ResolvedLine {
    warehouse_id: i64,
    warehouse_name: String,
    product_id: Option<i64>,
    product_name: String,
    product_category: String,
    quantity_kg: f64,
}

fn resolve_warehouse_name(conn: &Connection, warehouse_id: i64) -> AppResult<String> {
    conn.query_row(
        "SELECT name FROM warehouses WHERE id = ?1",
        params![warehouse_id],
        |r| r.get(0),
    )
    .map_err(|_| AppError::NotFound(format!("ไม่พบโกดังรหัส {warehouse_id}")))
}

fn resolve_product_snapshot(
    conn: &Connection,
    product_id: Option<i64>,
    fallback_name: &str,
    fallback_category: &str,
) -> AppResult<(Option<i64>, String, String)> {
    if let Some(pid) = product_id {
        if let Ok((name, cat)) = conn.query_row(
            "SELECT name, category FROM products WHERE id = ?1",
            params![pid],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        ) {
            return Ok((Some(pid), name, cat));
        }
    }
    let name = fallback_name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::Validation("กรุณาระบุชื่อสินค้า".into()));
    }
    let cat = if fallback_category.trim().is_empty() {
        "other".to_string()
    } else {
        fallback_category.trim().to_string()
    };
    Ok((product_id, name, cat))
}

fn product_stock_key(product_id: Option<i64>, product_name: &str) -> String {
    match product_id {
        Some(pid) => format!("id:{pid}"),
        None => format!("name:{product_name}"),
    }
}

fn get_available_stock_kg_by_product(
    conn: &Connection,
    warehouse_id: i64,
    product_id: Option<i64>,
    product_name: &str,
) -> AppResult<f64> {
    let qty: f64 = if let Some(pid) = product_id {
        conn.query_row(
            "SELECT COALESCE(SUM(quantity_kg), 0.0)
             FROM stock_movements
             WHERE warehouse_id = ?1
               AND (product_id = ?2 OR (product_id IS NULL AND product_name_snapshot = ?3))",
            params![warehouse_id, pid, product_name],
            |r| r.get(0),
        )?
    } else {
        conn.query_row(
            "SELECT COALESCE(SUM(quantity_kg), 0.0)
             FROM stock_movements
             WHERE warehouse_id = ?1 AND product_name_snapshot = ?2",
            params![warehouse_id, product_name],
            |r| r.get(0),
        )?
    };
    Ok(qty)
}

#[cfg(test)]
fn get_available_stock_kg(conn: &Connection, warehouse_id: i64, product_name: &str) -> AppResult<f64> {
    get_available_stock_kg_by_product(conn, warehouse_id, None, product_name)
}

fn fetch_inputs_for_batch(conn: &Connection, batch_id: i64) -> AppResult<Vec<MillingInputItem>> {
    let mut stmt = conn.prepare(
        "SELECT id, batch_id, warehouse_id, warehouse_name_snapshot, product_id,
                product_name_snapshot, product_category_snapshot, quantity_kg
         FROM milling_inputs
         WHERE batch_id = ?1
         ORDER BY id ASC",
    )?;
    let rows = stmt
        .query_map(params![batch_id], |r| {
            Ok(MillingInputItem {
                id: r.get(0)?,
                batch_id: r.get(1)?,
                warehouse_id: r.get(2)?,
                warehouse_name_snapshot: r.get(3)?,
                product_id: r.get(4)?,
                product_name_snapshot: r.get(5)?,
                product_category_snapshot: r.get(6)?,
                quantity_kg: r.get(7)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn fetch_outputs_for_batch(conn: &Connection, batch_id: i64) -> AppResult<Vec<MillingOutputItem>> {
    let mut stmt = conn.prepare(
        "SELECT id, batch_id, warehouse_id, warehouse_name_snapshot, product_id,
                product_name_snapshot, product_category_snapshot, quantity_kg, yield_percent
         FROM milling_outputs
         WHERE batch_id = ?1
         ORDER BY id ASC",
    )?;
    let rows = stmt
        .query_map(params![batch_id], |r| {
            Ok(MillingOutputItem {
                id: r.get(0)?,
                batch_id: r.get(1)?,
                warehouse_id: r.get(2)?,
                warehouse_name_snapshot: r.get(3)?,
                product_id: r.get(4)?,
                product_name_snapshot: r.get(5)?,
                product_category_snapshot: r.get(6)?,
                quantity_kg: r.get(7)?,
                yield_percent: r.get(8)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn fetch_revisions_for_batch(conn: &Connection, batch_id: i64) -> AppResult<Vec<MillingRevision>> {
    let mut stmt = conn.prepare(
        "SELECT id, batch_id, revision_no, reason, summary_note, edited_by, edited_at
         FROM milling_revisions
         WHERE batch_id = ?1
         ORDER BY revision_no DESC",
    )?;
    let rows = stmt
        .query_map(params![batch_id], |r| {
            Ok(MillingRevision {
                id: r.get(0)?,
                batch_id: r.get(1)?,
                revision_no: r.get(2)?,
                reason: r.get(3)?,
                summary_note: r.get(4)?,
                edited_by: r.get(5)?,
                edited_at: r.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn fetch_batch_by_id(conn: &Connection, batch_id: i64) -> AppResult<MillingBatch> {
    let mut batch = conn
        .query_row(
            "SELECT id, run_id, batch_no, status, started_at, completed_at,
                    total_input_kg, total_output_kg, milled_rice_kg,
                    loss_kg, loss_percent, yield_percent, milled_rice_percent,
                    remarks, void_reason, voided_by, voided_at,
                    created_by, created_at, updated_at
             FROM milling_batches
             WHERE id = ?1",
            params![batch_id],
            |r| {
                Ok(MillingBatch {
                    id: r.get(0)?,
                    run_id: r.get(1)?,
                    batch_no: r.get(2)?,
                    status: r.get(3)?,
                    started_at: r.get(4)?,
                    completed_at: r.get(5)?,
                    total_input_kg: r.get(6)?,
                    total_output_kg: r.get(7)?,
                    milled_rice_kg: r.get(8)?,
                    loss_kg: r.get(9)?,
                    loss_percent: r.get(10)?,
                    yield_percent: r.get(11)?,
                    milled_rice_percent: r.get(12)?,
                    remarks: r.get(13)?,
                    void_reason: r.get(14)?,
                    voided_by: r.get(15)?,
                    voided_at: r.get(16)?,
                    created_by: r.get(17)?,
                    created_at: r.get(18)?,
                    updated_at: r.get(19)?,
                    inputs: Vec::new(),
                    outputs: Vec::new(),
                    revisions: Vec::new(),
                })
            },
        )
        .map_err(|_| AppError::NotFound(format!("ไม่พบรอบการสีรหัส {batch_id}")))?;

    batch.inputs = fetch_inputs_for_batch(conn, batch.id)?;
    batch.outputs = fetch_outputs_for_batch(conn, batch.id)?;
    batch.revisions = fetch_revisions_for_batch(conn, batch.id)?;
    Ok(batch)
}

fn start_milling_batch_inner(
    tx: &Connection,
    username: &str,
    user: &crate::security::auth::SessionUser,
    req: StartMillingBatchRequest,
) -> AppResult<MillingBatch> {
    if req.inputs.is_empty() {
        return Err(AppError::Validation(
            "กรุณาเลือกรายการข้าวเปลือกที่เบิกเข้าสีอย่างน้อย 1 รายการ".into(),
        ));
    }

    if let Some(rid) = req.run_id {
        let run_status: String = tx
            .query_row(
                "SELECT status FROM custom_milling_runs WHERE id = ?1",
                params![rid],
                |r| r.get(0),
            )
            .map_err(|_| AppError::NotFound(format!("ไม่พบรอบสีรหัส {rid}")))?;
        if run_status != "open" {
            return Err(AppError::Validation(
                "รอบสีนี้ไม่ได้อยู่ในสถานะเปิดใช้งาน ไม่สามารถผูกการเบิกสต๊อกโรงสีได้".into(),
            ));
        }
    }

    let mut resolved_inputs = Vec::with_capacity(req.inputs.len());
    let mut demand_map: HashMap<(i64, String), (String, Option<i64>, String, f64)> = HashMap::new();
    let mut total_input_kg = 0.0;

    for row in &req.inputs {
        if !row.quantity_kg.is_finite() || row.quantity_kg <= 0.0 {
            return Err(AppError::Validation(
                "น้ำหนักข้าวเปลือกที่เบิกเข้าสีทุกรายการต้องมากกว่า 0 กก.".into(),
            ));
        }
        let wh_name = resolve_warehouse_name(tx, row.warehouse_id)?;
        let (pid, prod_name, prod_cat) = resolve_product_snapshot(
            tx,
            row.product_id,
            &row.product_name,
            &row.product_category,
        )?;
        let qty = round2(row.quantity_kg);
        total_input_kg += qty;

        let key = product_stock_key(pid, &prod_name);
        let entry = demand_map
            .entry((row.warehouse_id, key))
            .or_insert_with(|| (wh_name.clone(), pid, prod_name.clone(), 0.0));
        entry.3 += qty;

        resolved_inputs.push(ResolvedLine {
            warehouse_id: row.warehouse_id,
            warehouse_name: wh_name,
            product_id: pid,
            product_name: prod_name,
            product_category: prod_cat,
            quantity_kg: qty,
        });
    }

    total_input_kg = round2(total_input_kg);

    // Strict stock block check across aggregated (warehouse_id, product_id/name) pairs.
    for ((wh_id, _), (wh_name, pid, prod_name, needed_kg)) in &demand_map {
        let available_kg = get_available_stock_kg_by_product(tx, *wh_id, *pid, prod_name)?;
        if available_kg + 1e-6 < *needed_kg {
            return Err(AppError::Validation(format!(
                "สต็อก \"{}\" ในโกดัง \"{}\" ไม่เพียงพอ (คงเหลือ {:.2} กก., ต้องการเบิก {:.2} กก.)",
                prod_name, wh_name, available_kg, needed_kg
            )));
        }
    }

    // Resolve optional outputs if completing in one step.
    let mut resolved_outputs: Option<(Vec<ResolvedLine>, crate::domain::milling::MillingCalcResult)> =
        None;
    if let Some(out_rows) = &req.outputs {
        if !out_rows.is_empty() {
            let mut lines = Vec::with_capacity(out_rows.len());
            let mut calc_inputs = Vec::with_capacity(out_rows.len());
            for row in out_rows {
                if !row.quantity_kg.is_finite() || row.quantity_kg <= 0.0 {
                    return Err(AppError::Validation(
                        "น้ำหนักผลผลิตทุกรายการต้องมากกว่า 0 กก.".into(),
                    ));
                }
                let wh_name = resolve_warehouse_name(tx, row.warehouse_id)?;
                let (pid, prod_name, prod_cat) = resolve_product_snapshot(
                    tx,
                    row.product_id,
                    &row.product_name,
                    &row.product_category,
                )?;
                let qty = round2(row.quantity_kg);
                calc_inputs.push(MillingOutputCalcInput {
                    product_category: prod_cat.clone(),
                    quantity_kg: qty,
                });
                lines.push(ResolvedLine {
                    warehouse_id: row.warehouse_id,
                    warehouse_name: wh_name,
                    product_id: pid,
                    product_name: prod_name,
                    product_category: prod_cat,
                    quantity_kg: qty,
                });
            }
            let calc = calculate_milling(total_input_kg, &calc_inputs)?;
            resolved_outputs = Some((lines, calc));
        }
    }

    let now = Local::now().to_rfc3339();
    let station_code = active_station_code(tx);
    let batch_no = next_ticket_number_in(tx, "mill", station_code.as_deref())?;
    let remarks = req.remarks.trim().to_string();

    let (status, completed_at, total_out, milled_kg, loss_kg, loss_pct, yield_pct, milled_pct) =
        if let Some((_, ref calc)) = resolved_outputs {
            (
                "completed",
                Some(now.clone()),
                calc.total_output_kg,
                calc.milled_rice_kg,
                calc.loss_kg,
                calc.loss_percent,
                calc.yield_percent,
                calc.milled_rice_percent,
            )
        } else {
            ("in_progress", None, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
        };

    tx.execute(
        "INSERT INTO milling_batches (
            run_id, batch_no, status, started_at, completed_at,
            total_input_kg, total_output_kg, milled_rice_kg,
            loss_kg, loss_percent, yield_percent, milled_rice_percent,
            remarks, created_by, created_at, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        params![
            req.run_id,
            batch_no,
            status,
            now,
            completed_at,
            total_input_kg,
            total_out,
            milled_kg,
            loss_kg,
            loss_pct,
            yield_pct,
            milled_pct,
            remarks,
            username,
            now,
            now
        ],
    )?;
    let batch_id = tx.last_insert_rowid();

    for line in &resolved_inputs {
        tx.execute(
            "INSERT INTO milling_inputs (
                batch_id, warehouse_id, warehouse_name_snapshot, product_id,
                product_name_snapshot, product_category_snapshot, quantity_kg
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                batch_id,
                line.warehouse_id,
                line.warehouse_name,
                line.product_id,
                line.product_name,
                line.product_category,
                line.quantity_kg
            ],
        )?;
        record_stock_movement(
            tx,
            line.warehouse_id,
            &line.warehouse_name,
            line.product_id,
            &line.product_name,
            &line.product_category,
            "out",
            -line.quantity_kg,
            &batch_no,
            &format!("เบิกข้าวเปลือกเข้าสี รอบ {batch_no}"),
            username,
        )?;
    }

    if let Some((out_lines, calc)) = resolved_outputs {
        for (line, row_pct) in out_lines.iter().zip(calc.row_yield_percents.iter()) {
            tx.execute(
                "INSERT INTO milling_outputs (
                    batch_id, warehouse_id, warehouse_name_snapshot, product_id,
                    product_name_snapshot, product_category_snapshot, quantity_kg, yield_percent
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    batch_id,
                    line.warehouse_id,
                    line.warehouse_name,
                    line.product_id,
                    line.product_name,
                    line.product_category,
                    line.quantity_kg,
                    row_pct
                ],
            )?;
            record_stock_movement(
                tx,
                line.warehouse_id,
                &line.warehouse_name,
                line.product_id,
                &line.product_name,
                &line.product_category,
                "in",
                line.quantity_kg,
                &batch_no,
                &format!("รับผลผลิตจากการสีข้าว รอบ {batch_no}"),
                username,
            )?;
        }
    }

    let batch = fetch_batch_by_id(tx, batch_id)?;
    let action = if status == "completed" {
        "CREATE_AND_COMPLETE_MILLING"
    } else {
        "START_MILLING"
    };
    write_audit_log(
        tx,
        user,
        action,
        "milling_batch",
        &batch.batch_no,
        None,
        serde_json::to_string(&batch).ok(),
    )?;

    Ok(batch)
}

fn complete_milling_batch_inner(
    tx: &Connection,
    username: &str,
    user: &crate::security::auth::SessionUser,
    req: CompleteMillingBatchRequest,
) -> AppResult<MillingBatch> {
    let before = fetch_batch_by_id(tx, req.batch_id)?;
    if before.status != "in_progress" {
        return Err(AppError::Validation(
            "รอบการสีนี้ไม่ได้อยู่ในสถานะกำลังสี ไม่สามารถบันทึกผลซ้ำได้".into(),
        ));
    }
    if req.outputs.is_empty() {
        return Err(AppError::Validation(
            "กรุณาระบุรายการผลผลิตที่ได้หลังสีอย่างน้อย 1 รายการ".into(),
        ));
    }

    let mut lines = Vec::with_capacity(req.outputs.len());
    let mut calc_inputs = Vec::with_capacity(req.outputs.len());
    for row in &req.outputs {
        if !row.quantity_kg.is_finite() || row.quantity_kg <= 0.0 {
            return Err(AppError::Validation(
                "น้ำหนักผลผลิตทุกรายการต้องมากกว่า 0 กก.".into(),
            ));
        }
        let wh_name = resolve_warehouse_name(tx, row.warehouse_id)?;
        let (pid, prod_name, prod_cat) = resolve_product_snapshot(
            tx,
            row.product_id,
            &row.product_name,
            &row.product_category,
        )?;
        let qty = round2(row.quantity_kg);
        calc_inputs.push(MillingOutputCalcInput {
            product_category: prod_cat.clone(),
            quantity_kg: qty,
        });
        lines.push(ResolvedLine {
            warehouse_id: row.warehouse_id,
            warehouse_name: wh_name,
            product_id: pid,
            product_name: prod_name,
            product_category: prod_cat,
            quantity_kg: qty,
        });
    }

    let calc = calculate_milling(before.total_input_kg, &calc_inputs)?;
    let now = Local::now().to_rfc3339();
    let updated_remarks = req
        .remarks
        .map(|r| r.trim().to_string())
        .unwrap_or_else(|| before.remarks.clone());

    tx.execute(
        "UPDATE milling_batches
         SET status = 'completed',
             completed_at = ?1,
             total_output_kg = ?2,
             milled_rice_kg = ?3,
             loss_kg = ?4,
             loss_percent = ?5,
             yield_percent = ?6,
             milled_rice_percent = ?7,
             remarks = ?8,
             updated_at = ?9
         WHERE id = ?10",
        params![
            now,
            calc.total_output_kg,
            calc.milled_rice_kg,
            calc.loss_kg,
            calc.loss_percent,
            calc.yield_percent,
            calc.milled_rice_percent,
            updated_remarks,
            now,
            before.id
        ],
    )?;

    for (line, row_pct) in lines.iter().zip(calc.row_yield_percents.iter()) {
        tx.execute(
            "INSERT INTO milling_outputs (
                batch_id, warehouse_id, warehouse_name_snapshot, product_id,
                product_name_snapshot, product_category_snapshot, quantity_kg, yield_percent
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                before.id,
                line.warehouse_id,
                line.warehouse_name,
                line.product_id,
                line.product_name,
                line.product_category,
                line.quantity_kg,
                row_pct
            ],
        )?;
        record_stock_movement(
            tx,
            line.warehouse_id,
            &line.warehouse_name,
            line.product_id,
            &line.product_name,
            &line.product_category,
            "in",
            line.quantity_kg,
            &before.batch_no,
            &format!("รับผลผลิตจากการสีข้าว รอบ {}", before.batch_no),
            username,
        )?;
    }

    let after = fetch_batch_by_id(tx, before.id)?;
    write_audit_log(
        tx,
        user,
        "COMPLETE_MILLING",
        "milling_batch",
        &after.batch_no,
        serde_json::to_string(&before).ok(),
        serde_json::to_string(&after).ok(),
    )?;

    Ok(after)
}

pub(crate) fn void_milling_batch_inner(
    tx: &Connection,
    admin: &crate::security::auth::SessionUser,
    batch_id: i64,
    reason: String,
) -> AppResult<MillingBatch> {
    let reason = reason.trim().to_string();
    if reason.is_empty() {
        return Err(AppError::Validation("กรุณาระบุเหตุผลในการยกเลิกรอบสี".into()));
    }

    let before = fetch_batch_by_id(tx, batch_id)?;
    if before.status == "voided" {
        return Err(AppError::Validation("รอบการสีนี้ถูกยกเลิกไปแล้ว".into()));
    }

    let now = Local::now().to_rfc3339();
    tx.execute(
        "UPDATE milling_batches
         SET status = 'voided',
             void_reason = ?1,
             voided_by = ?2,
             voided_at = ?3,
             updated_at = ?4
         WHERE id = ?5",
        params![reason, admin.username, now, now, batch_id],
    )?;

    // Reverse paddy withdrawals back into source warehouses.
    for inp in &before.inputs {
        record_stock_movement(
            tx,
            inp.warehouse_id,
            &inp.warehouse_name_snapshot,
            inp.product_id,
            &inp.product_name_snapshot,
            &inp.product_category_snapshot,
            "void_reversal",
            inp.quantity_kg,
            &before.batch_no,
            &format!("คืนสต็อกข้าวเปลือกจากยกเลิกรอบสี {} ({})", before.batch_no, reason),
            &admin.username,
        )?;
    }

    // If completed, deduct milled outputs back out of destination warehouses.
    if before.status == "completed" {
        for out in &before.outputs {
            record_stock_movement(
                tx,
                out.warehouse_id,
                &out.warehouse_name_snapshot,
                out.product_id,
                &out.product_name_snapshot,
                &out.product_category_snapshot,
                "void_reversal",
                -out.quantity_kg,
                &before.batch_no,
                &format!("หักคืนผลผลิตจากยกเลิกรอบสี {} ({})", before.batch_no, reason),
                &admin.username,
            )?;
        }
    }

    let after = fetch_batch_by_id(tx, batch_id)?;
    write_audit_log(
        tx,
        admin,
        "VOID_MILLING",
        "milling_batch",
        &after.batch_no,
        serde_json::to_string(&before).ok(),
        serde_json::to_string(&after).ok(),
    )?;

    Ok(after)
}

fn build_revision_summary_note(before: &MillingBatch, after: &MillingBatch) -> String {
    let mut parts: Vec<String> = Vec::new();

    if (before.total_input_kg - after.total_input_kg).abs() > 0.005 {
        parts.push(format!(
            "ข้าวเปลือกเข้าสี: {:.2} -> {:.2} กก.",
            before.total_input_kg, after.total_input_kg
        ));
    }

    if after.status == "completed" {
        if (before.total_output_kg - after.total_output_kg).abs() > 0.005 {
            parts.push(format!(
                "ผลผลิตรวม: {:.2} -> {:.2} กก.",
                before.total_output_kg, after.total_output_kg
            ));
        }
        if (before.loss_kg - after.loss_kg).abs() > 0.005 {
            parts.push(format!(
                "น้ำหนักหาย: {:.2} -> {:.2} กก. ({:.2}% -> {:.2}%)",
                before.loss_kg, after.loss_kg, before.loss_percent, after.loss_percent
            ));
        }
    }

    // Summarize individual output line changes by (product_name, warehouse_name)
    let mut old_out_map: HashMap<(String, String), f64> = HashMap::new();
    for o in &before.outputs {
        *old_out_map
            .entry((o.product_name_snapshot.clone(), o.warehouse_name_snapshot.clone()))
            .or_insert(0.0) += o.quantity_kg;
    }
    let mut new_out_map: HashMap<(String, String), f64> = HashMap::new();
    for o in &after.outputs {
        *new_out_map
            .entry((o.product_name_snapshot.clone(), o.warehouse_name_snapshot.clone()))
            .or_insert(0.0) += o.quantity_kg;
    }
    let mut all_out_keys: Vec<(String, String)> = old_out_map
        .keys()
        .chain(new_out_map.keys())
        .cloned()
        .collect();
    all_out_keys.sort();
    all_out_keys.dedup();

    for key in all_out_keys {
        let old_q = old_out_map.get(&key).copied().unwrap_or(0.0);
        let new_q = new_out_map.get(&key).copied().unwrap_or(0.0);
        if (old_q - new_q).abs() > 0.005 {
            if old_q <= 0.005 {
                parts.push(format!("เพิ่มผลผลิต {} ({}): +{:.2} กก.", key.0, key.1, new_q));
            } else if new_q <= 0.005 {
                parts.push(format!("ลบผลผลิต {} ({}): -{:.2} กก.", key.0, key.1, old_q));
            } else {
                parts.push(format!(
                    "แก้ผลผลิต {} ({}): {:.2} -> {:.2} กก.",
                    key.0, key.1, old_q, new_q
                ));
            }
        }
    }

    if before.remarks.trim() != after.remarks.trim() {
        parts.push("แก้ไขหมายเหตุ".into());
    }

    if parts.is_empty() {
        "ปรับปรุงรายละเอียดรายการสีข้าว".into()
    } else {
        parts.join(" | ")
    }
}

fn edit_milling_batch_inner(
    tx: &Connection,
    username: &str,
    user: &crate::security::auth::SessionUser,
    req: EditMillingBatchRequest,
) -> AppResult<MillingBatch> {
    let reason = req.reason.trim().to_string();
    if reason.is_empty() {
        return Err(AppError::Validation("กรุณาระบุเหตุผลในการแก้ไขรอบการสี".into()));
    }

    let before = fetch_batch_by_id(tx, req.batch_id)?;
    if before.status == "voided" {
        return Err(AppError::Validation(
            "ไม่สามารถแก้ไขรอบการสีที่ถูกยกเลิกไปแล้วได้".into(),
        ));
    }
    if req.inputs.is_empty() {
        return Err(AppError::Validation(
            "กรุณาระบุรายการข้าวเปลือกที่เบิกเข้าสีอย่างน้อย 1 รายการ".into(),
        ));
    }

    // Resolve new inputs
    let mut resolved_inputs = Vec::with_capacity(req.inputs.len());
    let mut total_input_kg = 0.0;
    for row in &req.inputs {
        if !row.quantity_kg.is_finite() || row.quantity_kg <= 0.0 {
            return Err(AppError::Validation(
                "น้ำหนักข้าวเปลือกที่เบิกเข้าสีทุกรายการต้องมากกว่า 0 กก.".into(),
            ));
        }
        let wh_name = resolve_warehouse_name(tx, row.warehouse_id)?;
        let (pid, prod_name, prod_cat) = resolve_product_snapshot(
            tx,
            row.product_id,
            &row.product_name,
            &row.product_category,
        )?;
        let qty = round2(row.quantity_kg);
        total_input_kg += qty;
        resolved_inputs.push(ResolvedLine {
            warehouse_id: row.warehouse_id,
            warehouse_name: wh_name,
            product_id: pid,
            product_name: prod_name,
            product_category: prod_cat,
            quantity_kg: qty,
        });
    }
    total_input_kg = round2(total_input_kg);

    // Compute input stock deltas per (warehouse_id, product_id/name)
    type StockKey = (i64, String);
    type StockAgg = (String, Option<i64>, String, String, f64); // (wh_name, pid, prod_name, cat, qty)
    let mut old_in_map: HashMap<StockKey, StockAgg> = HashMap::new();
    for inp in &before.inputs {
        let pkey = product_stock_key(inp.product_id, &inp.product_name_snapshot);
        let e = old_in_map
            .entry((inp.warehouse_id, pkey))
            .or_insert_with(|| {
                (
                    inp.warehouse_name_snapshot.clone(),
                    inp.product_id,
                    inp.product_name_snapshot.clone(),
                    inp.product_category_snapshot.clone(),
                    0.0,
                )
            });
        e.4 = round2(e.4 + inp.quantity_kg);
    }

    let mut new_in_map: HashMap<StockKey, StockAgg> = HashMap::new();
    for inp in &resolved_inputs {
        let pkey = product_stock_key(inp.product_id, &inp.product_name);
        let e = new_in_map
            .entry((inp.warehouse_id, pkey))
            .or_insert_with(|| {
                (
                    inp.warehouse_name.clone(),
                    inp.product_id,
                    inp.product_name.clone(),
                    inp.product_category.clone(),
                    0.0,
                )
            });
        e.4 = round2(e.4 + inp.quantity_kg);
    }

    let mut all_in_keys: Vec<StockKey> = old_in_map
        .keys()
        .chain(new_in_map.keys())
        .cloned()
        .collect();
    all_in_keys.sort();
    all_in_keys.dedup();

    // Strict stock block check whenever new input withdrawal exceeds old withdrawal.
    for key in &all_in_keys {
        let old_q = old_in_map.get(key).map(|v| v.4).unwrap_or(0.0);
        let new_q = new_in_map.get(key).map(|v| v.4).unwrap_or(0.0);
        let extra_needed = round2(new_q - old_q);
        if extra_needed > 1e-6 {
            let (wh_name, pid, prod_name) = new_in_map
                .get(key)
                .map(|v| (v.0.as_str(), v.1, v.2.as_str()))
                .unwrap_or(("โกดัง", None, key.1.as_str()));
            let available = get_available_stock_kg_by_product(tx, key.0, pid, prod_name)?;
            if available + 1e-6 < extra_needed {
                return Err(AppError::Validation(format!(
                    "สต็อก \"{}\" ในโกดัง \"{}\" ไม่เพียงพอสำหรับการเพิ่มยอดเบิก (คงเหลือ {:.2} กก., ต้องการเบิกเพิ่ม {:.2} กก.)",
                    prod_name, wh_name, available, extra_needed
                )));
            }
        }
    }

    // Resolve outputs if batch is completed
    let mut resolved_outputs: Option<(Vec<ResolvedLine>, crate::domain::milling::MillingCalcResult)> =
        None;
    if before.status == "completed" {
        let out_rows = req.outputs.as_ref().ok_or_else(|| {
            AppError::Validation("กรุณาระบุรายการผลผลิตหลังสีอย่างน้อย 1 รายการ".into())
        })?;
        if out_rows.is_empty() {
            return Err(AppError::Validation(
                "กรุณาระบุรายการผลผลิตหลังสีอย่างน้อย 1 รายการ".into(),
            ));
        }
        let mut lines = Vec::with_capacity(out_rows.len());
        let mut calc_inputs = Vec::with_capacity(out_rows.len());
        for row in out_rows {
            if !row.quantity_kg.is_finite() || row.quantity_kg <= 0.0 {
                return Err(AppError::Validation(
                    "น้ำหนักผลผลิตทุกรายการต้องมากกว่า 0 กก.".into(),
                ));
            }
            let wh_name = resolve_warehouse_name(tx, row.warehouse_id)?;
            let (pid, prod_name, prod_cat) = resolve_product_snapshot(
                tx,
                row.product_id,
                &row.product_name,
                &row.product_category,
            )?;
            let qty = round2(row.quantity_kg);
            calc_inputs.push(MillingOutputCalcInput {
                product_category: prod_cat.clone(),
                quantity_kg: qty,
            });
            lines.push(ResolvedLine {
                warehouse_id: row.warehouse_id,
                warehouse_name: wh_name,
                product_id: pid,
                product_name: prod_name,
                product_category: prod_cat,
                quantity_kg: qty,
            });
        }
        let calc = calculate_milling(total_input_kg, &calc_inputs)?;
        resolved_outputs = Some((lines, calc));
    }

    let prev_rev: i64 = tx.query_row(
        "SELECT COALESCE(MAX(revision_no), 0) FROM milling_revisions WHERE batch_id = ?1",
        params![before.id],
        |r| r.get(0),
    )?;
    let next_rev = prev_rev + 1;
    let now = Local::now().to_rfc3339();
    let remarks = req.remarks.trim().to_string();

    // Post stock adjustment movements for input deltas (negative when withdrawing more, positive when reducing).
    for key in &all_in_keys {
        let old_entry = old_in_map.get(key);
        let new_entry = new_in_map.get(key);
        let old_q = old_entry.map(|v| v.4).unwrap_or(0.0);
        let new_q = new_entry.map(|v| v.4).unwrap_or(0.0);
        let movement_delta = round2(old_q - new_q);
        if movement_delta.abs() > 1e-6 {
            let (wh_name, pid, prod_name, cat) = new_entry
                .or(old_entry)
                .map(|v| (v.0.as_str(), v.1, v.2.as_str(), v.3.as_str()))
                .unwrap();
            record_stock_movement(
                tx,
                key.0,
                wh_name,
                pid,
                prod_name,
                cat,
                "adjust",
                movement_delta,
                &before.batch_no,
                &format!(
                    "แก้ไขรอบสี {} (ครั้งที่ {}): {} [ปรับข้าวเปลือกเข้าสี]",
                    before.batch_no, next_rev, reason
                ),
                username,
            )?;
        }
    }

    // Replace milling_inputs
    tx.execute("DELETE FROM milling_inputs WHERE batch_id = ?1", params![before.id])?;
    for line in &resolved_inputs {
        tx.execute(
            "INSERT INTO milling_inputs (
                batch_id, warehouse_id, warehouse_name_snapshot, product_id,
                product_name_snapshot, product_category_snapshot, quantity_kg
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                before.id,
                line.warehouse_id,
                line.warehouse_name,
                line.product_id,
                line.product_name,
                line.product_category,
                line.quantity_kg
            ],
        )?;
    }

    // If completed, post stock adjustment movements for output deltas and replace milling_outputs.
    if let Some((out_lines, calc)) = resolved_outputs {
        let mut old_out_map: HashMap<StockKey, StockAgg> = HashMap::new();
        for o in &before.outputs {
            let pkey = product_stock_key(o.product_id, &o.product_name_snapshot);
            let e = old_out_map
                .entry((o.warehouse_id, pkey))
                .or_insert_with(|| {
                    (
                        o.warehouse_name_snapshot.clone(),
                        o.product_id,
                        o.product_name_snapshot.clone(),
                        o.product_category_snapshot.clone(),
                        0.0,
                    )
                });
            e.4 = round2(e.4 + o.quantity_kg);
        }

        let mut new_out_map: HashMap<StockKey, StockAgg> = HashMap::new();
        for o in &out_lines {
            let pkey = product_stock_key(o.product_id, &o.product_name);
            let e = new_out_map
                .entry((o.warehouse_id, pkey))
                .or_insert_with(|| {
                    (
                        o.warehouse_name.clone(),
                        o.product_id,
                        o.product_name.clone(),
                        o.product_category.clone(),
                        0.0,
                    )
                });
            e.4 = round2(e.4 + o.quantity_kg);
        }

        let mut all_out_keys: Vec<StockKey> = old_out_map
            .keys()
            .chain(new_out_map.keys())
            .cloned()
            .collect();
        all_out_keys.sort();
        all_out_keys.dedup();

        for key in &all_out_keys {
            let old_entry = old_out_map.get(key);
            let new_entry = new_out_map.get(key);
            let old_q = old_entry.map(|v| v.4).unwrap_or(0.0);
            let new_q = new_entry.map(|v| v.4).unwrap_or(0.0);
            let movement_delta = round2(new_q - old_q);
            if movement_delta.abs() > 1e-6 {
                let (wh_name, pid, prod_name, cat) = new_entry
                    .or(old_entry)
                    .map(|v| (v.0.as_str(), v.1, v.2.as_str(), v.3.as_str()))
                    .unwrap();
                record_stock_movement(
                    tx,
                    key.0,
                    wh_name,
                    pid,
                    prod_name,
                    cat,
                    "adjust",
                    movement_delta,
                    &before.batch_no,
                    &format!(
                        "แก้ไขรอบสี {} (ครั้งที่ {}): {} [ปรับผลผลิตหลังสี]",
                        before.batch_no, next_rev, reason
                    ),
                    username,
                )?;
            }
        }

        tx.execute("DELETE FROM milling_outputs WHERE batch_id = ?1", params![before.id])?;
        for (line, row_pct) in out_lines.iter().zip(calc.row_yield_percents.iter()) {
            tx.execute(
                "INSERT INTO milling_outputs (
                    batch_id, warehouse_id, warehouse_name_snapshot, product_id,
                    product_name_snapshot, product_category_snapshot, quantity_kg, yield_percent
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    before.id,
                    line.warehouse_id,
                    line.warehouse_name,
                    line.product_id,
                    line.product_name,
                    line.product_category,
                    line.quantity_kg,
                    row_pct
                ],
            )?;
        }

        tx.execute(
            "UPDATE milling_batches
             SET total_input_kg = ?1,
                 total_output_kg = ?2,
                 milled_rice_kg = ?3,
                 loss_kg = ?4,
                 loss_percent = ?5,
                 yield_percent = ?6,
                 milled_rice_percent = ?7,
                 remarks = ?8,
                 updated_at = ?9
             WHERE id = ?10",
            params![
                calc.total_input_kg,
                calc.total_output_kg,
                calc.milled_rice_kg,
                calc.loss_kg,
                calc.loss_percent,
                calc.yield_percent,
                calc.milled_rice_percent,
                remarks,
                now,
                before.id
            ],
        )?;
    } else {
        tx.execute(
            "UPDATE milling_batches
             SET total_input_kg = ?1,
                 remarks = ?2,
                 updated_at = ?3
             WHERE id = ?4",
            params![total_input_kg, remarks, now, before.id],
        )?;
    }

    let after_without_new_rev = fetch_batch_by_id(tx, before.id)?;
    let summary_note = build_revision_summary_note(&before, &after_without_new_rev);
    let before_json = serde_json::to_string(&before).unwrap_or_default();
    let after_json = serde_json::to_string(&after_without_new_rev).unwrap_or_default();

    tx.execute(
        "INSERT INTO milling_revisions (
            batch_id, revision_no, reason, summary_note, before_json, after_json, edited_by, edited_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            before.id,
            next_rev,
            reason,
            summary_note,
            before_json,
            after_json,
            username,
            now
        ],
    )?;

    let after = fetch_batch_by_id(tx, before.id)?;
    write_audit_log(
        tx,
        user,
        "EDIT_MILLING",
        "milling_batch",
        &after.batch_no,
        Some(before_json),
        Some(after_json),
    )?;

    Ok(after)
}

#[tauri::command]
pub fn start_milling_batch(
    state: State<AppState>,
    req: StartMillingBatchRequest,
) -> AppResult<MillingBatch> {
    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "milling.create")?
    };

    let batch = with_transaction(
        &mut conn,
        &state.paths.logs_dir,
        "START_MILLING_BATCH",
        &user.username,
        |tx| {
            let b = start_milling_batch_inner(tx, &user.username, &user, req)?;
            outbox::enqueue_milling_batch(tx, b.id, "insert")?;
            Ok(b)
        },
    )?;
    state.notify_sync();
    Ok(batch)
}

#[tauri::command]
pub fn complete_milling_batch(
    state: State<AppState>,
    req: CompleteMillingBatchRequest,
) -> AppResult<MillingBatch> {
    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "milling.create")?
    };

    let batch = with_transaction(
        &mut conn,
        &state.paths.logs_dir,
        "COMPLETE_MILLING_BATCH",
        &user.username,
        |tx| {
            let b = complete_milling_batch_inner(tx, &user.username, &user, req)?;
            outbox::enqueue_milling_batch(tx, b.id, "update")?;
            Ok(b)
        },
    )?;
    state.notify_sync();
    Ok(batch)
}

#[tauri::command]
pub fn edit_milling_batch(
    state: State<AppState>,
    req: EditMillingBatchRequest,
) -> AppResult<MillingBatch> {
    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "milling.edit")?
    };

    let batch = with_transaction(
        &mut conn,
        &state.paths.logs_dir,
        "EDIT_MILLING_BATCH",
        &user.username,
        |tx| {
            let b = edit_milling_batch_inner(tx, &user.username, &user, req)?;
            outbox::enqueue_milling_batch(tx, b.id, "update")?;
            Ok(b)
        },
    )?;
    state.notify_sync();
    Ok(batch)
}

#[tauri::command]
pub fn list_milling_batches(
    state: State<AppState>,
    filter: ListMillingFilter,
) -> AppResult<Vec<MillingBatch>> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "milling.view")?;
    }

    let mut sql = String::from(
        "SELECT id, run_id, batch_no, status, started_at, completed_at,
                total_input_kg, total_output_kg, milled_rice_kg,
                loss_kg, loss_percent, yield_percent, milled_rice_percent,
                remarks, void_reason, voided_by, voided_at,
                created_by, created_at, updated_at
         FROM milling_batches
         WHERE 1 = 1",
    );

    let mut values: Vec<rusqlite::types::Value> = Vec::new();

    if let Some(status) = filter.status.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        sql.push_str(" AND status = ?");
        values.push(rusqlite::types::Value::Text(status.to_string()));
    }
    if let Some(df) = filter.date_from.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        sql.push_str(" AND substr(started_at, 1, 10) >= ?");
        values.push(rusqlite::types::Value::Text(df.to_string()));
    }
    if let Some(dt) = filter.date_to.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        sql.push_str(" AND substr(started_at, 1, 10) <= ?");
        values.push(rusqlite::types::Value::Text(dt.to_string()));
    }
    if let Some(q) = filter.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let like = format!("%{}%", q);
        sql.push_str(
            " AND (batch_no LIKE ? OR remarks LIKE ?
               OR EXISTS (SELECT 1 FROM milling_inputs mi WHERE mi.batch_id = milling_batches.id AND (mi.product_name_snapshot LIKE ? OR mi.warehouse_name_snapshot LIKE ?))
               OR EXISTS (SELECT 1 FROM milling_outputs mo WHERE mo.batch_id = milling_batches.id AND (mo.product_name_snapshot LIKE ? OR mo.warehouse_name_snapshot LIKE ?)))",
        );
        for _ in 0..6 {
            values.push(rusqlite::types::Value::Text(like.clone()));
        }
    }

    let limit = filter.limit.unwrap_or(200).clamp(1, 1000);
    sql.push_str(" ORDER BY started_at DESC, id DESC LIMIT ?");
    values.push(rusqlite::types::Value::Integer(limit));

    let mut stmt = conn.prepare(&sql)?;
    let mut batches = stmt
        .query_map(rusqlite::params_from_iter(values), |r| {
            Ok(MillingBatch {
                id: r.get(0)?,
                run_id: r.get(1)?,
                batch_no: r.get(2)?,
                status: r.get(3)?,
                started_at: r.get(4)?,
                completed_at: r.get(5)?,
                total_input_kg: r.get(6)?,
                total_output_kg: r.get(7)?,
                milled_rice_kg: r.get(8)?,
                loss_kg: r.get(9)?,
                loss_percent: r.get(10)?,
                yield_percent: r.get(11)?,
                milled_rice_percent: r.get(12)?,
                remarks: r.get(13)?,
                void_reason: r.get(14)?,
                voided_by: r.get(15)?,
                voided_at: r.get(16)?,
                created_by: r.get(17)?,
                created_at: r.get(18)?,
                updated_at: r.get(19)?,
                inputs: Vec::new(),
                outputs: Vec::new(),
                revisions: Vec::new(),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    for b in &mut batches {
        b.inputs = fetch_inputs_for_batch(&conn, b.id)?;
        b.outputs = fetch_outputs_for_batch(&conn, b.id)?;
        b.revisions = fetch_revisions_for_batch(&conn, b.id)?;
    }

    Ok(batches)
}

#[tauri::command]
pub fn get_milling_batch(state: State<AppState>, batch_id: i64) -> AppResult<MillingBatch> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "milling.view")?;
    }

    fetch_batch_by_id(&conn, batch_id)
}

#[tauri::command]
pub fn void_milling_batch(
    state: State<AppState>,
    batch_id: i64,
    reason: String,
) -> AppResult<MillingBatch> {
    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let admin = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "milling.void")?
    };

    let batch = with_transaction(
        &mut conn,
        &state.paths.logs_dir,
        "VOID_MILLING_BATCH",
        &admin.username,
        |tx| {
            let b = void_milling_batch_inner(tx, &admin, batch_id, reason)?;
            outbox::enqueue_milling_batch(tx, b.id, "update")?;
            Ok(b)
        },
    )?;
    state.notify_sync();
    Ok(batch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrations::run_migrations;
    use crate::security::auth::SessionUser;

    fn setup_test_db() -> (Connection, SessionUser, i64, i64) {
        let conn = Connection::open_in_memory().expect("in-memory sqlite");
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        run_migrations(&conn).unwrap();

        let now = Local::now().to_rfc3339();
        conn.execute(
            "INSERT INTO warehouses (code, name, location, capacity_tons, is_active, created_at)
             VALUES ('WH1', 'โกดังข้าวเปลือก 1', '', 500, 1, ?1)",
            params![now],
        )
        .unwrap();
        let wh1 = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO warehouses (code, name, location, capacity_tons, is_active, created_at)
             VALUES ('WH2', 'โกดังข้าวสาร', '', 500, 1, ?1)",
            params![now],
        )
        .unwrap();
        let wh2 = conn.last_insert_rowid();

        let products = [
            ("P001", "ข้าวเปลือกหอมมะลิ 105", "paddy"),
            ("M001", "ข้าวสารหอมมะลิ 100%", "milled_rice"),
            ("R001", "รำละเอียด", "bran"),
            ("R002", "รำหยาบ", "bran"),
            ("H001", "แกลบดิบ", "husk"),
        ];
        for (code, name, cat) in products {
            conn.execute(
                "INSERT INTO products (code, name, category, default_price, default_price_unit, default_warehouse_id, is_active, created_at)
                 VALUES (?1, ?2, ?3, 10, 'kg', ?4, 1, ?5)",
                params![code, name, cat, wh1, now],
            )
            .unwrap();
        }

        // Seed 1,000 kg of paddy into WH1.
        record_stock_movement(
            &conn,
            wh1,
            "โกดังข้าวเปลือก 1",
            Some(1),
            "ข้าวเปลือกหอมมะลิ 105",
            "paddy",
            "in",
            1000.0,
            "BUY-TEST-0001",
            "seed",
            "admin",
        )
        .unwrap();

        let admin = SessionUser {
            id: 1,
            username: "admin".into(),
            full_name: "Admin".into(),
            role: "admin".into(),
            role_id: 1,
            role_code: "super_admin".into(),
            role_name: "ผู้ดูแลระบบสูงสุด".into(),
            is_super_admin: true,
            permissions: vec![],
            must_change_password: false,
        };

        (conn, admin, wh1, wh2)
    }

    #[test]
    fn strict_stock_blocks_over_withdrawal_including_duplicate_rows() {
        let (conn, admin, wh1, _) = setup_test_db();
        let req = StartMillingBatchRequest {
            run_id: None,
            inputs: vec![
                MillingInputRowReq {
                    warehouse_id: wh1,
                    product_id: Some(1),
                    product_name: "ข้าวเปลือกหอมมะลิ 105".into(),
                    product_category: "paddy".into(),
                    quantity_kg: 600.0,
                },
                MillingInputRowReq {
                    warehouse_id: wh1,
                    product_id: Some(1),
                    product_name: "ข้าวเปลือกหอมมะลิ 105".into(),
                    product_category: "paddy".into(),
                    quantity_kg: 500.0,
                },
            ],
            outputs: None,
            remarks: "".into(),
        };

        let err = start_milling_batch_inner(&conn, &admin.username, &admin, req).unwrap_err();
        assert!(err.to_string().contains("ไม่เพียงพอ"));
        assert_eq!(
            get_available_stock_kg(&conn, wh1, "ข้าวเปลือกหอมมะลิ 105").unwrap(),
            1000.0
        );
    }

    #[test]
    fn two_stage_milling_and_void_reversal_restores_exact_stock() {
        let (conn, admin, wh1, wh2) = setup_test_db();

        let started = start_milling_batch_inner(
            &conn,
            &admin.username,
            &admin,
            StartMillingBatchRequest {
                run_id: None,
                inputs: vec![MillingInputRowReq {
                    warehouse_id: wh1,
                    product_id: Some(1),
                    product_name: "ข้าวเปลือกหอมมะลิ 105".into(),
                    product_category: "paddy".into(),
                    quantity_kg: 1000.0,
                }],
                outputs: None,
                remarks: "รอบทดสอบ".into(),
            },
        )
        .expect("start milling");

        assert_eq!(started.status, "in_progress");
        assert_eq!(
            get_available_stock_kg(&conn, wh1, "ข้าวเปลือกหอมมะลิ 105").unwrap(),
            0.0
        );

        let completed = complete_milling_batch_inner(
            &conn,
            &admin.username,
            &admin,
            CompleteMillingBatchRequest {
                batch_id: started.id,
                outputs: vec![
                    MillingOutputRowReq {
                        warehouse_id: wh2,
                        product_id: Some(2),
                        product_name: "ข้าวสารหอมมะลิ 100%".into(),
                        product_category: "milled_rice".into(),
                        quantity_kg: 630.0,
                    },
                    MillingOutputRowReq {
                        warehouse_id: wh2,
                        product_id: Some(3),
                        product_name: "รำละเอียด".into(),
                        product_category: "bran".into(),
                        quantity_kg: 80.0,
                    },
                    MillingOutputRowReq {
                        warehouse_id: wh2,
                        product_id: Some(4),
                        product_name: "รำหยาบ".into(),
                        product_category: "bran".into(),
                        quantity_kg: 40.0,
                    },
                    MillingOutputRowReq {
                        warehouse_id: wh2,
                        product_id: Some(5),
                        product_name: "แกลบดิบ".into(),
                        product_category: "husk".into(),
                        quantity_kg: 210.0,
                    },
                ],
                remarks: None,
            },
        )
        .expect("complete milling");

        assert_eq!(completed.status, "completed");
        assert_eq!(completed.total_output_kg, 960.0);
        assert_eq!(completed.loss_kg, 40.0);
        assert_eq!(completed.loss_percent, 4.0);
        assert_eq!(completed.milled_rice_percent, 63.0);
        assert_eq!(
            get_available_stock_kg(&conn, wh2, "ข้าวสารหอมมะลิ 100%").unwrap(),
            630.0
        );

        let voided = void_milling_batch_inner(&conn, &admin, completed.id, "บันทึกผิดรอบ".into())
            .expect("void milling");
        assert_eq!(voided.status, "voided");
        assert_eq!(
            get_available_stock_kg(&conn, wh1, "ข้าวเปลือกหอมมะลิ 105").unwrap(),
            1000.0
        );
        assert_eq!(
            get_available_stock_kg(&conn, wh2, "ข้าวสารหอมมะลิ 100%").unwrap(),
            0.0
        );
        assert_eq!(get_available_stock_kg(&conn, wh2, "รำละเอียด").unwrap(), 0.0);
        assert_eq!(get_available_stock_kg(&conn, wh2, "รำหยาบ").unwrap(), 0.0);
        assert_eq!(get_available_stock_kg(&conn, wh2, "แกลบดิบ").unwrap(), 0.0);
    }

    #[test]
    fn edit_completed_milling_adjusts_stock_and_records_revision() {
        let (conn, admin, wh1, wh2) = setup_test_db();

        let batch = start_milling_batch_inner(
            &conn,
            &admin.username,
            &admin,
            StartMillingBatchRequest {
                run_id: None,
                inputs: vec![MillingInputRowReq {
                    warehouse_id: wh1,
                    product_id: Some(1),
                    product_name: "ข้าวเปลือกหอมมะลิ 105".into(),
                    product_category: "paddy".into(),
                    quantity_kg: 1000.0,
                }],
                outputs: Some(vec![
                    MillingOutputRowReq {
                        warehouse_id: wh2,
                        product_id: Some(2),
                        product_name: "ข้าวสารหอมมะลิ 100%".into(),
                        product_category: "milled_rice".into(),
                        quantity_kg: 600.0,
                    },
                    MillingOutputRowReq {
                        warehouse_id: wh2,
                        product_id: Some(3),
                        product_name: "รำละเอียด".into(),
                        product_category: "bran".into(),
                        quantity_kg: 100.0,
                    },
                ]),
                remarks: "รอบแรก".into(),
            },
        )
        .expect("create and complete");

        // Edit outputs: rice 600 -> 640, bran 100 -> 80, add husk 230
        let edited = edit_milling_batch_inner(
            &conn,
            &admin.username,
            &admin,
            EditMillingBatchRequest {
                batch_id: batch.id,
                inputs: vec![MillingInputRowReq {
                    warehouse_id: wh1,
                    product_id: Some(1),
                    product_name: "ข้าวเปลือกหอมมะลิ 105".into(),
                    product_category: "paddy".into(),
                    quantity_kg: 1000.0,
                }],
                outputs: Some(vec![
                    MillingOutputRowReq {
                        warehouse_id: wh2,
                        product_id: Some(2),
                        product_name: "ข้าวสารหอมมะลิ 100%".into(),
                        product_category: "milled_rice".into(),
                        quantity_kg: 640.0,
                    },
                    MillingOutputRowReq {
                        warehouse_id: wh2,
                        product_id: Some(3),
                        product_name: "รำละเอียด".into(),
                        product_category: "bran".into(),
                        quantity_kg: 80.0,
                    },
                    MillingOutputRowReq {
                        warehouse_id: wh2,
                        product_id: Some(5),
                        product_name: "แกลบดิบ".into(),
                        product_category: "husk".into(),
                        quantity_kg: 230.0,
                    },
                ]),
                remarks: "แก้ยอดหลังชั่งใหม่".into(),
                reason: "ชั่งน้ำหนักผลผลิตใหม่".into(),
            },
        )
        .expect("edit milling");

        assert_eq!(edited.total_output_kg, 950.0);
        assert_eq!(edited.loss_kg, 50.0);
        assert_eq!(edited.revisions.len(), 1);
        assert_eq!(edited.revisions[0].revision_no, 1);
        assert_eq!(edited.revisions[0].reason, "ชั่งน้ำหนักผลผลิตใหม่");
        assert!(edited.revisions[0].summary_note.contains("ผลผลิตรวม"));

        assert_eq!(
            get_available_stock_kg(&conn, wh2, "ข้าวสารหอมมะลิ 100%").unwrap(),
            640.0
        );
        assert_eq!(get_available_stock_kg(&conn, wh2, "รำละเอียด").unwrap(), 80.0);
        assert_eq!(get_available_stock_kg(&conn, wh2, "แกลบดิบ").unwrap(), 230.0);

        // Voiding after edit must still restore exact original stock (1000 paddy, 0 outputs).
        void_milling_batch_inner(&conn, &admin, edited.id, "ทดสอบยกเลิกหลังแก้".into())
            .expect("void after edit");
        assert_eq!(
            get_available_stock_kg(&conn, wh1, "ข้าวเปลือกหอมมะลิ 105").unwrap(),
            1000.0
        );
        assert_eq!(
            get_available_stock_kg(&conn, wh2, "ข้าวสารหอมมะลิ 100%").unwrap(),
            0.0
        );
        assert_eq!(get_available_stock_kg(&conn, wh2, "รำละเอียด").unwrap(), 0.0);
        assert_eq!(get_available_stock_kg(&conn, wh2, "แกลบดิบ").unwrap(), 0.0);
    }
}
