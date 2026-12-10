//! #3154 — the admin surface this crate owns for directory lifecycle,
//! offboarding, policy and health.
//!
//! Everything here is mounted under `/api/directory/**`, which
//! `botsecurity::rbac_middleware` gates to `Admin`/`SuperAdmin` for every
//! method (`routes_admin.rs`). No handler repeats that decision; each one still
//! validates its inputs and audits its write.
//!
//! The router takes `AppState` because these handlers need the directory client
//! (`state.auth_service`) as well as the database pool. That is the same state
//! type the SCIM router is mounted with, so
//! `scim::server::configure_scim_routes` merges this router — keeping the mount
//! point in this crate instead of requiring another edit in `botserver/src`.

pub(super) mod gb_user;
pub mod lifecycle;
pub mod offboarding;
pub mod policy;
pub mod service_accounts;
pub mod status;
pub mod sync;

use axum::{
    routing::{get, post},
    Router,
};
use botcore::shared::state::AppState;
use std::sync::Arc;

/// Builds the directory admin router.
pub fn configure() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/directory/status", get(status::directory_status))
        .route("/api/directory/sync", post(sync::run_sync))
        .route(
            "/api/directory/policy",
            get(policy::get_policy).put(policy::apply_policy),
        )
        .route(
            "/api/directory/users/:id/deactivate",
            post(lifecycle::deactivate_user),
        )
        .route(
            "/api/directory/users/:id/reactivate",
            post(lifecycle::reactivate_user),
        )
        .route(
            "/api/directory/users/:id/offboard",
            post(offboarding::offboard_user),
        )
        .route(
            "/api/directory/service-accounts",
            post(service_accounts::create_service_account),
        )
        .route(
            "/api/directory/service-accounts/:id/rotate",
            post(service_accounts::rotate_secret),
        )
        .route(
            "/api/directory/service-accounts/:id/retire-secret",
            post(service_accounts::retire_secret),
        )
}

/// One JSON error body, shared by every handler in this module.
pub(crate) fn error_body(error: &str) -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({ "success": false, "error": error }))
}

/// The `(status, body)` pair the handlers return.
pub(crate) type ApiError = (axum::http::StatusCode, axum::Json<serde_json::Value>);

/// The refusal every lifecycle handler returns when the directory client is not
/// configured in this build. 501 rather than 500: nothing is broken, the
/// capability is absent.
pub(crate) fn missing_directory() -> ApiError {
    (
        axum::http::StatusCode::NOT_IMPLEMENTED,
        error_body("the directory client is not configured on this server"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_router_builds() {
        // A route conflict or a bad path pattern panics while building, so
        // constructing it in a test is a cheap contract check.
        let _router = configure();
    }

    #[test]
    fn an_error_body_is_never_a_success() {
        let body = error_body("nope");
        assert_eq!(body.0["success"], serde_json::json!(false));
        assert_eq!(body.0["error"], serde_json::json!("nope"));
    }
}
