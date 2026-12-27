//! Typed JSON errors for the fraud HTTP surface.
//!
//! Every failure carries a stable machine code plus a short message. The
//! suite maps the code/status to localized copy, so the client never has to
//! render a bare `HTTP 500` or mistake a validation failure for an empty list.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

pub type ApiResult<T> = Result<T, ApiError>;

#[derive(Debug, Clone)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    pub fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, code, message)
    }

    pub fn unauthorized() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "sign in to access fraud data",
        )
    }

    pub fn forbidden() -> Self {
        Self::new(
            StatusCode::FORBIDDEN,
            "permission_denied",
            "your role cannot change fraud data",
        )
    }

    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", "record not found")
    }

    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, code, message)
    }

    pub fn service_unavailable() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "service_unavailable",
            "fraud storage is temporarily unavailable",
        )
    }

    pub fn internal(context: &'static str, err: impl std::fmt::Display) -> Self {
        log::error!("fraud {context}: {err}");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_error",
            "could not complete the fraud request",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(json!({
                "success": false,
                "error": self.code,
                "message": self.message,
            })),
        )
            .into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_keeps_its_status_and_code() {
        let cases = [
            (ApiError::unauthorized(), StatusCode::UNAUTHORIZED, "unauthorized"),
            (ApiError::forbidden(), StatusCode::FORBIDDEN, "permission_denied"),
            (ApiError::not_found(), StatusCode::NOT_FOUND, "not_found"),
            (
                ApiError::bad_request("invalid_amount", "bad amount"),
                StatusCode::BAD_REQUEST,
                "invalid_amount",
            ),
            (
                ApiError::conflict("review_conflict", "stale"),
                StatusCode::CONFLICT,
                "review_conflict",
            ),
            (
                ApiError::service_unavailable(),
                StatusCode::SERVICE_UNAVAILABLE,
                "service_unavailable",
            ),
        ];
        for (error, status, code) in cases {
            assert_eq!(error.status, status);
            assert_eq!(error.code, code);
            assert!(!error.message.is_empty());
        }
    }
}
