//! Login and device pairing endpoints (#4638).
//!
//! Requests, device metadata and scoped tokens are durable PostgreSQL rows
//! (`auth_device_pairings` / `auth_device_grants`). Owner-created requests are
//! preapproved, single-use codes are claimed explicitly by the other device,
//! and paired devices can be listed and revoked. Login claims mint a
//! revocable `gb_dev_` suite token; Free AI claims mint relay-scoped tokens.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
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
use uuid::Uuid;

use super::free;
// Error key mapping lives in pairing_http (e.g. login-pair-error-cross-origin).
use super::pairing_http::{
    client_metadata, cross_origin_error, map_pairing_error, pairing_error, same_origin_request,
    unavailable_error,
};
use crate::security::auth_api::types::AuthenticatedUser;

const PAIR_SESSION_MAX_AGE: u64 = 24 * 60 * 60;

#[derive(Debug, Default, Deserialize)]
pub struct PairStartBody {
    #[serde(default)]
    pub device_label: Option<String>,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub platform: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct PairClaimBody {
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub device_label: Option<String>,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub platform: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct PairActionBody {
    #[serde(default)]
    pub request_id: Option<Uuid>,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub purpose: Option<String>,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub platform: Option<String>,
}

pub type PairDenyBody = PairActionBody;

#[derive(Debug, Default, Deserialize)]
pub struct PairStatusQuery {
    #[serde(default)]
    pub request_id: Option<Uuid>,
    #[serde(default)]
    pub purpose: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
}

/// POST /api/auth/pair/start — create a preapproved login pairing request.
pub async fn pair_start(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    body: Option<Json<PairStartBody>>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    let body = body.map(|Json(value)| value).unwrap_or_default();
    let metadata = client_metadata(
        &headers,
        body.device_name.as_deref().or(body.device_label.as_deref()),
        body.platform.as_deref(),
    );
    let created = {
        let mut conn = state
            .conn
            .get()
            .map_err(|_| unavailable_error(&locale))?;
        device_pairing::create_request(
            &mut conn,
            user.user_id,
            PairingKind::Login,
            true,
            "owner",
            &metadata,
        )
        .map_err(|error| map_pairing_error(&locale, error))?
    };
    let base = free::login_base_url(&headers);
    let payload = free::pairing_payload(
        &created.code,
        created.request.expires_at_unix(),
        PairingKind::Login,
        &base,
    );
    let mut body = payload.clone();
    if let Some(fields) = body.as_object_mut() {
        fields.insert("success".into(), json!(true));
        fields.insert("status".into(), json!(created.request.state().as_str()));
        fields.insert("request_id".into(), json!(created.request.id));
        fields.insert("request".into(), created.request.to_json());
        fields.insert("pairing".into(), payload);
    }
    Ok(Json(body))
}

/// GET /api/auth/pair/status — current state of the caller's pairing request.
pub async fn pair_status(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Query(query): Query<PairStatusQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    let kind = query
        .kind
        .as_deref()
        .or(query.purpose.as_deref())
        .and_then(PairingKind::parse)
        .unwrap_or(PairingKind::Login);
    let row = {
        let mut conn = state
            .conn
            .get()
            .map_err(|_| unavailable_error(&locale))?;
        device_pairing::latest_request(&mut conn, user.user_id, kind, query.request_id)
            .map_err(|error| map_pairing_error(&locale, error))?
    };
    let Some(row) = row else {
        return Ok(Json(json!({
            "active": false,
            "status": "none",
            "request_id": Value::Null,
            "pairing": Value::Null,
            "request": Value::Null,
        })));
    };
    let base = free::login_base_url(&headers);
    let pairing = free::request_status_payload(&row, &base);
    Ok(Json(json!({
        "active": row.is_active(),
        "status": row.state().as_str(),
        "request_id": row.id,
        "pairing": pairing,
        "request": row.to_json(),
    })))
}

fn action_identifier(body: &PairActionBody) -> (Option<Uuid>, Option<String>) {
    let code = body
        .code
        .as_deref()
        .map(device_pairing::normalize_code)
        .filter(|value| !value.is_empty());
    (body.request_id, code)
}

/// POST /api/auth/pair/approve — explicit owner approval of a pending request.
pub async fn pair_approve(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(body): Json<PairActionBody>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    if !same_origin_request(&headers) {
        return Err(cross_origin_error(&locale));
    }
    let (request_id, code) = action_identifier(&body);
    if request_id.is_none() && code.is_none() {
        return Err(pairing_error(
            StatusCode::BAD_REQUEST,
            &locale,
            PairingError::Invalid.code(),
            "login-pair-error-invalid",
        ));
    }
    let approver = client_metadata(&headers, body.device_name.as_deref(), body.platform.as_deref());
    let row = {
        let mut conn = state
            .conn
            .get()
            .map_err(|_| unavailable_error(&locale))?;
        device_pairing::approve_request(
            &mut conn,
            user.user_id,
            request_id,
            code.as_deref(),
            &approver,
        )
        .map_err(|error| map_pairing_error(&locale, error))?
    };
    Ok(Json(json!({
        "success": true,
        "status": row.state().as_str(),
        "request_id": row.id,
        "request": row.to_json(),
    })))
}

/// POST /api/auth/pair/deny — owner deny or confirmation-screen cancellation.
pub async fn pair_deny(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(body): Json<PairActionBody>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    if !same_origin_request(&headers) {
        return Err(cross_origin_error(&locale));
    }
    let (request_id, code) = action_identifier(&body);
    if user.user_id.is_nil() {
        let Some(code) = code.as_deref() else {
            return Ok(Json(json!({ "success": true, "denied": true })));
        };
        let kind = body
            .purpose
            .as_deref()
            .and_then(PairingKind::parse)
            .unwrap_or(PairingKind::Login);
        if let Ok(mut conn) = state.conn.get() {
            let _ = device_pairing::deny_pairing(&mut conn, code, kind);
        }
        return Ok(Json(json!({ "success": true, "denied": true })));
    }
    if request_id.is_none() && code.is_none() {
        return Err(pairing_error(
            StatusCode::BAD_REQUEST,
            &locale,
            PairingError::Invalid.code(),
            "login-pair-error-invalid",
        ));
    }
    let row = {
        let mut conn = state
            .conn
            .get()
            .map_err(|_| unavailable_error(&locale))?;
        device_pairing::deny_request(&mut conn, user.user_id, request_id, code.as_deref())
            .map_err(|error| map_pairing_error(&locale, error))?
    };
    Ok(Json(json!({
        "success": true,
        "status": row.state().as_str(),
        "request_id": row.id,
        "request": row.to_json(),
    })))
}

/// POST /api/auth/pair/cancel — owner cancels one request or all active login ones.
pub async fn pair_cancel(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    body: Option<Json<PairActionBody>>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    if !same_origin_request(&headers) {
        return Err(cross_origin_error(&locale));
    }
    let body = body.map(|Json(value)| value).unwrap_or_default();
    let (request_id, code) = action_identifier(&body);
    let mut conn = state
        .conn
        .get()
        .map_err(|_| unavailable_error(&locale))?;
    if request_id.is_none() && code.is_none() {
        let cancelled = device_pairing::cancel_pairings(&mut conn, user.user_id, Some(PairingKind::Login))
            .map_err(|error| map_pairing_error(&locale, error))?;
        return Ok(Json(json!({
            "success": true,
            "cancelled": cancelled,
            "status": "cancelled",
        })));
    }
    let row = device_pairing::cancel_request(&mut conn, user.user_id, request_id, code.as_deref())
        .map_err(|error| map_pairing_error(&locale, error))?;
    Ok(Json(json!({
        "success": true,
        "cancelled": 1,
        "status": row.state().as_str(),
        "request_id": row.id,
        "request": row.to_json(),
    })))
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
    body: Option<Json<PairClaimBody>>,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    if !same_origin_request(&headers) {
        return Err(cross_origin_error(&locale));
    }
    let body = body.map(|Json(value)| value).unwrap_or_default();
    if device_pairing::normalize_code(&body.code).is_empty() {
        return Err(pairing_error(
            StatusCode::BAD_REQUEST,
            &locale,
            "pairing-invalid-code",
            "login-pair-error-empty",
        ));
    }
    if !device_pairing::is_valid_code_shape(&body.code) {
        return Err(pairing_error(
            StatusCode::BAD_REQUEST,
            &locale,
            PairingError::Invalid.code(),
            "login-pair-error-invalid",
        ));
    }
    let metadata = client_metadata(
        &headers,
        body.device_name.as_deref().or(body.device_label.as_deref()),
        body.platform.as_deref(),
    );
    let (claimed, issued) = {
        let mut conn = state
            .conn
            .get()
            .map_err(|_| unavailable_error(&locale))?;
        let claimed = device_pairing::claim_request(
            &mut conn,
            &body.code,
            PairingKind::Login,
            &metadata,
        )
        .map_err(|error| map_pairing_error(&locale, error))?;
        let issued = device_pairing::issue_login_token(
            &mut conn,
            claimed.user_id,
            claimed.id,
            &metadata,
        )
        .map_err(|error| map_pairing_error(&locale, error))?;
        (claimed, issued)
    };
    let email = free::user_email(&state, claimed.user_id);
    let role = crate::security::user_role::resolve_user_role(&state.conn, claimed.user_id);
    crate::main_module::routes::cloud_sso_handler::session::create_suite_session_with_token(
        &issued.token,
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
        "device_id": issued.grant_id,
        "request_id": claimed.id,
        "expires_in": issued.expires_in,
        "redirect": "/dashboard",
        "workspace_url": Value::Null,
    });
    Ok(with_session_cookie(response_body, &issued.token, &headers))
}

/// GET /api/auth/devices (and /api/auth/pair/devices) — paired devices.
pub async fn list_devices(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    super::pairing_devices::list_devices(state, user).await
}

/// POST /api/auth/devices/:device_id/revoke — revoke a paired device and all
/// of its login/Free AI relay/refresh tokens.
pub async fn revoke_device(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(device_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    super::pairing_devices::revoke_device(state, user, device_id, headers).await
}

#[cfg(test)]
#[path = "device_pairing_tests.rs"]
mod tests;