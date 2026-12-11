use chrono::Local;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::db::{with_transaction, write_audit_log};
use crate::error::{AppError, AppResult};
use crate::security::auth::require_auth;
use crate::security::rbac::{
    all_permission_keys, ensure_not_escalating, require_any_permission, require_permission,
    resolve_user_access, validate_permission_keys, PermissionDef, PERMISSIONS,
};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct RoleInfo {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub description: String,
    pub is_system: bool,
    pub is_super_admin: bool,
    pub user_count: i64,
    pub permissions: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateRoleRequest {
    pub code: String,
    pub name: String,
    pub description: String,
    pub permissions: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateRoleRequest {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub permissions: Vec<String>,
}

fn load_role_by_id(conn: &Connection, role_id: i64) -> AppResult<RoleInfo> {
    let (id, code, name, description, is_system, is_super_admin, created_at, updated_at, user_count): (
        i64,
        String,
        String,
        String,
        i64,
        i64,
        String,
        String,
        i64,
    ) = conn
        .query_row(
            "SELECT r.id, r.code, r.name, r.description, r.is_system, r.is_super_admin,
                    r.created_at, r.updated_at,
                    (SELECT COUNT(*) FROM users u WHERE u.role_id = r.id)
             FROM roles r
             WHERE r.id = ?1",
            params![role_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                ))
            },
        )
        .map_err(|_| AppError::NotFound("ไม่พบบทบาทที่ระบุ".into()))?;

    let super_admin = is_super_admin != 0;
    let permissions = if super_admin {
        all_permission_keys()
    } else {
        let mut stmt = conn.prepare(
            "SELECT permission_key FROM role_permissions WHERE role_id = ?1 ORDER BY permission_key ASC",
        )?;
        let list = stmt
            .query_map(params![id], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        list
    };

    Ok(RoleInfo {
        id,
        code,
        name,
        description,
        is_system: is_system != 0,
        is_super_admin: super_admin,
        user_count,
        permissions,
        created_at,
        updated_at,
    })
}

fn normalize_role_code(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .to_string()
}

#[tauri::command]
pub fn list_permissions(state: State<AppState>) -> AppResult<Vec<PermissionDef>> {
    let session = state
        .session
        .lock()
        .map_err(|_| AppError::Internal("Session lock error".into()))?;
    require_auth(&session)?;
    Ok(PERMISSIONS.to_vec())
}

#[tauri::command]
pub fn list_roles(state: State<AppState>) -> AppResult<Vec<RoleInfo>> {
    let conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_any_permission(&conn, &session, &["settings.roles", "settings.users"])?;
    }

    let mut stmt = conn.prepare("SELECT id FROM roles ORDER BY is_super_admin DESC, is_system DESC, id ASC")?;
    let ids: Vec<i64> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;

    let mut roles = Vec::with_capacity(ids.len());
    for id in ids {
        roles.push(load_role_by_id(&conn, id)?);
    }
    Ok(roles)
}

#[tauri::command]
pub fn create_role(state: State<AppState>, req: CreateRoleRequest) -> AppResult<RoleInfo> {
    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let actor = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "settings.roles")?
    };

    let code = normalize_role_code(&req.code);
    let name = req.name.trim().to_string();
    let description = req.description.trim().to_string();

    if code.len() < 2 {
        return Err(AppError::Validation(
            "รหัสบทบาทต้องมีตัวอักษรภาษาอังกฤษหรือตัวเลขอย่างน้อย 2 ตัวอักษร".into(),
        ));
    }
    if name.is_empty() {
        return Err(AppError::Validation("กรุณากรอกชื่อบทบาท".into()));
    }

    validate_permission_keys(&req.permissions)?;
    let actor_access = resolve_user_access(&conn, actor.id)?;
    ensure_not_escalating(&actor_access, &req.permissions)?;

    let now = Local::now().to_rfc3339();
    with_transaction(&mut conn, &state.paths.logs_dir, "CREATE_ROLE", &actor.username, |tx| {
        tx.execute(
            "INSERT INTO roles (code, name, description, is_system, is_super_admin, created_at, updated_at)
             VALUES (?1, ?2, ?3, 0, 0, ?4, ?4)",
            params![code, name, description, now],
        )
        .map_err(|e| {
            if e.to_string().contains("UNIQUE") {
                AppError::Validation("รหัสบทบาทนี้มีอยู่ในระบบแล้ว".into())
            } else {
                AppError::Database(e)
            }
        })?;
        let role_id = tx.last_insert_rowid();

        for perm in &req.permissions {
            tx.execute(
                "INSERT OR IGNORE INTO role_permissions (role_id, permission_key) VALUES (?1, ?2)",
                params![role_id, perm],
            )?;
        }

        let created = load_role_by_id(tx, role_id)?;
        write_audit_log(
            tx,
            &actor,
            "CREATE_ROLE",
            "role",
            &role_id.to_string(),
            None,
            serde_json::to_string(&created).ok(),
        )?;
        Ok(created)
    })
}

