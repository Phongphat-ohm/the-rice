use rusqlite::{params, Connection};

use crate::error::{AppError, AppResult};
use crate::security::rbac::resolve_user_access;

pub use the_rice_core::auth::{
    hash_password, require_auth, require_auth_allow_password_change, verify_password, SessionUser,
};

pub fn build_session_user(conn: &Connection, user_id: i64) -> AppResult<SessionUser> {
    let (id, username, full_name, must_change_password): (i64, String, String, i64) = conn
        .query_row(
            "SELECT id, username, full_name, must_change_password FROM users WHERE id = ?1",
            params![user_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|_| AppError::Unauthorized)?;

    let access = resolve_user_access(conn, user_id)?;
    if !access.is_active {
        return Err(AppError::Validation("บัญชีผู้ใช้นี้ถูกระงับการใช้งาน".into()));
    }

    Ok(SessionUser {
        id,
        username,
        full_name,
        role: if access.is_super_admin {
            "admin".to_string()
        } else {
            "operator".to_string()
        },
        role_id: access.role_id,
        role_code: access.role_code,
        role_name: access.role_name,
        is_super_admin: access.is_super_admin,
        permissions: access.effective_permissions,
        must_change_password: must_change_password != 0,
    })
}
