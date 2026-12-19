//! Cookie/session token helpers for the Cloud API JWT middleware (#4224).
//!
//! The same-domain Cloud UI authenticates with the HttpOnly `gb-access-token`
//! cookie. That cookie can carry either a signed cloud JWT (legacy login path)
//! or an opaque session token resolved by the global auth middleware through
//! the session store. Bearer headers always take precedence; a cookie session
//! is only bridged after the global middleware has verified it.

use axum::http::HeaderMap;
use botsecurity_auth::auth_api::types::AuthenticatedUser;

use super::jwt_api::jwt_sign;
use super::login_helpers::base64_url_encode;

/// Extracts one cookie value from the request `Cookie` header.
fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let cookie = headers.get("cookie")?.to_str().ok()?;
    for part in cookie.split(';') {
        let trimmed = part.trim();
        if let Some((key, value)) = trimmed.split_once('=') {
            let value = value.trim();
            if key.trim() == name && !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// Returns the session token and whether it came from the HttpOnly SSO cookie.
/// An explicit Bearer header always takes precedence, preserving its validation
/// path; the same cookie session is accepted for same-origin Cloud UI requests.
pub(crate) fn bearer_or_cookie_token(headers: &HeaderMap) -> Option<(String, bool)> {
    if let Some(token) = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|token| !token.is_empty())
    {
        return Some((token.to_string(), false));
    }
    cookie_value(headers, botsecurity_auth::sso_cookie::ACCESS_TOKEN_COOKIE)
        .map(|token| (token, true))
}

/// Opaque suite/cloud sessions (e.g. `gb_*`) are not JWTs; the global auth
/// middleware verifies them through the session store and exposes the verified
/// identity on the request. Mint a short-lived internal cloud JWT for those
/// requests so the existing header-based cloud handlers keep one verified-claims
/// path for both Bearer and cookie sessions.
pub(crate) fn bridge_token_for_session(
    user: &AuthenticatedUser,
    jwt_secret: &str,
) -> Result<String, String> {
    let mut claims = serde_json::Map::new();
    claims.insert(
        "sub".to_string(),
        serde_json::Value::String(user.user_id.to_string()),
    );
    if let Some(email) = user.email.as_deref().filter(|email| !email.is_empty()) {
        claims.insert(
            "email".to_string(),
            serde_json::Value::String(email.to_string()),
        );
    }
    if let Some(org_id) = user.organization_id {
        claims.insert(
            "org_id".to_string(),
            serde_json::Value::String(org_id.to_string()),
        );
    }
    claims.insert(
        "exp".to_string(),
        serde_json::Value::from(chrono::Utc::now().timestamp() + 60),
    );
    let header = base64_url_encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let payload = base64_url_encode(serde_json::Value::Object(claims).to_string().as_bytes());
    jwt_sign(&header, &payload, jwt_secret.as_bytes())
}
