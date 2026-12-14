use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use rand_core::OsRng;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::error::{CoreError, CoreResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionUser {
    pub id: i64,
    pub username: String,
    pub full_name: String,
    pub role: String, // legacy compat: "admin" | "operator"
    pub role_id: i64,
    pub role_code: String,
    pub role_name: String,
    pub is_super_admin: bool,
    pub permissions: Vec<String>,
    pub must_change_password: bool,
}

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
    // Custom Milling
    PermissionDef {
        key: "custom_milling.view",
        group: "custom_milling",
        group_label: "ฝากสีข้าว (Custom Milling)",
        label: "ดูคิว ใบฝากสี และสถานะรอบสีข้าว",
        description: "เข้าหน้าฝากสีข้าว ดูคิวรอสี รายละเอียดใบฝาก และสถานะรอบสี",
        default_operator: true,
    },
    PermissionDef {
        key: "custom_milling.intake",
        group: "custom_milling",
        group_label: "ฝากสีข้าว (Custom Milling)",
        label: "รับฝากสีข้าว ออกคิว และพิมพ์ใบฝาก/Tag ถุง",
        description: "สร้างใบฝากสีข้าว ออกรหัสคิว และพิมพ์ Tag แยกรายถุง",
        default_operator: true,
    },
    PermissionDef {
        key: "custom_milling.mill",
        group: "custom_milling",
        group_label: "ฝากสีข้าว (Custom Milling)",
        label: "สร้างรอบสี สแกน Tag ถุง และบันทึกผลผลิต",
        description: "เปิดรอบสีข้าว สแกนถุงเข้าเครื่องสี บันทึกข้าวสาร และปิดรอบผลพลอยได้",
        default_operator: true,
    },
    PermissionDef {
        key: "custom_milling.pickup",
        group: "custom_milling",
        group_label: "ฝากสีข้าว (Custom Milling)",
        label: "สแกน QR ส่งมอบข้าวคืนและรับชำระค่าสี",
        description: "ยืนยันการรับข้าวสารคืน (ครบหรือบางส่วน) และรับชำระค่าบริการฝากสี",
        default_operator: true,
    },
    PermissionDef {
        key: "custom_milling.void",
        group: "custom_milling",
        group_label: "ฝากสีข้าว (Custom Milling)",
        label: "ยกเลิกใบฝากสีหรือรอบสีข้าว (Void)",
        description: "ยกเลิกใบฝากสีหรือรอบสีข้าวพร้อมระบุเหตุผลและตีกลับยอดสต็อกทั้งหมด",
        default_operator: false,
    },
    PermissionDef {
        key: "custom_milling.report",
        group: "custom_milling",
        group_label: "ฝากสีข้าว (Custom Milling)",
        label: "ดูรายงานสรุปและส่งออกข้อมูลฝากสีข้าว",
        description: "ดูรายงานยอดฝากสี % Yield เฉลี่ย ผลพลอยได้ รายได้ค่าสี และรายการคงค้าง",
        default_operator: true,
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

#[derive(Debug, Clone, Serialize)]
pub struct RolePreset {
    pub code: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub permissions: &'static [&'static str],
}

pub const ROLE_PRESETS: &[RolePreset] = &[
    RolePreset {
        code: "counter_staff",
        name: "พนักงานเคาน์เตอร์รับฝากสี",
        description: "รับฝากสีข้าว ออกคิว พิมพ์ใบฝาก/Tag สแกน QR ส่งมอบข้าว และดูรายงานฝากสี",
        permissions: &[
            "dashboard.view",
            "custom_milling.view",
            "custom_milling.intake",
            "custom_milling.pickup",
            "custom_milling.report",
        ],
    },
    RolePreset {
        code: "miller_staff",
        name: "พนักงานหน้าเครื่องสี",
        description: "ดูคิวฝากสี สร้างรอบสี สแกน Tag ถุงข้าว บันทึกข้าวสาร และปิดรอบสี",
        permissions: &["custom_milling.view", "custom_milling.mill"],
    },
];

pub fn role_preset_by_code(code: &str) -> Option<&'static RolePreset> {
    ROLE_PRESETS.iter().find(|p| p.code == code)
}

#[derive(Debug, Clone)]
pub struct ResolvedAccess {
    pub is_active: bool,
    pub must_change_password: bool,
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
        perms
            .iter()
            .any(|p| self.effective_permissions.iter().any(|ep| ep == p))
    }
}

pub fn hash_password(plain: &str) -> CoreResult<String> {
    if plain.len() < 4 {
        return Err(CoreError::Validation(
            "รหัสผ่านต้องมีอย่างน้อย 4 ตัวอักษร".into(),
        ));
    }
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    argon2
        .hash_password(plain.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| CoreError::Internal(format!("ไม่สามารถเข้ารหัสรหัสผ่านได้: {e}")))
}

pub fn verify_password(plain: &str, hash: &str) -> bool {
    let parsed = match PasswordHash::new(hash) {
        Ok(p) => p,
        Err(_) => return false,
    };
    Argon2::default()
        .verify_password(plain.as_bytes(), &parsed)
        .is_ok()
}

pub fn require_auth_allow_password_change(
    session: &Option<SessionUser>,
) -> CoreResult<SessionUser> {
    session.clone().ok_or(CoreError::Unauthorized)
}

