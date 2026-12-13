//! Error envelope and status mapping shared by the approvals handlers.

use axum::{http::StatusCode, Json};
use botsecurity_core::error_sanitizer::{log_and_sanitize_str, SafeErrorResponse};

pub fn status_for(error: &str) -> StatusCode {
    match error {
        "approval not found" => StatusCode::NOT_FOUND,
        "published approval is immutable" | "already published" => StatusCode::CONFLICT,
        "version_mismatch" | "invalidated" | "stale_review" | "review_required" => {
            StatusCode::CONFLICT
        }
        "owner_cannot_approve"
        | "not_an_assignee"
        | "out_of_turn"
        | "already_decided"
        | "delegator is not an assignee"
        | "delegate is not a tenant user"
        | "not_authorized" => StatusCode::FORBIDDEN,
        _ => StatusCode::BAD_REQUEST,
    }
}

/// #2753 — the body is always the sanitised envelope; the status travels
/// beside it so the `status_for` mapping stays authoritative.
pub type ApiError = (StatusCode, Json<SafeErrorResponse>);
pub type ApiResult<T> = Result<T, ApiError>;

pub fn api_error(status: StatusCode, error: &str, message: impl Into<String>) -> ApiError {
    (status, Json(SafeErrorResponse::new(error, message)))
}

/// Domain rejections carry only the fixed, client-facing store message.
pub fn domain_error(e: &str) -> ApiError {
    api_error(status_for(e), "approval_error", e)
}

/// Storage/IO detail is logged in full and replaced by the generic body.
pub fn internal_error(e: impl std::fmt::Display, context: &str) -> ApiError {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(log_and_sanitize_str(&e.to_string(), context, None)),
    )
}
