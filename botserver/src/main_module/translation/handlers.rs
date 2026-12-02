//! HTTP surface for the translation workspace (#3096).
//!
//! Every route is authenticated, scoped to the caller and answers either the
//! JSON the workspace UI needs or a sanitized error: the cause of a failure is
//! logged, the client receives a machine-readable code and a generic message.
//! The router is mounted by the driver next to the other `/api` feature
//! routers, and the api command catalog entry for the workspace lives in the
//! same registration the driver performs.

pub mod glossary;
pub mod jobs;
pub mod read;
pub mod stream;

use axum::http::StatusCode;
use axum::response::Json;
use axum::routing::{get, patch, post};
use axum::Router;
use botcore::shared::state::AppState;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::security::auth::AuthenticatedUser;

/// Error body shape shared by every handler in the workspace.
pub type ApiError = (StatusCode, Json<Value>);

/// The workspace router: `/api/translation/*`.
pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/translation/strategies", get(read::strategies))
        .route("/api/translation/detect", post(read::detect_language))
        .route(
            "/api/translation/jobs",
            get(read::list_drafts).post(jobs::create_draft),
        )
        .route("/api/translation/jobs/:job_id", get(read::get_draft))
        .route(
            "/api/translation/jobs/:job_id/translate",
            post(jobs::translate_draft),
        )
        .route(
            "/api/translation/jobs/:job_id/approve",
            post(jobs::approve_draft),
        )
        .route(
            "/api/translation/jobs/:job_id/versions",
            get(read::list_versions),
        )
        .route(
            "/api/translation/jobs/:job_id/versions/:version",
            get(read::get_version),
        )
        .route(
            "/api/translation/jobs/:job_id/versions/:version/restore",
            post(jobs::restore_version),
        )
        .route(
            "/api/translation/jobs/:job_id/stream",
            get(stream::stream_draft),
        )
        .route(
            "/api/translation/segments/:segment_id",
            patch(jobs::edit_segment),
        )
        .route(
            "/api/translation/glossaries",
            get(read::list_glossaries).post(glossary::create_glossary),
        )
        .route(
            "/api/translation/glossaries/:glossary_id",
            get(glossary::get_glossary),
        )
        .route("/api/translation/budget", get(read::budget))
}

/// The owner key for the request. `None` means the request carries no verified
/// identity, and every handler answers 401 rather than inventing a namespace.
pub fn owner_key(user: &AuthenticatedUser) -> Option<String> {
    if user.user_id.is_nil() {
        return None;
    }
    Some(user.user_id.to_string())
}

/// 401, for a request with no verified identity.
pub fn unauthorized() -> ApiError {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({
            "error": "Authentication required",
            "code": "translation_unauthenticated",
        })),
    )
}

/// 400, for a request the workspace refuses to act on.
pub fn bad_request(code: &str, message: &str) -> ApiError {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "code": code, "error": message })),
    )
}

/// 404, for a record that is not the caller's or does not exist.
pub fn not_found() -> ApiError {
    (
        StatusCode::NOT_FOUND,
        Json(json!({
            "error": "Translation draft not found",
            "code": "translation_not_found",
        })),
    )
}

/// 500: the cause is logged and sanitized, the client gets a generic body.
pub fn internal<E: std::fmt::Display>(error: E, context: &str) -> ApiError {
    let sanitized = crate::security::error_sanitizer::log_and_sanitize_json(&error, context, None);
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "error": sanitized, "code": "translation_failed" })),
    )
}

/// 502: the model failed. The provider's message never reaches the client.
pub fn model_failed() -> ApiError {
    (
        StatusCode::BAD_GATEWAY,
        Json(json!({
            "error": "The translation service could not complete this run",
            "code": "translation_failed",
        })),
    )
}

/// 503: no provider is configured for this bot or this deployment.
pub fn provider_unavailable() -> ApiError {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({
            "error": "No translation provider is configured",
            "code": "translation_provider_unavailable",
        })),
    )
}

/// 429: the run's cost cap stopped it. The numbers are the caller's own budget,
/// not an internal detail.
pub fn budget_exhausted(cap_micro: i64, spent_micro: i64) -> ApiError {
    (
        StatusCode::TOO_MANY_REQUESTS,
        Json(json!({
            "error": "The translation budget for this run is exhausted",
            "code": "translation_budget_exhausted",
            "cap_micro": cap_micro,
            "spent_micro": spent_micro,
        })),
    )
}
