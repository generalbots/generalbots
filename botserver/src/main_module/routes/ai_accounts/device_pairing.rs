//! Login device pairing endpoints (#4638).
//!
//! A signed-in General Bots page generates a short-lived QR/device code
//! (`POST /api/auth/pair/start`). The other device opens the login page with
//! that code or types it and redeems it at `POST /api/auth/pair/claim`; the
//! claim consumes the code exactly once and sets the HttpOnly
//! `gb-access-token` cookie. Requests and paired-device grants are stored in
//! PostgreSQL (hashed at rest) so they survive restarts and work across
//! replicas.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use botcore::shared::state::AppState;
use botsecurity_auth::device_pairing::{
    self, ActivePairing, IssuedPairing, PairingError, PairingKind,
};
use botsecurity_auth::sso_cookie::{
    request_host, sso_cookie_domain_for_host, ui_auth_marker_cookie, ACCESS_TOKEN_COOKIE,
};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::free;
use crate::security::auth_api::types::AuthenticatedUser;

const PAIR_SESSION_MAX_AGE: u64 = 24 * 60 * 60;

#[derive(Debug, Default, Deserialize)]
pub struct PairStartBody {
    #[serde(default)]
    pub device_label: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PairClaimBody {
    pub code: String,
    #[serde(default)]
    pub device_label: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct PairDenyBody {
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub purpose: Option<String>,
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

fn claim_error(
    locale: &botcore::i18n::Locale,
    error: PairingError,
) -> (StatusCode, Json<Value>) {
    match error {
        PairingError::Invalid => pairing_error(
            StatusCode::BAD_REQUEST,
            locale,
            error.code(),
            "login-pair-error-invalid",
        ),
        PairingError::Expired => pairing_error(
            StatusCode::BAD_REQUEST,
            locale,
            error.code(),
            "login-pair-error-expired",
        ),
        PairingError::Unavailable => unavailable_error(locale),
    }
}

fn expires_at_iso(expires_at: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp(expires_at, 0)
        .map(|stamp| stamp.to_rfc3339())
        .unwrap_or_else(|| expires_at.to_string())
}

fn issued_payload(issued: &IssuedPairing, base_url: &str) -> Value {
    let mut payload = free::pairing_payload(
        &issued.code,
        issued.expires_at,
        issued.kind,
        base_url,
    );
    if let Some(fields) = payload.as_object_mut() {
        fields.insert("request_id".into(), json!(issued.id));
        if let Some(label) = &issued.device_label {
            fields.insert("device_label".into(), json!(label));
        }
    }
    payload
}

fn active_payload(active: &ActivePairing, base_url: &str) -> Value {
    let base = base_url.trim_end_matches('/');
    let expires_in = (active.expires_at - device_pairing::now()).max(0);
    json!({
        "request_id": active.id,
        "purpose": active.kind.as_str(),
        "verification_uri": format!("{base}/login"),
        "expires_in": expires_in,
        "expires_at": expires_at_iso(active.expires_at),
        "device_label": active.device_label,
    })
}

/// POST /api/auth/pair/start — create a login pairing code/QR for the caller.
pub async fn pair_start(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    body: Option<Json<PairStartBody>>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    let device_label = body.and_then(|Json(body)| body.device_label);
    let mut conn = state
        .conn
        .get()
        .map_err(|_| unavailable_error(&locale))?;
    let issued = device_pairing::create_pairing(
        &mut conn,
        user.user_id,
        PairingKind::Login,
        device_label.as_deref(),
    )
    .map_err(|_| unavailable_error(&locale))?;
    drop(conn);
    let base = free::login_base_url(&headers);
    let payload = issued_payload(&issued, &base);
    let mut body = payload.clone();
    if let Some(fields) = body.as_object_mut() {
        fields.insert("success".into(), json!(true));
        fields.insert("pairing".into(), payload);
    }
    Ok(Json(body))
}

/// GET /api/auth/pair/status — current login pairing request for the caller.
/// Raw codes are never read back from the database; only request metadata is
/// returned so the initiating tab can detect replacement or expiry.
pub async fn pair_status(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Json<Value> {
    let base = free::login_base_url(&headers);
    let active = state.conn.get().ok().and_then(|mut conn| {
        device_pairing::active_pairing(&mut conn, user.user_id, PairingKind::Login)
    });
    match active {
        Some(active) => Json(json!({
            "active": true,
            "pairing": active_payload(&active, &base),
        })),
        None => Json(json!({ "active": false, "pairing": Value::Null })),
    }
}

/// POST /api/auth/pair/deny — confirmation-screen cancellation. A denied code
/// can never be claimed, and unknown/used codes remain a uniform no-op.
pub async fn pair_deny(
    State(state): State<Arc<AppState>>,
    Json(body): Json<PairDenyBody>,
) -> Json<Value> {
    let kind = body
        .purpose
        .as_deref()
        .and_then(PairingKind::parse)
        .unwrap_or(PairingKind::Login);
    if let Ok(mut conn) = state.conn.get() {
        let _ = device_pairing::deny_pairing(&mut conn, &body.code, kind);
    }
    Json(json!({ "success": true, "denied": true }))
}

/// POST /api/auth/pair/cancel — cancel pending requests for the signed-in user.
pub async fn pair_cancel(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Json<Value> {
    let cancelled = state
        .conn
        .get()
        .ok()
        .and_then(|mut conn| {
            device_pairing::cancel_pairings(&mut conn, user.user_id, Some(PairingKind::Login)).ok()
        })
        .unwrap_or(0);
    Json(json!({ "success": true, "cancelled": cancelled }))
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
    let claimed = {
        let mut conn = state
            .conn
            .get()
            .map_err(|_| unavailable_error(&locale))?;
        device_pairing::claim_pairing(&mut conn, &body.code, PairingKind::Login)
            .map_err(|error| claim_error(&locale, error))?
    };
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
    if let Ok(mut conn) = state.conn.get() {
        if let Err(error) = device_pairing::record_grant(
            &mut conn,
            claimed.user_id,
            claimed.id,
            claimed.kind,
            &token,
            body.device_label.as_deref(),
        ) {
            tracing::warn!("login pair: device grant not recorded: {error}");
        }
    }
    let response_body = json!({
        "success": true,
        "user_id": claimed.user_id,
        "email": email,
        "redirect": "/dashboard",
        "workspace_url": Value::Null,
    });
    Ok(with_session_cookie(response_body, &token, &headers))
}

/// GET /api/auth/pair/devices — paired devices for the signed-in user.
pub async fn pair_devices(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Json<Value> {
    let devices = state
        .conn
        .get()
        .ok()
        .and_then(|mut conn| device_pairing::list_grants(&mut conn, user.user_id).ok())
        .unwrap_or_default();
    let items: Vec<Value> = devices
        .into_iter()
        .map(|grant| {
            json!({
                "id": grant.id,
                "purpose": grant.purpose,
                "device_label": grant.device_label,
                "scopes": grant.scopes,
                "created_at": grant.created_at.to_rfc3339(),
                "last_seen_at": grant.last_seen_at.map(|stamp| stamp.to_rfc3339()),
                "expires_at": grant.expires_at.map(|stamp| stamp.to_rfc3339()),
            })
        })
        .collect();
    Json(json!({ "devices": items }))
}

/// POST /api/auth/pair/devices/:grant_id/revoke — revoke a paired device.
pub async fn pair_revoke(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(grant_id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    let purpose = {
        let mut conn = state
            .conn
            .get()
            .map_err(|_| unavailable_error(&locale))?;
        device_pairing::revoke_grant(&mut conn, user.user_id, grant_id)
            .map_err(|_| unavailable_error(&locale))?
    };
    if let Some(purpose) = purpose.as_deref() {
        if purpose == PairingKind::FreeAi.as_str() {
            let _ = crate::llm::free_relay::send_control(
                user.user_id,
                json!({ "type": "unlink", "provider": crate::core::ai_accounts::FREE, "reason": "revoked" }),
            );
        }
    }
    Ok(Json(json!({
        "success": true,
        "revoked": purpose.is_some(),
        "purpose": purpose,
    })))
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

    #[test]
    fn active_status_never_includes_the_raw_code() {
        let active = ActivePairing {
            id: Uuid::from_u128(7),
            kind: PairingKind::Login,
            expires_at: 1_800_000_000,
            device_label: Some("Phone".to_string()),
            created_at: 1_799_999_000,
        };
        let payload = active_payload(&active, "https://login.generalbots.org/");
        assert!(payload.get("code").is_none());
        assert_eq!(payload.get("request_id").and_then(Value::as_str), Some("00000000-0000-0000-0000-000000000007"));
        assert_eq!(payload.get("purpose").and_then(Value::as_str), Some("login"));
        assert_eq!(payload.get("device_label").and_then(Value::as_str), Some("Phone"));
    }
}
