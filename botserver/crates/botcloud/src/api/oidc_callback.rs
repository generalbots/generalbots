//! Finalize an OIDC authorization request with an already verified Zitadel
//! session. The session token never leaves this process: it goes straight
//! from the `/v2/sessions` response into Zitadel's `CreateCallback` call.

use axum::http::StatusCode;
use serde_json::{json, Value};
use std::time::Duration;

/// Zitadel auth request IDs are opaque, bounded, URL-safe identifiers.
pub(crate) fn valid_auth_request(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 200
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Ask Zitadel to complete the auth request with the verified session and
/// return the callback URL (which carries the one-time authorization code).
pub(crate) async fn create_callback_url(
    directory_api_url: &str,
    directory_token: &str,
    external_domain: Option<&str>,
    auth_request: &str,
    session_id: &str,
    session_token: &str,
) -> Result<String, (StatusCode, String)> {
    if !valid_auth_request(auth_request) {
        return Err((StatusCode::BAD_REQUEST, "Invalid auth request".to_string()));
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| {
            tracing::error!("OIDC callback client build failed: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "OIDC callback unavailable".to_string(),
            )
        })?;

    let url = format!(
        "{}/v2/oidc/auth_requests/{auth_request}",
        directory_api_url.trim_end_matches('/')
    );
    let mut request = client
        .post(url)
        .bearer_auth(directory_token)
        .json(&json!({
            "session": {
                "sessionId": session_id,
                "sessionToken": session_token,
            }
        }));
    if let Some(host) = external_domain {
        request = request.header("Host", host);
    }

    let response = request.send().await.map_err(|e| {
        tracing::error!("OIDC callback request failed: {e}");
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "Directory service unavailable".to_string(),
        )
    })?;

    if !response.status().is_success() {
        tracing::error!("OIDC callback rejected: {}", response.status());
        return Err((
            StatusCode::UNAUTHORIZED,
            "OIDC authorization request rejected".to_string(),
        ));
    }

    let body: Value = response.json().await.map_err(|e| {
        tracing::error!("OIDC callback response invalid: {e}");
        (
            StatusCode::BAD_GATEWAY,
            "Invalid OIDC callback response".to_string(),
        )
    })?;
    let callback_url = body
        .get("callbackUrl")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !callback_url.starts_with("https://") {
        return Err((
            StatusCode::BAD_GATEWAY,
            "Unsafe OIDC callback URL blocked".to_string(),
        ));
    }
    Ok(callback_url.to_string())
}
