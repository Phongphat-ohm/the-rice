use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use crate::error::{AppError, AppResult};
use crate::security::auth::{require_auth, SessionUser};

#[derive(Debug, Clone, Serialize)]
pub struct PermissionDef {
    pub key: &'static str,
    pub group: &'static str,
    pub group_label: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub default_operator: bool,
}

pub const PERMISSIONS: &[PermissionDef] = &[
    // Dashboard
    PermissionDef {
        key: "dashboard.view",
        group: "dashboard",
        group_label: "แดชบอร์ด",
        label: "ดูหน้าภาพรวม (Dashboard)",
        description: "ดูสรุปยอดรับซื้อ ขายออก รถรอชั่ง และรายการล่าสุดประจำวัน",
        default_operator: true,
    },
    // Buy
    PermissionDef {
        key: "buy.view",
        group: "buy",
        group_label: "รับซื้อ (Buy)",
        label: "ดูรายการและประวัติรับซื้อ",
        description: "เข้าหน้าซื้อข้าวเปลือก ดูคิวรอชั่ง ประวัติบิล และพิมพ์ใบเสร็จรับซื้อ",
        default_operator: true,
    },
    PermissionDef {
        key: "buy.create",
        group: "buy",
        group_label: "รับซื้อ (Buy)",
        label: "ชั่งเข้า / ชั่งออก / บันทึกบิลรับซื้อ",
        description: "สร้างคิวรถเข้าและบันทึกน้ำหนักปิดบิลรับซื้อ",
        default_operator: true,
    },
    PermissionDef {
        key: "buy.void",
        group: "buy",
        group_label: "รับซื้อ (Buy)",
        label: "ยกเลิกบิลรับซื้อ (Void)",
        description: "ยกเลิกบิลรับซื้อที่เสร็จสมบูรณ์แล้วพร้อมตีกลับยอดสต็อก",
        default_operator: false,
    },
    // Sell
    PermissionDef {
        key: "sell.view",
        group: "sell",
        group_label: "ขายออก (Sell)",
        label: "ดูรายการและประวัติขายออก",
        description: "เข้าหน้าขายออก ดูคิวรอชั่ง ประวัติบิล และพิมพ์ใบเสร็จขาย",
        default_operator: true,
    },
    PermissionDef {
        key: "sell.create",
        group: "sell",
        group_label: "ขายออก (Sell)",
        label: "ชั่งเข้า / ชั่งออก / บันทึกบิลขายออก",
        description: "สร้างคิวรถเข้าและบันทึกน้ำหนักปิดบิลขายออก",
        default_operator: true,
    },
    PermissionDef {
        key: "sell.void",
        group: "sell",
        group_label: "ขายออก (Sell)",
        label: "ยกเลิกบิลขายออก (Void)",
        description: "ยกเลิกบิลขายออกที่เสร็จสมบูรณ์แล้วพร้อมตีกลับยอดสต็อก",
        default_operator: false,
    },
    // Payments
    PermissionDef {
        key: "payments.view",
        group: "payments",
        group_label: "การชำระเงิน",
        label: "ดูหน้าการชำระเงินและสถานะบิล",
        description: "ตรวจสอบบิลค้างชำระ บิลชำระแล้ว และพิมพ์ใบเสร็จรับ/จ่ายเงิน",
        default_operator: true,
    },
    PermissionDef {
        key: "payments.pay",
        group: "payments",
        group_label: "การชำระเงิน",
        label: "บันทึกการรับ/จ่ายเงิน",
        description: "ยืนยันการรับหรือจ่ายเงินสด โอนเงิน หรือเช็คสำหรับบิลที่ปิดแล้ว",
        default_operator: true,
    },
    // Milling
    PermissionDef {
        key: "milling.view",
        group: "milling",
        group_label: "การสีข้าว (Milling)",
        label: "ดูรายการรอบสีข้าวและรายละเอียด",
        description: "ดูสถานะรอบสีข้าว ผลผลิต และประวัติการแก้ไข (Revision Log)",
        default_operator: true,
    },
    PermissionDef {
        key: "milling.create",
        group: "milling",
        group_label: "การสีข้าว (Milling)",
        label: "เริ่มรอบสีข้าวและปิดรอบสีข้าว",
        description: "เบิกข้าวเปลือกเข้าสีและบันทึกผลผลิตเมื่อสีเสร็จสิ้น",
        default_operator: true,
    },
    PermissionDef {
        key: "milling.edit",
        group: "milling",
        group_label: "การสีข้าว (Milling)",
        label: "แก้ไขข้อมูลรอบสีข้าว",
        description: "ปรับแก้ยอดรับเข้า/ผลผลิตของรอบสีข้าวพร้อมบันทึกเหตุผล",
        default_operator: true,
    },
    PermissionDef {
        key: "milling.void",
        group: "milling",
        group_label: "การสีข้าว (Milling)",
        label: "ยกเลิกรอบสีข้าว (Void)",
        description: "ยกเลิกรอบสีข้าวและตีกลับรายการเคลื่อนไหวสต็อกทั้งหมด",
        default_operator: false,
    },
    // Warehouse
    PermissionDef {
        key: "warehouse.view",
        group: "warehouse",
        group_label: "คลังสินค้าและสต็อก",
        label: "ดูหน้าคลังสินค้า สต็อก และประวัติเคลื่อนไหว",
        description: "ดูยอดคงเหลือแต่ละโกดัง กราฟความจุ และบัญชีเคลื่อนไหวสต็อก",
        default_operator: true,
    },
    PermissionDef {
        key: "warehouse.manage",
        group: "warehouse",
        group_label: "คลังสินค้าและสต็อก",
        label: "สร้าง/แก้ไขข้อมูลคลังสินค้า",
        description: "เพิ่มโกดังใหม่ แก้ไขชื่อ ความจุ ตำแหน่ง หรือเปิด-ปิดใช้งานโกดัง",
        default_operator: true,
    },
    PermissionDef {
        key: "warehouse.adjust",
        group: "warehouse",
        group_label: "คลังสินค้าและสต็อก",
        label: "ปรับยอดสต็อก (Stock Adjust)",
        description: "เพิ่มหรือลดยอดสต็อกในโกดังด้วยตนเอง",
        default_operator: true,
    },
    PermissionDef {
        key: "warehouse.transfer",
        group: "warehouse",
        group_label: "คลังสินค้าและสต็อก",
        label: "โอนย้ายสินค้าระหว่างคลัง (Transfer)",
        description: "โอนย้ายสินค้าจากโกดังต้นทางไปยังโกดังปลายทาง",
        default_operator: true,
    },
    // Products
    PermissionDef {
        key: "products.view",
        group: "products",
        group_label: "ข้อมูลสินค้า",
        label: "ดูหน้ารายการสินค้า",
        description: "ดูรายการสินค้า ราคามาตรฐาน และโกดังเริ่มต้น",
        default_operator: true,
    },
    PermissionDef {
        key: "products.manage",
        group: "products",
        group_label: "ข้อมูลสินค้า",
        label: "เพิ่ม/แก้ไข/เปิด-ปิดรายการสินค้า",
        description: "จัดการข้อมูลสินค้า ราคารับซื้อ-ขายมาตรฐาน และสถานะการใช้งาน",
        default_operator: true,
    },
    // Companies
    PermissionDef {
        key: "companies.view",
        group: "companies",
        group_label: "ข้อมูลคู่ค้า",
        label: "ดูหน้ารายชื่อคู่ค้า/ลูกค้า",
        description: "ดูข้อมูลชาวนา โรงสี และคู่ค้าที่บันทึกไว้ในระบบ",
        default_operator: true,
    },
    PermissionDef {
        key: "companies.manage",
        group: "companies",
        group_label: "ข้อมูลคู่ค้า",
        label: "เพิ่ม/แก้ไข/เปิด-ปิดรายชื่อคู่ค้า",
        description: "จัดการรายชื่อผู้ขาย ผู้ซื้อ เบอร์โทร และเลขผู้เสียภาษี",
        default_operator: true,
    },
    // Reports
    PermissionDef {
        key: "reports.view",
        group: "reports",
        group_label: "รายงาน",
        label: "ดูรายงานสรุปและกราฟวิเคราะห์",
        description: "ดูรายงานสรุปตามช่วงวันที่ แยกตามสินค้า คู่ค้า และรายวัน",
        default_operator: true,
    },
    PermissionDef {
        key: "reports.export",
        group: "reports",
        group_label: "รายงาน",
        label: "ส่งออกไฟล์รายงาน (.xlsx / .csv)",
        description: "บันทึกไฟล์รายงานและรายการรอบสีข้าวออกเป็น Excel หรือ CSV",
        default_operator: true,
    },
    // Settings
    PermissionDef {
        key: "settings.general",
        group: "settings",
        group_label: "ตั้งค่าและระบบ",
        label: "ตั้งค่าข้อมูลโรงสี เอกสาร และการพิมพ์",
        description: "แก้ไขข้อมูลโรงสี Prefix เอกสาร ขนาดกระดาษ และชื่อผู้ลงนาม",
        default_operator: false,
    },
    PermissionDef {
        key: "settings.users",
        group: "settings",
        group_label: "ตั้งค่าและระบบ",
        label: "จัดการผู้ใช้งานระบบ",
        description: "สร้าง แก้ไขบทบาท รีเซ็ตรหัสผ่าน ระงับบัญชี และกำหนดสิทธิ์เฉพาะคน",
        default_operator: false,
    },
    PermissionDef {
        key: "settings.roles",
        group: "settings",
        group_label: "ตั้งค่าและระบบ",
        label: "จัดการบทบาทและสิทธิ์ (Roles)",
        description: "สร้าง แก้ไข และลบบทบาทพร้อมกำหนดชุดสิทธิ์ของแต่ละบทบาท",
        default_operator: false,
    },
    PermissionDef {
        key: "settings.audit",
        group: "settings",
        group_label: "ตั้งค่าและระบบ",
        label: "ดูประวัติการใช้งาน (Audit Logs)",
        description: "ตรวจสอบบันทึกการเข้าสู่ระบบและประวัติการแก้ไขข้อมูลทั้งหมด",
        default_operator: false,
    },
    PermissionDef {
        key: "settings.errors",
        group: "settings",
        group_label: "ตั้งค่าและระบบ",
        label: "ดูบันทึกข้อผิดพลาดระบบ (Error Logs)",
        description: "ตรวจสอบข้อผิดพลาดของระบบและธุรกรรมที่ถูกย้อนกลับ",
        default_operator: false,
    },
    PermissionDef {
        key: "settings.backup",
        group: "settings",
        group_label: "ตั้งค่าและระบบ",
        label: "สำรองและกู้คืนฐานข้อมูล (Backup / Restore)",
        description: "สร้างไฟล์สำรองฐานข้อมูลและกู้คืนข้อมูลจากไฟล์สำรอง",
        default_operator: false,
    },
    PermissionDef {
        key: "settings.reset",
        group: "settings",
        group_label: "ตั้งค่าและระบบ",
        label: "ล้างข้อมูลรายการ / คืนค่าโรงงาน (Reset System)",
        description: "ล้างข้อมูลรายการซื้อ-ขาย-สีข้าว หรือรีเซ็ตระบบกลับเป็นค่าเริ่มต้น",
        default_operator: false,
    },
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserPermissionOverride {
    pub permission_key: String,
    pub effect: String, // "grant" | "deny"
}

#[derive(Debug, Clone)]
pub struct ResolvedAccess {
    pub is_active: bool,
    pub role_id: i64,
    pub role_code: String,
    pub role_name: String,
    pub is_super_admin: bool,
    pub effective_permissions: Vec<String>,
}

impl ResolvedAccess {
    pub fn has_permission(&self, perm: &str) -> bool {
        if !self.is_active {
            return false;
        }
        if self.is_super_admin {
            return true;
        }
        self.effective_permissions.iter().any(|p| p == perm)
    }

    pub fn has_any_permission(&self, perms: &[&str]) -> bool {
        if !self.is_active {
            return false;
        }
        if self.is_super_admin {
            return true;
        }
        perms.iter().any(|p| self.effective_permissions.iter().any(|ep| ep == p))
    }
}

pub fn all_permission_keys() -> Vec<String> {
    PERMISSIONS.iter().map(|p| p.key.to_string()).collect()
}

pub fn default_operator_permissions() -> Vec<&'static str> {
    PERMISSIONS
        .iter()
        .filter(|p| p.default_operator)
        .map(|p| p.key)
        .collect()
}

