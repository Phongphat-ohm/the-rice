use chrono::Local;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::db::{with_transaction, write_audit_log};
use crate::error::{AppError, AppResult};
use crate::security::auth::{
    hash_password, require_admin, require_auth, verify_password, SessionUser,
};
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct UserInfo {
    pub id: i64,
    pub username: String,
    pub full_name: String,
    pub role: String,
    pub is_active: bool,
    pub must_change_password: bool,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub password: String,
    pub full_name: String,
    pub role: String,
}

#[derive(Debug, Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[tauri::command]
pub fn login(state: State<AppState>, req: LoginRequest) -> AppResult<SessionUser> {
    let username = req.username.trim().to_lowercase();
    if username.is_empty() || req.password.is_empty() {
        return Err(AppError::Validation("กรุณากรอกชื่อผู้ใช้และรหัสผ่าน".into()));
    }

    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let row = conn.query_row(
        "SELECT id, username, password_hash, full_name, role, is_active, must_change_password
         FROM users WHERE LOWER(username) = ?1",
        params![username],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, i64>(6)?,
            ))
        },
    );

    let (id, uname, hash, full_name, role, is_active, must_change) = match row {
        Ok(v) => v,
        Err(_) => return Err(AppError::Validation("ชื่อผู้ใช้หรือรหัสผ่านไม่ถูกต้อง".into())),
    };

    if is_active == 0 {
        return Err(AppError::Validation("บัญชีผู้ใช้นี้ถูกระงับการใช้งาน".into()));
    }

    if !verify_password(&req.password, &hash) {
        return Err(AppError::Validation("ชื่อผู้ใช้หรือรหัสผ่านไม่ถูกต้อง".into()));
    }

    let user = SessionUser {
        id,
        username: uname,
        full_name,
        role,
        must_change_password: must_change != 0,
    };

    write_audit_log(&conn, &user, "LOGIN", "user", &user.id.to_string(), None, None)?;

    let mut session = state
        .session
        .lock()
        .map_err(|_| AppError::Internal("Session lock error".into()))?;
    *session = Some(user.clone());

    Ok(user)
}

