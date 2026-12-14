use chrono::Local;
use rusqlite::{params, Connection};
use tauri::State;

use crate::db::{outbox, with_transaction, write_audit_log};
use crate::error::{AppError, AppResult};
use crate::security::auth::{
    build_session_user, hash_password, require_auth_allow_password_change, verify_password,
    SessionUser,
};
use crate::security::rbac::{
    count_active_super_admins, ensure_not_escalating, require_permission, resolve_user_access,
    validate_overrides, UserPermissionOverride,
};
use crate::state::AppState;

pub use the_rice_core::models::{
    ChangePasswordRequest, CreateUserRequest, LoginRequest, UpdateUserRequest, UserInfo,
};

fn load_user_info(conn: &Connection, user_id: i64) -> AppResult<UserInfo> {
    let row = conn
        .query_row(
            "SELECT u.id, u.username, u.full_name, u.role, u.role_id, r.code, r.name,
                    r.is_super_admin, u.is_active, u.must_change_password, u.created_at
             FROM users u
             JOIN roles r ON r.id = u.role_id
             WHERE u.id = ?1",
            params![user_id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, i64>(7)? != 0,
                    r.get::<_, i64>(8)? != 0,
                    r.get::<_, i64>(9)? != 0,
                    r.get::<_, String>(10)?,
                ))
            },
        )
        .map_err(|_| AppError::NotFound("ไม่พบผู้ใช้งานที่ระบุ".into()))?;

    let mut stmt = conn.prepare(
        "SELECT permission_key, effect FROM user_permission_overrides
         WHERE user_id = ?1 ORDER BY permission_key ASC",
    )?;
    let overrides = stmt
        .query_map(params![user_id], |r| {
            Ok(UserPermissionOverride {
                permission_key: r.get(0)?,
                effect: r.get(1)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(UserInfo {
        id: row.0,
        username: row.1,
        full_name: row.2,
        role: row.3,
        role_id: row.4,
        role_code: row.5,
        role_name: row.6,
        is_super_admin: row.7,
        is_active: row.8,
        must_change_password: row.9,
        overrides,
        created_at: row.10,
    })
}

fn load_role_meta(conn: &Connection, role_id: i64) -> AppResult<(bool, Vec<String>)> {
    let is_super_admin: i64 = conn
        .query_row(
            "SELECT is_super_admin FROM roles WHERE id = ?1",
            params![role_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::Validation("ไม่พบบทบาทที่เลือกในระบบ".into()))?;

    let mut stmt =
        conn.prepare("SELECT permission_key FROM role_permissions WHERE role_id = ?1")?;
    let perms = stmt
        .query_map(params![role_id], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;

    Ok((is_super_admin != 0, perms))
}

#[tauri::command]
pub fn login(state: State<AppState>, req: LoginRequest) -> AppResult<SessionUser> {
    let username = req.username.trim().to_lowercase();
    if username.is_empty() || req.password.is_empty() {
        return Err(AppError::Validation("กรุณากรอกชื่อผู้ใช้และรหัสผ่าน".into()));
    }

    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let row = conn.query_row(
        "SELECT id, password_hash, is_active FROM users WHERE LOWER(username) = ?1",
        params![username],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)),
    );

    let (id, hash, is_active) = match row {
        Ok(v) => v,
        Err(_) => return Err(AppError::Validation("ชื่อผู้ใช้หรือรหัสผ่านไม่ถูกต้อง".into())),
    };

    if is_active == 0 {
        return Err(AppError::Validation("บัญชีผู้ใช้นี้ถูกระงับการใช้งาน".into()));
    }

    if !verify_password(&req.password, &hash) {
        return Err(AppError::Validation("ชื่อผู้ใช้หรือรหัสผ่านไม่ถูกต้อง".into()));
    }

    let user = build_session_user(&conn, id)?;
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
    let mut session = state
        .session
        .lock()
        .map_err(|_| AppError::Internal("Session lock error".into()))?;
    let current_id = match session.as_ref() {
        Some(u) => u.id,
        None => return Ok(None),
    };

    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    match build_session_user(&conn, current_id) {
        Ok(fresh) => {
            *session = Some(fresh.clone());
            Ok(Some(fresh))
        }
        Err(_) => {
            *session = None;
            Ok(None)
        }
    }
}

#[tauri::command]
pub fn change_password(state: State<AppState>, req: ChangePasswordRequest) -> AppResult<SessionUser> {
    let mut session = state
        .session
        .lock()
        .map_err(|_| AppError::Internal("Session lock error".into()))?;
    let user = require_auth_allow_password_change(&session)?;

    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    with_transaction(&mut conn, &state.paths.logs_dir, "CHANGE_PASSWORD", &user.username, |tx| {
        let (current_hash, is_active): (String, i64) = tx.query_row(
            "SELECT password_hash, is_active FROM users WHERE id = ?1",
            params![user.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;

        if is_active == 0 {
            return Err(AppError::Unauthorized);
        }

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

    let fresh = build_session_user(&conn, user.id)?;
    *session = Some(fresh.clone());
    Ok(fresh)
}

#[tauri::command]
pub fn list_users(state: State<AppState>) -> AppResult<Vec<UserInfo>> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "settings.users")?;
    }

    let mut stmt = conn.prepare("SELECT id FROM users ORDER BY id ASC")?;
    let ids: Vec<i64> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;

    let mut users = Vec::with_capacity(ids.len());
    for id in ids {
        users.push(load_user_info(&conn, id)?);
    }
    Ok(users)
}

#[tauri::command]
pub fn create_user(state: State<AppState>, req: CreateUserRequest) -> AppResult<UserInfo> {
    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let actor = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "settings.users")?
    };

    let username = req.username.trim().to_lowercase();
    let full_name = req.full_name.trim().to_string();
    if username.len() < 3 {
        return Err(AppError::Validation("ชื่อผู้ใช้ต้องมีอย่างน้อย 3 ตัวอักษร".into()));
    }
    if full_name.is_empty() {
        return Err(AppError::Validation("กรุณากรอกชื่อ-นามสกุล".into()));
    }

    validate_overrides(&req.overrides)?;
    let (target_is_super_admin, target_role_perms) = load_role_meta(&conn, req.role_id)?;
    let actor_access = resolve_user_access(&conn, actor.id)?;

    if !actor_access.is_super_admin {
        if target_is_super_admin {
            return Err(AppError::Forbidden(
                "เฉพาะผู้ดูแลระบบสูงสุดเท่านั้นที่สร้างบัญชีผู้ดูแลระบบสูงสุดได้".into(),
            ));
        }
        ensure_not_escalating(&actor_access, &target_role_perms)?;
        let granted_overrides: Vec<String> = req
            .overrides
            .iter()
            .filter(|o| o.effect == "grant")
            .map(|o| o.permission_key.clone())
            .collect();
        ensure_not_escalating(&actor_access, &granted_overrides)?;
    }

    let legacy_role = if target_is_super_admin {
        "admin"
    } else {
        "operator"
    };
    let hash = hash_password(&req.password)?;
    let now = Local::now().to_rfc3339();

    let created = with_transaction(&mut conn, &state.paths.logs_dir, "CREATE_USER", &actor.username, |tx| {
        tx.execute(
            "INSERT INTO users (username, password_hash, full_name, role, role_id, is_active, must_change_password, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 1, 0, ?6)",
            params![username, hash, full_name, legacy_role, req.role_id, now],
        )
        .map_err(|e| {
            if e.to_string().contains("UNIQUE") {
                AppError::Validation("ชื่อผู้ใช้นี้มีอยู่ในระบบแล้ว".into())
            } else {
                AppError::Database(e)
            }
        })?;

        let id = tx.last_insert_rowid();
        if !target_is_super_admin {
            for ov in &req.overrides {
                tx.execute(
                    "INSERT INTO user_permission_overrides (user_id, permission_key, effect)
                     VALUES (?1, ?2, ?3)",
                    params![id, ov.permission_key, ov.effect],
                )?;
            }
        }

        outbox::enqueue_user(tx, id, "insert")?;
        let created = load_user_info(tx, id)?;
        write_audit_log(
            tx,
            &actor,
            "CREATE_USER",
            "user",
            &id.to_string(),
            None,
            serde_json::to_string(&created).ok(),
        )?;

        Ok(created)
    })?;
    state.notify_sync();
    Ok(created)
}

#[tauri::command]
pub fn update_user(state: State<AppState>, req: UpdateUserRequest) -> AppResult<UserInfo> {
    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let actor = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "settings.users")?
    };

    let full_name = req.full_name.trim().to_string();
    if full_name.is_empty() {
        return Err(AppError::Validation("กรุณากรอกชื่อ-นามสกุล".into()));
    }
    if actor.id == req.id && !req.is_active {
        return Err(AppError::Validation("ไม่สามารถระงับบัญชีของตนเองได้".into()));
    }

    validate_overrides(&req.overrides)?;
    let before = load_user_info(&conn, req.id)?;
    let (new_is_super_admin, new_role_perms) = load_role_meta(&conn, req.role_id)?;
    let actor_access = resolve_user_access(&conn, actor.id)?;

    // Privilege Escalation Guard
    if !actor_access.is_super_admin {
        if before.is_super_admin || new_is_super_admin {
            return Err(AppError::Forbidden(
                "เฉพาะผู้ดูแลระบบสูงสุดเท่านั้นที่แก้ไขหรือมอบบทบาทผู้ดูแลระบบสูงสุดได้".into(),
            ));
        }
        let target_before_access = resolve_user_access(&conn, req.id)?;
        ensure_not_escalating(&actor_access, &target_before_access.effective_permissions)?;
        ensure_not_escalating(&actor_access, &new_role_perms)?;
        let granted_overrides: Vec<String> = req
            .overrides
            .iter()
            .filter(|o| o.effect == "grant")
            .map(|o| o.permission_key.clone())
            .collect();
        ensure_not_escalating(&actor_access, &granted_overrides)?;
    }

    // Last active super_admin lockout guard
    if before.is_super_admin && (!new_is_super_admin || !req.is_active) {
        let remaining = count_active_super_admins(&conn, Some(req.id))?;
        if remaining == 0 {
            return Err(AppError::Validation(
                "ไม่สามารถลดบทบาทหรือระงับผู้ดูแลระบบสูงสุดคนสุดท้ายได้".into(),
            ));
        }
    }

    let legacy_role = if new_is_super_admin {
        "admin"
    } else {
        "operator"
    };

    let after = with_transaction(&mut conn, &state.paths.logs_dir, "UPDATE_USER", &actor.username, |tx| {
        tx.execute(
            "UPDATE users SET full_name = ?1, role = ?2, role_id = ?3, is_active = ?4 WHERE id = ?5",
            params![
                full_name,
                legacy_role,
                req.role_id,
                if req.is_active { 1 } else { 0 },
                req.id
            ],
        )?;

        tx.execute(
            "DELETE FROM user_permission_overrides WHERE user_id = ?1",
            params![req.id],
        )?;
        if !new_is_super_admin {
            for ov in &req.overrides {
                tx.execute(
                    "INSERT INTO user_permission_overrides (user_id, permission_key, effect)
                     VALUES (?1, ?2, ?3)",
                    params![req.id, ov.permission_key, ov.effect],
                )?;
            }
        }

        outbox::enqueue_user(tx, req.id, "update")?;
        let after = load_user_info(tx, req.id)?;
        write_audit_log(
            tx,
            &actor,
            "UPDATE_USER",
            "user",
            &req.id.to_string(),
            serde_json::to_string(&before).ok(),
            serde_json::to_string(&after).ok(),
        )?;
        Ok(after)
    })?;
    state.notify_sync();
    Ok(after)
}

