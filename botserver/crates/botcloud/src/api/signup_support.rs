//! Shared response helpers for the signup handler (#4649 split).

use axum::http::{HeaderMap, StatusCode};
use serde_json::json;

use crate::api::SignupBody;

pub(super) fn bad_request(error: &str, message: &str) -> (StatusCode, String) {
    (
        StatusCode::BAD_REQUEST,
        json!({"error": error, "message": message}).to_string(),
    )
}

pub(super) fn rate_limited_signup(message: &str) -> (StatusCode, String) {
    (
        StatusCode::TOO_MANY_REQUESTS,
        json!({
            "error": "signup_rate_limited",
            "message": message,
            "retry_after_seconds": 3600
        })
        .to_string(),
    )
}

pub(super) fn safe_internal(context: &str, error: String) -> (StatusCode, String) {
    tracing::error!("{context}: {error}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        json!({
            "error": "signup_unavailable",
            "message": "Signup could not be completed. Please try again.",
            "retryable": true
        })
        .to_string(),
    )
}

pub(super) fn client_idempotency_key(headers: &HeaderMap, body: &SignupBody) -> Option<String> {
    headers
        .get("idempotency-key")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
        .or_else(|| body.idempotency_key.clone())
}

pub(super) fn spawn_vibe_bootstrap(attempt: &crate::resume::AttemptRow) {
    let Some(branch_id) = attempt.branch_id else {
        return;
    };
    let bot_name = attempt.bot_name.clone();
    if let Some(hook) = botcoresecrets::hooks::take_workspace_bootstrap_hook() {
        tokio::spawn(async move {
            match hook(branch_id, bot_name) {
                Ok(_) => tracing::info!(
                    "vibe bootstrap hook: default bot project ready (branch {branch_id})"
                ),
                Err(e) => tracing::warn!(
                    "vibe bootstrap hook failed for branch {branch_id} (non-fatal): {e}"
                ),
            }
        });
    }
}