#[tauri::command]
pub fn logout(state: State<AppState>) -> AppResult<()> {
    let mut session = state
        .session
        .lock()
        .map_err(|_| AppError::Internal("Session lock error".into()))?;
    if let Some(user) = session.take() {
        if let Ok(conn) = state.db.lock() {
            let _ = write_audit_log(&conn, &user, "LOGOUT", "user", &user.id.to_string(), None, None);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn get_current_user(state: State<AppState>) -> AppResult<Option<SessionUser>> {
    let session = state
        .session
        .lock()
        .map_err(|_| AppError::Internal("Session lock error".into()))?;
    Ok(session.clone())
}

#[tauri::command]
pub fn change_password(state: State<AppState>, req: ChangePasswordRequest) -> AppResult<SessionUser> {
    let mut session = state
        .session
        .lock()
        .map_err(|_| AppError::Internal("Session lock error".into()))?;
    let mut user = require_auth(&session)?;

    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    with_transaction(&mut conn, &state.paths.logs_dir, "CHANGE_PASSWORD", &user.username, |tx| {
        let current_hash: String = tx.query_row(
            "SELECT password_hash FROM users WHERE id = ?1",
            params![user.id],
            |r| r.get(0),
        )?;

        if !verify_password(&req.current_password, &current_hash) {
            return Err(AppError::Validation("รหัสผ่านเดิมไม่ถูกต้อง".into()));
        }

        let new_hash = hash_password(&req.new_password)?;
        tx.execute(
            "UPDATE users SET password_hash = ?1, must_change_password = 0 WHERE id = ?2",
            params![new_hash, user.id],
        )?;

        write_audit_log(tx, &user, "CHANGE_PASSWORD", "user", &user.id.to_string(), None, None)?;
        Ok(())
    })?;

    user.must_change_password = false;
    *session = Some(user.clone());
    Ok(user)
}

#[tauri::command]
pub fn list_users(state: State<AppState>) -> AppResult<Vec<UserInfo>> {
    let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
    require_admin(&session)?;

    let conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    let mut stmt = conn.prepare(
        "SELECT id, username, full_name, role, is_active, must_change_password, created_at
         FROM users ORDER BY id ASC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(UserInfo {
                id: r.get(0)?,
                username: r.get(1)?,
                full_name: r.get(2)?,
                role: r.get(3)?,
                is_active: r.get::<_, i64>(4)? != 0,
                must_change_password: r.get::<_, i64>(5)? != 0,
                created_at: r.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(rows)
}

#[tauri::command]
pub fn create_user(state: State<AppState>, req: CreateUserRequest) -> AppResult<UserInfo> {
    let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
    let admin = require_admin(&session)?;

    let username = req.username.trim().to_lowercase();
    let full_name = req.full_name.trim().to_string();
    if username.len() < 3 {
        return Err(AppError::Validation("ชื่อผู้ใช้ต้องมีอย่างน้อย 3 ตัวอักษร".into()));
    }
    if full_name.is_empty() {
        return Err(AppError::Validation("กรุณากรอกชื่อ-นามสกุล".into()));
    }
    if req.role != "admin" && req.role != "operator" {
        return Err(AppError::Validation("สิทธิ์ผู้ใช้ไม่ถูกต้อง".into()));
    }

    let hash = hash_password(&req.password)?;
    let now = Local::now().to_rfc3339();
    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;

    with_transaction(&mut conn, &state.paths.logs_dir, "CREATE_USER", &admin.username, |tx| {
        tx.execute(
            "INSERT INTO users (username, password_hash, full_name, role, is_active, must_change_password, created_at)
             VALUES (?1, ?2, ?3, ?4, 1, 0, ?5)",
            params![username, hash, full_name, req.role, now],
        )
        .map_err(|e| {
            if e.to_string().contains("UNIQUE") {
                AppError::Validation("ชื่อผู้ใช้นี้มีอยู่ในระบบแล้ว".into())
            } else {
                AppError::Database(e)
            }
        })?;

        let id = tx.last_insert_rowid();
        let created = UserInfo {
            id,
            username,
            full_name,
            role: req.role,
            is_active: true,
            must_change_password: false,
            created_at: now,
        };

        write_audit_log(
            tx,
            &admin,
            "CREATE_USER",
            "user",
            &id.to_string(),
            None,
            serde_json::to_string(&created).ok(),
        )?;

        Ok(created)
    })
}

#[tauri::command]
pub fn update_user_status(state: State<AppState>, user_id: i64, is_active: bool) -> AppResult<()> {
    let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
    let admin = require_admin(&session)?;

    if admin.id == user_id && !is_active {
        return Err(AppError::Validation("ไม่สามารถระงับบัญชีของตนเองได้".into()));
    }

    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    with_transaction(&mut conn, &state.paths.logs_dir, "UPDATE_USER_STATUS", &admin.username, |tx| {
        tx.execute(
            "UPDATE users SET is_active = ?1 WHERE id = ?2",
            params![if is_active { 1 } else { 0 }, user_id],
        )?;

        write_audit_log(
            tx,
            &admin,
            "UPDATE_USER_STATUS",
            "user",
            &user_id.to_string(),
            None,
            Some(format!(r#"{{"is_active":{}}}"#, is_active)),
        )?;
        Ok(())
    })
}

#[tauri::command]
pub fn reset_user_password(state: State<AppState>, user_id: i64, new_password: String) -> AppResult<()> {
    let session = state.session.lock().map_err(|_| AppError::Internal("Session lock error".into()))?;
    let admin = require_admin(&session)?;

    let hash = hash_password(&new_password)?;
    let mut conn = state.db.lock().map_err(|_| AppError::Internal("DB lock error".into()))?;
    with_transaction(&mut conn, &state.paths.logs_dir, "RESET_USER_PASSWORD", &admin.username, |tx| {
        tx.execute(
            "UPDATE users SET password_hash = ?1, must_change_password = 1 WHERE id = ?2",
            params![hash, user_id],
        )?;

        write_audit_log(
            tx,
            &admin,
            "RESET_USER_PASSWORD",
            "user",
            &user_id.to_string(),
            None,
            None,
        )?;
        Ok(())
    })
}
