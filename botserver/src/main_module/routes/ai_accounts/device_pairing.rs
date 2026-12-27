//! Login device pairing endpoints (#4638).
//!
//! A signed-in General Bots page generates a short-lived QR/device code
//! (`POST /api/auth/pair/start`). The other device opens the login page with
//! that code or types it and redeems it at `POST /api/auth/pair/claim`; the
//! claim consumes the code and sets the HttpOnly `gb-access-token` cookie.

use std::sync::Arc;

use axum::extract::State;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use botcore::shared::state::AppState;
use botsecurity_auth::device_pairing::{self, PairingError, PairingKind};
use botsecurity_auth::sso_cookie::{
    request_host, sso_cookie_domain_for_host, ui_auth_marker_cookie, ACCESS_TOKEN_COOKIE,
};
use serde::Deserialize;
use serde_json::{json, Value};

use super::free;
use crate::security::auth_api::types::AuthenticatedUser;

const PAIR_SESSION_MAX_AGE: u64 = 24 * 60 * 60;

#[derive(Debug, Deserialize)]
pub struct PairClaimBody {
    pub code: String,
}

fn pairing_error(
    status: StatusCode,
    locale: &botcore::i18n::Locale,
    code: &str,
    key: &str,
) -> (StatusCode, Json<Value>) {
    (
        status,
        Json(json!({
            "error": code,
            "message": botcore::i18n::t(locale, key),
        })),
    )
}

fn unavailable_error(locale: &botcore::i18n::Locale) -> (StatusCode, Json<Value>) {
    pairing_error(
        StatusCode::SERVICE_UNAVAILABLE,
        locale,
        PairingError::Unavailable.code(),
        "login-pair-error-unavailable",
    )
}

/// POST /api/auth/pair/start — create a login pairing code/QR for the caller.
pub async fn pair_start(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    let pairing = device_pairing::create_pairing_code(user.user_id, PairingKind::Login)
        .map_err(|_| unavailable_error(&locale))?;
    let base = free::login_base_url(&headers);
    let payload = free::pairing_payload(
        &pairing.code,
        pairing.expires_at,
        PairingKind::Login,
        &base,
    );
    let mut body = payload.clone();
    if let Some(fields) = body.as_object_mut() {
        fields.insert("success".into(), json!(true));
        fields.insert("pairing".into(), payload);
    }
    Ok(Json(body))
}

/// GET /api/auth/pair/status — current login pairing code for the caller.
pub async fn pair_status(
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Json<Value> {
    let base = free::login_base_url(&headers);
    match device_pairing::active_pairing_code(user.user_id, PairingKind::Login) {
        Some(pairing) => {
            let payload = free::pairing_payload(
                &pairing.code,
                pairing.expires_at,
                PairingKind::Login,
                &base,
            );
            Json(json!({ "active": true, "pairing": payload }))
        }
        None => Json(json!({ "active": false, "pairing": Value::Null })),
    }
}

fn session_cookie(token: &str, headers: &HeaderMap) -> Option<HeaderValue> {
    let host = request_host(headers);
    let mut cookie = format!(
        "{ACCESS_TOKEN_COOKIE}={token}; Path=/; Max-Age={PAIR_SESSION_MAX_AGE}; HttpOnly; Secure; SameSite=Lax"
    );
    if let Some(domain) = sso_cookie_domain_for_host(host.as_deref()) {
        cookie.push_str(&format!("; Domain={domain}"));
    }
    HeaderValue::from_str(&cookie).ok()
}

fn with_session_cookie(body: Value, token: &str, headers: &HeaderMap) -> Response {
    let mut response = Json(body).into_response();
    if let Some(cookie) = session_cookie(token, headers) {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
    let host = request_host(headers);
    if let Some(marker) = ui_auth_marker_cookie(host.as_deref(), PAIR_SESSION_MAX_AGE) {
        response.headers_mut().append(header::SET_COOKIE, marker);
    }
    response
}

/// POST /api/auth/pair/claim — redeem a login pairing code on a new device.
pub async fn pair_claim(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<PairClaimBody>,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    if device_pairing::normalize_code(&body.code).is_empty() {
        return Err(pairing_error(
            StatusCode::BAD_REQUEST,
            &locale,
            "pairing-invalid-code",
            "login-pair-error-empty",
        ));
    }
    let claimed = device_pairing::claim_pairing_code(&body.code, PairingKind::Login)
        .map_err(|error| match error {
            PairingError::Invalid => pairing_error(
                StatusCode::BAD_REQUEST,
                &locale,
                error.code(),
                "login-pair-error-invalid",
            ),
            PairingError::Expired => pairing_error(
                StatusCode::BAD_REQUEST,
                &locale,
                error.code(),
                "login-pair-error-expired",
            ),
            PairingError::Unavailable => unavailable_error(&locale),
        })?;
    let email = free::user_email(&state, claimed.user_id);
    let role = crate::security::user_role::resolve_user_role(&state.conn, claimed.user_id);
    let token = crate::main_module::routes::cloud_sso_handler::session::create_suite_session(
        &email,
        &claimed.user_id.to_string(),
        None,
        vec![role],
        None,
    )
    .await;
    let response_body = json!({
        "success": true,
        "user_id": claimed.user_id,
        "email": email,
        "redirect": "/dashboard",
        "workspace_url": Value::Null,
    });
    Ok(with_session_cookie(response_body, &token, &headers))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(host: &str) -> HeaderMap {
        let mut map = HeaderMap::new();
        if let Ok(value) = HeaderValue::from_str(host) {
            map.insert("x-forwarded-host", value);
        }
        map
    }

    #[test]
    fn session_cookie_is_httponly_and_scopes_platform_hosts() {
        let cookie = session_cookie("gb_test_1", &headers("login.generalbots.org"));
        let text = cookie.and_then(|value| value.to_str().ok().map(str::to_string));
        assert!(text
            .as_deref()
            .is_some_and(|value| value.contains("HttpOnly") && value.contains("SameSite=Lax")));
        assert!(text
            .as_deref()
            .is_some_and(|value| value.contains("Domain=.generalbots.org")));
        let local = session_cookie("gb_test_1", &headers("localhost:5000"))
            .and_then(|value| value.to_str().ok().map(str::to_string));
        assert!(local.as_deref().is_some_and(|value| !value.contains("Domain=")));
    }

    #[test]
    fn pairing_payload_contains_qr_and_scannable_login_url() {
        let payload = free::pairing_payload(
            "PAIR-LOGN-4638",
            1_800_000_000,
            PairingKind::Login,
            "https://login.generalbots.org/",
        );
        assert_eq!(
            payload.get("verification_uri_complete").and_then(Value::as_str),
            Some("https://login.generalbots.org/login?pair=PAIR-LOGN-4638")
        );
        assert!(payload
            .get("qr_svg")
            .and_then(Value::as_str)
            .is_some_and(|svg| svg.starts_with("<svg")));
        let free_ai = free::pairing_payload(
            "PAIR-FREE-4638",
            1_800_000_000,
            PairingKind::FreeAi,
            "http://localhost:5000",
        );
        assert_eq!(
            free_ai
                .get("verification_uri_complete")
                .and_then(Value::as_str),
            Some("http://localhost:5000/login?pair=PAIR-FREE-4638&purpose=free-ai")
        );
    }
}