#[tauri::command]
pub fn update_user_status(state: State<AppState>, user_id: i64, is_active: bool) -> AppResult<()> {
    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let actor = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "settings.users")?
    };

    if actor.id == user_id && !is_active {
        return Err(AppError::Validation("ไม่สามารถระงับบัญชีของตนเองได้".into()));
    }

    let target = load_user_info(&conn, user_id)?;
    let actor_access = resolve_user_access(&conn, actor.id)?;
    if !actor_access.is_super_admin {
        if target.is_super_admin {
            return Err(AppError::Forbidden(
                "เฉพาะผู้ดูแลระบบสูงสุดเท่านั้นที่เปลี่ยนสถานะบัญชีผู้ดูแลระบบสูงสุดได้".into(),
            ));
        }
        let target_access = resolve_user_access(&conn, user_id)?;
        ensure_not_escalating(&actor_access, &target_access.effective_permissions)?;
    }

    if target.is_super_admin && !is_active {
        let remaining = count_active_super_admins(&conn, Some(user_id))?;
        if remaining == 0 {
            return Err(AppError::Validation(
                "ไม่สามารถระงับบัญชีผู้ดูแลระบบสูงสุดคนสุดท้ายได้".into(),
            ));
        }
    }

    with_transaction(&mut conn, &state.paths.logs_dir, "UPDATE_USER_STATUS", &actor.username, |tx| {
        tx.execute(
            "UPDATE users SET is_active = ?1 WHERE id = ?2",
            params![if is_active { 1 } else { 0 }, user_id],
        )?;

        write_audit_log(
            tx,
            &actor,
            "UPDATE_USER_STATUS",
            "user",
            &user_id.to_string(),
            None,
            Some(format!(r#"{{"is_active":{}}}"#, is_active)),
        )?;
        outbox::enqueue_user(tx, user_id, "update")?;
        Ok(())
    })?;
    state.notify_sync();
    Ok(())
}

#[tauri::command]
pub fn reset_user_password(state: State<AppState>, user_id: i64, new_password: String) -> AppResult<()> {
    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let actor = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "settings.users")?
    };

    let target = load_user_info(&conn, user_id)?;
    let actor_access = resolve_user_access(&conn, actor.id)?;
    if !actor_access.is_super_admin {
        if target.is_super_admin {
            return Err(AppError::Forbidden(
                "เฉพาะผู้ดูแลระบบสูงสุดเท่านั้นที่รีเซ็ตรหัสผ่านผู้ดูแลระบบสูงสุดได้".into(),
            ));
        }
        let target_access = resolve_user_access(&conn, user_id)?;
        ensure_not_escalating(&actor_access, &target_access.effective_permissions)?;
    }

    let hash = hash_password(&new_password)?;
    with_transaction(&mut conn, &state.paths.logs_dir, "RESET_USER_PASSWORD", &actor.username, |tx| {
        tx.execute(
            "UPDATE users SET password_hash = ?1, must_change_password = 1 WHERE id = ?2",
            params![hash, user_id],
        )?;

        write_audit_log(
            tx,
            &actor,
            "RESET_USER_PASSWORD",
            "user",
            &user_id.to_string(),
            None,
            None,
        )?;
        outbox::enqueue_user(tx, user_id, "update")?;
        Ok(())
    })?;
    state.notify_sync();
    Ok(())
}
