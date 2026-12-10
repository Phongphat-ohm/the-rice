use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("ไม่ได้เข้าสู่ระบบ กรุณาเข้าสู่ระบบก่อนใช้งาน")]
    Unauthorized,
    #[error("ไม่มีสิทธิ์เข้าถึงฟังก์ชันนี้ (ต้องใช้สิทธิ์ผู้ดูแลระบบ)")]
    Forbidden,
    #[error("ข้อมูลไม่ถูกต้อง: {0}")]
    Validation(String),
    #[error("ไม่พบข้อมูล: {0}")]
    NotFound(String),
    #[error("เกิดข้อผิดพลาดของฐานข้อมูล: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("เกิดข้อผิดพลาดระบบไฟล์: {0}")]
    Io(#[from] std::io::Error),
    #[error("เกิดข้อผิดพลาดภายในระบบ: {0}")]
    Internal(String),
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
