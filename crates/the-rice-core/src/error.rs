use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("ไม่ได้เข้าสู่ระบบ กรุณาเข้าสู่ระบบก่อนใช้งาน")]
    Unauthorized,
    #[error("กรุณาเปลี่ยนรหัสผ่านใหม่ก่อนเข้าใช้งานระบบ")]
    PasswordChangeRequired,
    #[error("ไม่มีสิทธิ์เข้าถึงฟังก์ชันนี้ ({0})")]
    Forbidden(String),
    #[error("ข้อมูลไม่ถูกต้อง: {0}")]
    Validation(String),
    #[error("ไม่พบข้อมูล: {0}")]
    NotFound(String),
    #[error("ข้อมูลขัดแย้งกัน: {0}")]
    Conflict(String),
    #[error("เกิดข้อผิดพลาดภายในระบบ: {0}")]
    Internal(String),
}

impl Serialize for CoreError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type CoreResult<T> = Result<T, CoreError>;