pub fn is_valid_permission(key: &str) -> bool {
    PERMISSIONS.iter().any(|p| p.key == key)
}

pub fn permission_label(key: &str) -> &'static str {
    PERMISSIONS
        .iter()
        .find(|p| p.key == key)
        .map(|p| p.label)
        .unwrap_or("สิทธิ์ที่กำหนด")
}

pub fn validate_permission_keys(keys: &[String]) -> AppResult<()> {
    for k in keys {
        if !is_valid_permission(k) {
            return Err(AppError::Validation(format!("ไม่พบรหัสสิทธิ์ '{k}' ในระบบ")));
        }
    }
    Ok(())
}

pub fn validate_overrides(overrides: &[UserPermissionOverride]) -> AppResult<()> {
    let mut seen = HashSet::new();
    for ov in overrides {
        if !is_valid_permission(&ov.permission_key) {
            return Err(AppError::Validation(format!(
                "ไม่พบรหัสสิทธิ์ '{}' ในระบบ",
                ov.permission_key
            )));
        }
        if ov.effect != "grant" && ov.effect != "deny" {
            return Err(AppError::Validation(format!(
                "รูปแบบ override '{}' ไม่ถูกต้อง (ต้องเป็น grant หรือ deny)",
                ov.effect
            )));
        }
        if !seen.insert(ov.permission_key.as_str()) {
            return Err(AppError::Validation(format!(
                "มีการกำหนด override ซ้ำสำหรับสิทธิ์ '{}'",
                ov.permission_key
            )));
        }
    }
    Ok(())
}

