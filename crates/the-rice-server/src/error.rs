use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;
use the_rice_core::error::CoreError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ServerError {
    #[error("{0}")]
    Core(#[from] CoreError),

    #[error("ไม่ได้เข้าสู่ระบบ: {0}")]
    Unauthorized(String),

    #[error("กรุณาเปลี่ยนรหัสผ่านใหม่ก่อนเข้าใช้งานระบบ")]
    PasswordChangeRequired,

    #[error("ไม่มีสิทธิ์เข้าถึง: {0}")]
    Forbidden(String),

    #[error("ข้อมูลไม่ถูกต้อง: {0}")]
    BadRequest(String),

    #[error("ไม่พบข้อมูล: {0}")]
    NotFound(String),

    #[error("ข้อมูลขัดแย้งกัน: {0}")]
    Conflict(String),

    #[error("ส่งคำขอถี่เกินไป กรุณารอสักครู่แล้วลองใหม่")]
    RateLimited,

    #[error("บริการไม่พร้อมใช้งานชั่วคราว: {0}")]
    ServiceUnavailable(String),

    #[error("ค่าคอนฟิกไม่ถูกต้อง: {0}")]
    Config(String),

    #[error("ข้อผิดพลาดฐานข้อมูล")]
    Database(#[source] sqlx::Error),

    #[error("เกิดข้อผิดพลาดภายในระบบ: {0}")]
    Internal(String),
}

pub type ServerResult<T> = Result<T, ServerError>;

impl From<sqlx::Error> for ServerError {
    fn from(err: sqlx::Error) -> Self {
        match &err {
            sqlx::Error::RowNotFound => ServerError::NotFound("ไม่พบรายการที่ต้องการ".into()),
            sqlx::Error::Database(db_err) => {
                match db_err.code().as_deref() {
                    Some("23505") => ServerError::Conflict(
                        "ข้อมูลซ้ำกับรายการที่มีอยู่แล้วในระบบ".into(),
                    ),
                    Some("23503") => ServerError::BadRequest(
                        "ข้อมูลอ้างอิง (Foreign Key) ไม่ถูกต้องหรือไม่พบในระบบ".into(),
                    ),
                    Some("23514") => ServerError::BadRequest(
                        "ค่าข้อมูลไม่เป็นไปตามเงื่อนไขที่กำหนด".into(),
                    ),
                    _ => {
                        tracing::error!(error = %err, "PostgreSQL error");
                        ServerError::Database(err)
                    }
                }
            }
            _ => {
                tracing::error!(error = %err, "SQLx error");
                ServerError::Database(err)
            }
        }
    }
}

#[derive(Serialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Serialize)]
struct ErrorDetail {
    code: &'static str,
    message: String,
}

impl IntoResponse for ServerError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            ServerError::Core(CoreError::Unauthorized) => (
                StatusCode::UNAUTHORIZED,
                "UNAUTHORIZED",
                CoreError::Unauthorized.to_string(),
            ),
            ServerError::Core(CoreError::PasswordChangeRequired) => (
                StatusCode::FORBIDDEN,
                "PASSWORD_CHANGE_REQUIRED",
                CoreError::PasswordChangeRequired.to_string(),
            ),
            ServerError::Core(CoreError::Forbidden(m)) => (
                StatusCode::FORBIDDEN,
                "FORBIDDEN",
                CoreError::Forbidden(m).to_string(),
            ),
            ServerError::Core(CoreError::Validation(m)) => (
                StatusCode::BAD_REQUEST,
                "VALIDATION_ERROR",
                CoreError::Validation(m).to_string(),
            ),
            ServerError::Core(CoreError::NotFound(m)) => (
                StatusCode::NOT_FOUND,
                "NOT_FOUND",
                CoreError::NotFound(m).to_string(),
            ),
            ServerError::Core(CoreError::Conflict(m)) => (
                StatusCode::CONFLICT,
                "CONFLICT",
                CoreError::Conflict(m).to_string(),
            ),
            ServerError::Core(CoreError::Internal(m)) => {
                tracing::error!(detail = %m, "Core internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    "เกิดข้อผิดพลาดภายในระบบ".into(),
                )
            }
            ServerError::Unauthorized(m) => (StatusCode::UNAUTHORIZED, "UNAUTHORIZED", m),
            ServerError::PasswordChangeRequired => (
                StatusCode::FORBIDDEN,
                "PASSWORD_CHANGE_REQUIRED",
                "กรุณาเปลี่ยนรหัสผ่านใหม่ก่อนเข้าใช้งานระบบ".into(),
            ),
            ServerError::Forbidden(m) => (StatusCode::FORBIDDEN, "FORBIDDEN", m),
            ServerError::BadRequest(m) => (StatusCode::BAD_REQUEST, "BAD_REQUEST", m),
            ServerError::NotFound(m) => (StatusCode::NOT_FOUND, "NOT_FOUND", m),
            ServerError::Conflict(m) => (StatusCode::CONFLICT, "CONFLICT", m),
            ServerError::RateLimited => (
                StatusCode::TOO_MANY_REQUESTS,
                "RATE_LIMITED",
                "ส่งคำขอถี่เกินไป กรุณารอสักครู่แล้วลองใหม่".into(),
            ),
            ServerError::ServiceUnavailable(m) => {
                (StatusCode::SERVICE_UNAVAILABLE, "SERVICE_UNAVAILABLE", m)
            }
            ServerError::Config(m) => {
                tracing::error!(detail = %m, "Server config error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "CONFIG_ERROR",
                    "ค่าคอนฟิกเซิร์ฟเวอร์ไม่ถูกต้อง".into(),
                )
            }
            ServerError::Database(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "DATABASE_ERROR",
                "เกิดข้อผิดพลาดในการเชื่อมต่อฐานข้อมูล".into(),
            ),
            ServerError::Internal(m) => {
                tracing::error!(detail = %m, "Internal server error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    "เกิดข้อผิดพลาดภายในระบบ".into(),
                )
            }
        };

        (status, Json(ErrorBody { error: ErrorDetail { code, message } })).into_response()
    }
}