pub fn require_auth(session: &Option<SessionUser>) -> CoreResult<SessionUser> {
    let user = require_auth_allow_password_change(session)?;
    if user.must_change_password {
        return Err(CoreError::PasswordChangeRequired);
    }
    Ok(user)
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

pub fn validate_permission_keys(keys: &[String]) -> CoreResult<()> {
    for k in keys {
        if !is_valid_permission(k) {
            return Err(CoreError::Validation(format!(
                "ไม่พบรหัสสิทธิ์ '{k}' ในระบบ"
            )));
        }
    }
    Ok(())
}

pub fn validate_overrides(overrides: &[UserPermissionOverride]) -> CoreResult<()> {
    let mut seen = HashSet::new();
    for ov in overrides {
        if !is_valid_permission(&ov.permission_key) {
            return Err(CoreError::Validation(format!(
                "ไม่พบรหัสสิทธิ์ '{}' ในระบบ",
                ov.permission_key
            )));
        }
        if ov.effect != "grant" && ov.effect != "deny" {
            return Err(CoreError::Validation(format!(
                "รูปแบบ override '{}' ไม่ถูกต้อง (ต้องเป็น grant หรือ deny)",
                ov.effect
            )));
        }
        if !seen.insert(ov.permission_key.as_str()) {
            return Err(CoreError::Validation(format!(
                "มีการกำหนด override ซ้ำสำหรับสิทธิ์ '{}'",
                ov.permission_key
            )));
        }
    }
    Ok(())
}

/// Ensures a non-super-admin actor cannot grant permissions they do not themselves hold.
pub fn ensure_not_escalating(
    actor_access: &ResolvedAccess,
    granted_permissions: &[String],
) -> CoreResult<()> {
    if actor_access.is_super_admin {
        return Ok(());
    }
    for perm in granted_permissions {
        if !actor_access.has_permission(perm) {
            return Err(CoreError::Forbidden(format!(
                "ไม่สามารถมอบสิทธิ์ '{}' ที่ตนเองไม่มีได้",
                permission_label(perm)
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_argon2_hash_and_verify() {
        assert!(hash_password("123").is_err());
        let hash = hash_password("secret1234").unwrap();
        assert!(verify_password("secret1234", &hash));
        assert!(!verify_password("wrong", &hash));
    }

    #[test]
    fn test_require_auth_and_password_change_enforcement() {
        assert!(matches!(require_auth(&None), Err(CoreError::Unauthorized)));

        let normal_user = Some(SessionUser {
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
        });
        assert!(require_auth(&normal_user).is_ok());

        let reset_user = Some(SessionUser {
            must_change_password: true,
            ..normal_user.unwrap()
        });
        assert!(matches!(
            require_auth(&reset_user),
            Err(CoreError::PasswordChangeRequired)
        ));
        assert!(require_auth_allow_password_change(&reset_user).is_ok());
    }

    #[test]
    fn test_permission_and_override_validation() {
        assert!(validate_permission_keys(&["buy.view".into(), "sell.create".into()]).is_ok());
        assert!(validate_permission_keys(&["nonexistent.perm".into()]).is_err());

        assert!(validate_overrides(&[
            UserPermissionOverride {
                permission_key: "buy.void".into(),
                effect: "grant".into(),
            },
            UserPermissionOverride {
                permission_key: "buy.create".into(),
                effect: "deny".into(),
            },
        ])
        .is_ok());

        // Duplicate override rejected
        assert!(validate_overrides(&[
            UserPermissionOverride {
                permission_key: "buy.void".into(),
                effect: "grant".into(),
            },
            UserPermissionOverride {
                permission_key: "buy.void".into(),
                effect: "deny".into(),
            },
        ])
        .is_err());

        // Invalid effect rejected
        assert!(validate_overrides(&[UserPermissionOverride {
            permission_key: "buy.void".into(),
            effect: "allow".into(),
        }])
        .is_err());
    }

    #[test]
    fn test_ensure_not_escalating() {
        let operator = ResolvedAccess {
            is_active: true,
            must_change_password: false,
            role_id: 2,
            role_code: "operator".into(),
            role_name: "พนักงาน".into(),
            is_super_admin: false,
            effective_permissions: vec!["buy.view".into(), "buy.create".into()],
        };
        assert!(ensure_not_escalating(&operator, &["buy.view".into()]).is_ok());
        assert!(matches!(
            ensure_not_escalating(&operator, &["settings.reset".into()]),
            Err(CoreError::Forbidden(_))
        ));
    }

    #[test]
    fn test_custom_milling_permissions_and_role_presets() {
        let cm_keys: Vec<String> = [
            "custom_milling.view",
            "custom_milling.intake",
            "custom_milling.mill",
            "custom_milling.pickup",
            "custom_milling.void",
            "custom_milling.report",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert!(validate_permission_keys(&cm_keys).is_ok());

        for preset in ROLE_PRESETS {
            let keys: Vec<String> = preset.permissions.iter().map(|s| s.to_string()).collect();
            assert!(
                validate_permission_keys(&keys).is_ok(),
                "Role preset '{}' contains invalid permission",
                preset.code
            );
        }

        let counter = role_preset_by_code("counter_staff").expect("counter_staff preset");
        let counter_access = ResolvedAccess {
            is_active: true,
            must_change_password: false,
            role_id: 3,
            role_code: counter.code.into(),
            role_name: counter.name.into(),
            is_super_admin: false,
            effective_permissions: counter.permissions.iter().map(|s| s.to_string()).collect(),
        };
        assert!(ensure_not_escalating(&counter_access, &["custom_milling.intake".into()]).is_ok());
        assert!(matches!(
            ensure_not_escalating(&counter_access, &["custom_milling.void".into()]),
            Err(CoreError::Forbidden(_))
        ));
        assert!(matches!(
            ensure_not_escalating(&counter_access, &["custom_milling.mill".into()]),
            Err(CoreError::Forbidden(_))
        ));
    }
}