pub fn resolve_user_access(conn: &Connection, user_id: i64) -> AppResult<ResolvedAccess> {
    let (is_active, role_id, role_code, role_name, is_super_admin): (i64, i64, String, String, i64) =
        conn.query_row(
            "SELECT u.is_active, r.id, r.code, r.name, r.is_super_admin
             FROM users u
             JOIN roles r ON r.id = u.role_id
             WHERE u.id = ?1",
            params![user_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .map_err(|_| AppError::Unauthorized)?;

    let active = is_active != 0;
    let super_admin = is_super_admin != 0;

    if !active {
        return Ok(ResolvedAccess {
            is_active: false,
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

/// Ensures a non-super-admin actor cannot grant permissions they do not themselves hold.
pub fn ensure_not_escalating(
    actor_access: &ResolvedAccess,
    granted_permissions: &[String],
) -> AppResult<()> {
    if actor_access.is_super_admin {
        return Ok(());
    }
    for perm in granted_permissions {
        if !actor_access.has_permission(perm) {
            return Err(AppError::Forbidden(format!(
                "ไม่สามารถมอบสิทธิ์ '{}' ที่ตนเองไม่มีได้",
                permission_label(perm)
            )));
        }
    }
    Ok(())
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

        // Grant buy.void (not in operator) and deny buy.create (in operator)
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
        assert!(access.has_permission("buy.view")); // inherited from operator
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

        // Last super admin check
        assert_eq!(count_active_super_admins(&conn, None).unwrap(), 1);
        assert_eq!(count_active_super_admins(&conn, Some(admin_id)).unwrap(), 0);

        // Escalation guard: mgr cannot grant settings.reset which they don't have
        let mgr_access = resolve_user_access(&conn, mgr_id).unwrap();
        assert!(ensure_not_escalating(&mgr_access, &["buy.view".into()]).is_ok());
        assert!(ensure_not_escalating(&mgr_access, &["settings.reset".into()]).is_err());

        // Super admin can grant anything
        let admin_access = resolve_user_access(&conn, admin_id).unwrap();
        assert!(ensure_not_escalating(&admin_access, &["settings.reset".into()]).is_ok());
    }
}