#[tauri::command]
pub fn update_role(state: State<AppState>, req: UpdateRoleRequest) -> AppResult<RoleInfo> {
    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let actor = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "settings.roles")?
    };

    let name = req.name.trim().to_string();
    let description = req.description.trim().to_string();
    if name.is_empty() {
        return Err(AppError::Validation("กรุณากรอกชื่อบทบาท".into()));
    }

    validate_permission_keys(&req.permissions)?;
    let before = load_role_by_id(&conn, req.id)?;
    if before.is_super_admin {
        return Err(AppError::Validation(
            "ไม่สามารถแก้ไขสิทธิ์ของบทบาทผู้ดูแลระบบสูงสุดได้".into(),
        ));
    }

    let actor_access = resolve_user_access(&conn, actor.id)?;
    // Non-super-admin cannot grant any permission they don't hold
    ensure_not_escalating(&actor_access, &req.permissions)?;
    // Non-super-admin also cannot edit a role that currently holds permissions beyond their own
    if !actor_access.is_super_admin {
        ensure_not_escalating(&actor_access, &before.permissions)?;
    }

    let now = Local::now().to_rfc3339();
    with_transaction(&mut conn, &state.paths.logs_dir, "UPDATE_ROLE", &actor.username, |tx| {
        tx.execute(
            "UPDATE roles SET name = ?1, description = ?2, updated_at = ?3 WHERE id = ?4",
            params![name, description, now, req.id],
        )?;

        tx.execute("DELETE FROM role_permissions WHERE role_id = ?1", params![req.id])?;
        for perm in &req.permissions {
            tx.execute(
                "INSERT OR IGNORE INTO role_permissions (role_id, permission_key) VALUES (?1, ?2)",
                params![req.id, perm],
            )?;
        }

        let after = load_role_by_id(tx, req.id)?;
        write_audit_log(
            tx,
            &actor,
            "UPDATE_ROLE",
            "role",
            &req.id.to_string(),
            serde_json::to_string(&before).ok(),
            serde_json::to_string(&after).ok(),
        )?;
        Ok(after)
    })
}

#[tauri::command]
pub fn delete_role(state: State<AppState>, role_id: i64) -> AppResult<()> {
    let mut conn = state
        .db
        .lock()
        .map_err(|_| AppError::Internal("DB lock error".into()))?;
    let actor = {
        let session = state
            .session
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".into()))?;
        require_permission(&conn, &session, "settings.roles")?
    };

    let target = load_role_by_id(&conn, role_id)?;
    if target.is_system || target.is_super_admin {
        return Err(AppError::Validation("ไม่สามารถลบบทบาทระบบเริ่มต้นได้".into()));
    }
    if target.user_count > 0 {
        return Err(AppError::Validation(format!(
            "ไม่สามารถลบบทบาท '{}' ได้ เนื่องจากยังมีผู้ใช้งานผูกอยู่ {} คน กรุณาย้ายผู้ใช้งานออกก่อน",
            target.name, target.user_count
        )));
    }

    let actor_access = resolve_user_access(&conn, actor.id)?;
    if !actor_access.is_super_admin {
        ensure_not_escalating(&actor_access, &target.permissions)?;
    }

    with_transaction(&mut conn, &state.paths.logs_dir, "DELETE_ROLE", &actor.username, |tx| {
        tx.execute("DELETE FROM roles WHERE id = ?1", params![role_id])?;
        write_audit_log(
            tx,
            &actor,
            "DELETE_ROLE",
            "role",
            &role_id.to_string(),
            serde_json::to_string(&target).ok(),
            None,
        )?;
        Ok(())
    })
}
