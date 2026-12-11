use chrono::Local;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::db::{with_transaction, write_audit_log};
use crate::error::{AppError, AppResult};
use crate::security::rbac::{require_any_permission, require_permission};
use crate::state::AppState;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Company {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub phone: String,
    pub address: String,
    pub tax_id: String,
    pub company_type: String,
    pub is_active: bool,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct UpsertCompanyRequest {
    pub id: Option<i64>,
    pub code: String,
    pub name: String,
    pub phone: String,
    pub address: String,
    pub tax_id: String,
    pub company_type: String,
    pub is_active: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Product {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub category: String,
    pub default_price: f64,
    pub default_price_unit: String,
    pub default_warehouse_id: Option<i64>,
    pub default_warehouse_name: String,
    pub is_active: bool,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct UpsertProductRequest {
    pub id: Option<i64>,
    pub code: String,
    pub name: String,
    pub category: String,
    pub default_price: f64,
    pub default_price_unit: String,
    pub default_warehouse_id: Option<i64>,
    pub is_active: bool,
}

#[tauri::command]
pub fn list_companies(state: State<AppState>, active_only: bool) -> AppResult<Vec<Company>> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_any_permission(
            &conn,
            &session,
            &["companies.view", "buy.view", "buy.create", "sell.view", "sell.create", "reports.view"],
        )?;
    }
    let sql = if active_only {
        "SELECT id, code, name, phone, address, tax_id, company_type, is_active, created_at
         FROM companies WHERE is_active = 1 ORDER BY name ASC"
    } else {
        "SELECT id, code, name, phone, address, tax_id, company_type, is_active, created_at
         FROM companies ORDER BY is_active DESC, name ASC"
    };

    let mut stmt = conn.prepare(sql)?;
    let list = stmt
        .query_map([], |r| {
            Ok(Company {
                id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                phone: r.get(3)?,
                address: r.get(4)?,
                tax_id: r.get(5)?,
                company_type: r.get(6)?,
                is_active: r.get::<_, i64>(7)? != 0,
                created_at: r.get(8)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(list)
}

#[tauri::command]
pub fn upsert_company(state: State<AppState>, req: UpsertCompanyRequest) -> AppResult<Company> {
    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "companies.manage")?
    };

    let code = req.code.trim().to_uppercase();
    let name = req.name.trim().to_string();
    if code.is_empty() || name.is_empty() {
        return Err(AppError::Validation("กรุณากรอกรหัสและชื่อบริษัท".into()));
    }

    let now = Local::now().to_rfc3339();

    with_transaction(&mut conn, &state.paths.logs_dir, "UPSERT_COMPANY", &user.username, |tx| {
        let id = if let Some(existing_id) = req.id {
            tx.execute(
                "UPDATE companies
                 SET code = ?1, name = ?2, phone = ?3, address = ?4, tax_id = ?5, company_type = ?6, is_active = ?7
                 WHERE id = ?8",
                params![
                    code,
                    name,
                    req.phone.trim(),
                    req.address.trim(),
                    req.tax_id.trim(),
                    req.company_type,
                    if req.is_active { 1 } else { 0 },
                    existing_id
                ],
            )?;
            write_audit_log(tx, &user, "UPDATE_COMPANY", "company", &existing_id.to_string(), None, Some(name.clone()))?;
            existing_id
        } else {
            tx.execute(
                "INSERT INTO companies (code, name, phone, address, tax_id, company_type, is_active, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    code,
                    name,
                    req.phone.trim(),
                    req.address.trim(),
                    req.tax_id.trim(),
                    req.company_type,
                    if req.is_active { 1 } else { 0 },
                    now
                ],
            )
            .map_err(|e| {
                if e.to_string().contains("UNIQUE") {
                    AppError::Validation("รหัสบริษัทนี้ซ้ำกับที่มีอยู่แล้ว".into())
                } else {
                    AppError::Database(e)
                }
            })?;
            let new_id = tx.last_insert_rowid();
            write_audit_log(tx, &user, "CREATE_COMPANY", "company", &new_id.to_string(), None, Some(name.clone()))?;
            new_id
        };

        let company = tx.query_row(
            "SELECT id, code, name, phone, address, tax_id, company_type, is_active, created_at FROM companies WHERE id = ?1",
            params![id],
            |r| {
                Ok(Company {
                    id: r.get(0)?,
                    code: r.get(1)?,
                    name: r.get(2)?,
                    phone: r.get(3)?,
                    address: r.get(4)?,
                    tax_id: r.get(5)?,
                    company_type: r.get(6)?,
                    is_active: r.get::<_, i64>(7)? != 0,
                    created_at: r.get(8)?,
                })
            },
        )?;

        Ok(company)
    })
}

#[tauri::command]
pub fn list_products(state: State<AppState>, active_only: bool) -> AppResult<Vec<Product>> {
    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_any_permission(
            &conn,
            &session,
            &[
                "products.view",
                "buy.view",
                "buy.create",
                "sell.view",
                "sell.create",
                "milling.view",
                "milling.create",
                "warehouse.view",
                "warehouse.adjust",
                "warehouse.transfer",
                "reports.view",
            ],
        )?;
    }
    let sql = if active_only {
        "SELECT p.id, p.code, p.name, p.category, p.default_price, p.default_price_unit,
                p.default_warehouse_id, COALESCE(w.name, ''), p.is_active, p.created_at
         FROM products p
         LEFT JOIN warehouses w ON w.id = p.default_warehouse_id
         WHERE p.is_active = 1 ORDER BY p.category ASC, p.name ASC"
    } else {
        "SELECT p.id, p.code, p.name, p.category, p.default_price, p.default_price_unit,
                p.default_warehouse_id, COALESCE(w.name, ''), p.is_active, p.created_at
         FROM products p
         LEFT JOIN warehouses w ON w.id = p.default_warehouse_id
         ORDER BY p.is_active DESC, p.category ASC, p.name ASC"
    };

    let mut stmt = conn.prepare(sql)?;
    let list = stmt
        .query_map([], |r| {
            Ok(Product {
                id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                category: r.get(3)?,
                default_price: r.get(4)?,
                default_price_unit: r.get(5)?,
                default_warehouse_id: r.get(6)?,
                default_warehouse_name: r.get(7)?,
                is_active: r.get::<_, i64>(8)? != 0,
                created_at: r.get(9)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(list)
}

#[tauri::command]
pub fn upsert_product(state: State<AppState>, req: UpsertProductRequest) -> AppResult<Product> {
    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let user = {
        let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "products.manage")?
    };

    let code = req.code.trim().to_uppercase();
    let name = req.name.trim().to_string();
    if code.is_empty() || name.is_empty() {
        return Err(AppError::Validation("กรุณากรอกรหัสและชื่อสินค้า".into()));
    }
    if req.default_price < 0.0 {
        return Err(AppError::Validation("ราคาต้องไม่ติดลบ".into()));
    }

    let now = Local::now().to_rfc3339();

    with_transaction(&mut conn, &state.paths.logs_dir, "UPSERT_PRODUCT", &user.username, |tx| {
        let id = if let Some(existing_id) = req.id {
            tx.execute(
                "UPDATE products
                 SET code = ?1, name = ?2, category = ?3, default_price = ?4, default_price_unit = ?5,
                     default_warehouse_id = ?6, is_active = ?7
                 WHERE id = ?8",
                params![
                    code,
                    name,
                    req.category,
                    req.default_price,
                    req.default_price_unit,
                    req.default_warehouse_id,
                    if req.is_active { 1 } else { 0 },
                    existing_id
                ],
            )?;
            write_audit_log(tx, &user, "UPDATE_PRODUCT", "product", &existing_id.to_string(), None, Some(name.clone()))?;
            existing_id
        } else {
            tx.execute(
                "INSERT INTO products (code, name, category, default_price, default_price_unit, default_warehouse_id, is_active, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    code,
                    name,
                    req.category,
                    req.default_price,
                    req.default_price_unit,
                    req.default_warehouse_id,
                    if req.is_active { 1 } else { 0 },
                    now
                ],
            )
            .map_err(|e| {
                if e.to_string().contains("UNIQUE") {
                    AppError::Validation("รหัสสินค้านี้ซ้ำกับที่มีอยู่แล้ว".into())
                } else {
                    AppError::Database(e)
                }
            })?;
            let new_id = tx.last_insert_rowid();
            write_audit_log(tx, &user, "CREATE_PRODUCT", "product", &new_id.to_string(), None, Some(name.clone()))?;
            new_id
        };

        let product = tx.query_row(
            "SELECT p.id, p.code, p.name, p.category, p.default_price, p.default_price_unit,
                    p.default_warehouse_id, COALESCE(w.name, ''), p.is_active, p.created_at
             FROM products p
             LEFT JOIN warehouses w ON w.id = p.default_warehouse_id
             WHERE p.id = ?1",
            params![id],
            |r| {
                Ok(Product {
                    id: r.get(0)?,
                    code: r.get(1)?,
                    name: r.get(2)?,
                    category: r.get(3)?,
                    default_price: r.get(4)?,
                    default_price_unit: r.get(5)?,
                    default_warehouse_id: r.get(6)?,
                    default_warehouse_name: r.get(7)?,
                    is_active: r.get::<_, i64>(8)? != 0,
                    created_at: r.get(9)?,
                })
            },
        )?;

        Ok(product)
    })
}
