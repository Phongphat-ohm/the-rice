use rusqlite::{params, Connection};
use std::collections::{HashMap, HashSet};

use crate::error::{AppError, AppResult};
use crate::security::auth::{require_auth, SessionUser};

pub use the_rice_core::auth::{
    all_permission_keys, default_operator_permissions, ensure_not_escalating, is_valid_permission,
    permission_label, validate_overrides, validate_permission_keys, PermissionDef, ResolvedAccess,
    UserPermissionOverride, PERMISSIONS,
};

pub fn resolve_user_access(conn: &Connection, user_id: i64) -> AppResult<ResolvedAccess> {
    let (is_active, must_change_password, role_id, role_code, role_name, is_super_admin): (
        i64,
        i64,
        i64,
        String,
        String,
        i64,
    ) = conn
        .query_row(
            "SELECT u.is_active, u.must_change_password, r.id, r.code, r.name, r.is_super_admin
             FROM users u
             JOIN roles r ON r.id = u.role_id
             WHERE u.id = ?1",
            params![user_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .map_err(|_| AppError::Unauthorized)?;

    let active = is_active != 0;
    let must_change = must_change_password != 0;
    let super_admin = is_super_admin != 0;

    if !active {
        return Ok(ResolvedAccess {
            is_active: false,
            must_change_password: must_change,
            role_id,
            role_code,
            role_name,
            is_super_admin: super_admin,
            effective_permissions: vec![],
        });
    }

    if super_admin {
        return Ok(ResolvedAccess {
            is_active: true,
            must_change_password: must_change,
            role_id,
            role_code,
            role_name,
            is_super_admin: true,
            effective_permissions: all_permission_keys(),
        });
    }

    let mut role_stmt =
        conn.prepare("SELECT permission_key FROM role_permissions WHERE role_id = ?1")?;
    let role_perms: HashSet<String> = role_stmt
        .query_map(params![role_id], |r| r.get::<_, String>(0))?
        .collect::<Result<HashSet<_>, _>>()?;

    let mut ov_stmt = conn.prepare(
        "SELECT permission_key, effect FROM user_permission_overrides WHERE user_id = ?1",
    )?;
    let overrides: HashMap<String, String> = ov_stmt
        .query_map(params![user_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<Result<HashMap<_, _>, _>>()?;

    let mut effective = Vec::new();
    for def in PERMISSIONS {
        let allowed = match overrides.get(def.key).map(|s| s.as_str()) {
            Some("grant") => true,
            Some("deny") => false,
            _ => role_perms.contains(def.key),
        };
        if allowed {
            effective.push(def.key.to_string());
        }
    }

    Ok(ResolvedAccess {
        is_active: true,
        must_change_password: must_change,
        role_id,
        role_code,
        role_name,
        is_super_admin: false,
        effective_permissions: effective,
    })
}

pub fn require_permission(
    conn: &Connection,
    session: &Option<SessionUser>,
    perm: &str,
) -> AppResult<SessionUser> {
    let user = require_auth(session)?;
    let access = resolve_user_access(conn, user.id)?;
    if !access.is_active {
        return Err(AppError::Unauthorized);
    }
    if access.must_change_password {
        return Err(AppError::PasswordChangeRequired);
    }
    if !access.has_permission(perm) {
        return Err(AppError::Forbidden(permission_label(perm).to_string()));
    }
    Ok(SessionUser {
        id: user.id,
        username: user.username,
        full_name: user.full_name,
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
        must_change_password: user.must_change_password,
    })
}

pub fn require_any_permission(
    conn: &Connection,
    session: &Option<SessionUser>,
    perms: &[&str],
) -> AppResult<SessionUser> {
    let user = require_auth(session)?;
    let access = resolve_user_access(conn, user.id)?;
    if !access.is_active {
        return Err(AppError::Unauthorized);
    }
    if access.must_change_password {
        return Err(AppError::PasswordChangeRequired);
    }
    if !access.has_any_permission(perms) {
        let primary = perms
            .first()
            .map(|p| permission_label(p))
            .unwrap_or("สิทธิ์ที่กำหนด");
        return Err(AppError::Forbidden(primary.to_string()));
    }
    Ok(SessionUser {
        id: user.id,
        username: user.username,
        full_name: user.full_name,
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
        must_change_password: user.must_change_password,
    })
}

pub fn count_active_super_admins(
    conn: &Connection,
    exclude_user_id: Option<i64>,
) -> AppResult<i64> {
    let count: i64 = match exclude_user_id {
        Some(ex) => conn.query_row(
            "SELECT COUNT(*)
             FROM users u
             JOIN roles r ON r.id = u.role_id
             WHERE u.is_active = 1 AND r.is_super_admin = 1 AND u.id != ?1",
            params![ex],
            |r| r.get(0),
        )?,
        None => conn.query_row(
            "SELECT COUNT(*)
             FROM users u
             JOIN roles r ON r.id = u.role_id
             WHERE u.is_active = 1 AND r.is_super_admin = 1",
            [],
            |r| r.get(0),
        )?,
    };
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::migrations::run_migrations;

    fn setup_mem_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        run_migrations(&conn).unwrap();
        conn
    }

    #[test]
    fn test_legacy_migration_backfills_roles_and_preserves_users() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            CREATE TABLE users (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                username TEXT NOT NULL UNIQUE,
                password_hash TEXT NOT NULL,
                full_name TEXT NOT NULL,
                role TEXT NOT NULL CHECK(role IN ('admin', 'operator')),
                is_active INTEGER NOT NULL DEFAULT 1,
                must_change_password INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );
            INSERT INTO users (username, password_hash, full_name, role, is_active, must_change_password, created_at)
            VALUES
              ('boss', 'h1', 'เจ้าของโรงสี', 'admin', 1, 0, '2026-01-01'),
              ('staff1', 'h2', 'พนักงานชั่ง', 'operator', 1, 0, '2026-01-01');
            ",
        )
        .unwrap();

        run_migrations(&conn).unwrap();

        let boss_access = resolve_user_access(&conn, 1).unwrap();
        assert!(boss_access.is_super_admin);
        assert_eq!(boss_access.role_code, "super_admin");
        assert!(boss_access.has_permission("settings.reset"));
        assert!(boss_access.has_permission("buy.void"));

        let staff_access = resolve_user_access(&conn, 2).unwrap();
        assert!(!staff_access.is_super_admin);
        assert_eq!(staff_access.role_code, "operator");
        assert!(staff_access.has_permission("buy.create"));
        assert!(!staff_access.has_permission("buy.void"));
        assert!(!staff_access.has_permission("settings.users"));
    }

    #[test]
    fn test_three_state_override_resolution() {
        let conn = setup_mem_db();
        let op_role_id: i64 = conn
            .query_row("SELECT id FROM roles WHERE code = 'operator'", [], |r| r.get(0))
            .unwrap();

        conn.execute(
            "INSERT INTO users (username, password_hash, full_name, role, role_id, is_active, must_change_password, created_at)
             VALUES ('op1', 'h', 'พนักงาน 1', 'operator', ?1, 1, 0, '2026-01-01')",
            params![op_role_id],
        )
        .unwrap();
        let uid = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO user_permission_overrides (user_id, permission_key, effect) VALUES (?1, 'buy.void', 'grant')",
            params![uid],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO user_permission_overrides (user_id, permission_key, effect) VALUES (?1, 'buy.create', 'deny')",
            params![uid],
        )
        .unwrap();

        let access = resolve_user_access(&conn, uid).unwrap();
        assert!(access.has_permission("buy.void"));
        assert!(!access.has_permission("buy.create"));
        assert!(access.has_permission("buy.view"));
    }

    #[test]
    fn test_escalation_guard_and_last_super_admin() {
        let conn = setup_mem_db();
        let sa_role_id: i64 = conn
            .query_row("SELECT id FROM roles WHERE code = 'super_admin'", [], |r| r.get(0))
            .unwrap();
        let op_role_id: i64 = conn
            .query_row("SELECT id FROM roles WHERE code = 'operator'", [], |r| r.get(0))
            .unwrap();

        conn.execute(
            "INSERT INTO users (username, password_hash, full_name, role, role_id, is_active, must_change_password, created_at)
             VALUES ('admin1', 'h', 'Admin', 'admin', ?1, 1, 0, '2026-01-01')",
            params![sa_role_id],
        )
        .unwrap();
        let admin_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO users (username, password_hash, full_name, role, role_id, is_active, must_change_password, created_at)
             VALUES ('mgr1', 'h', 'Manager', 'operator', ?1, 1, 0, '2026-01-01')",
            params![op_role_id],
        )
        .unwrap();
        let mgr_id = conn.last_insert_rowid();

        assert_eq!(count_active_super_admins(&conn, None).unwrap(), 1);
        assert_eq!(count_active_super_admins(&conn, Some(admin_id)).unwrap(), 0);

        let mgr_access = resolve_user_access(&conn, mgr_id).unwrap();
        assert!(ensure_not_escalating(&mgr_access, &["buy.view".into()]).is_ok());
        assert!(ensure_not_escalating(&mgr_access, &["settings.reset".into()]).is_err());

        let admin_access = resolve_user_access(&conn, admin_id).unwrap();
        assert!(ensure_not_escalating(&admin_access, &["settings.reset".into()]).is_ok());
    }
}
