use serde::Serialize;
use the_rice_core::error::CoreError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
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
    #[error("เกิดข้อผิดพลาดของฐานข้อมูล: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("เกิดข้อผิดพลาดระบบไฟล์: {0}")]
    Io(#[from] std::io::Error),
    #[error("เกิดข้อผิดพลาดภายในระบบ: {0}")]
    Internal(String),
}

impl From<CoreError> for AppError {
    fn from(err: CoreError) -> Self {
        match err {
            CoreError::Unauthorized => Self::Unauthorized,
            CoreError::PasswordChangeRequired => Self::PasswordChangeRequired,
            CoreError::Forbidden(m) => Self::Forbidden(m),
            CoreError::Validation(m) => Self::Validation(m),
            CoreError::NotFound(m) => Self::NotFound(m),
            CoreError::Conflict(m) => Self::Conflict(m),
            CoreError::Internal(m) => Self::Internal(m),
        }
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
