//! Pairing the browser extension with the signed-in web account (#4638).
//!
//! The signed-in page creates a preapproved request. The extension posts the
//! one-time code to `/api/ai-accounts/free/pair` and receives a Free AI relay
//! access token plus a rotating single-use refresh token bound to its paired
//! device grant. It never receives a full suite session token.

use std::sync::Arc;

use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::Json;
use botcore::shared::state::AppState;
use botlib::db_pool::DbPool;
use botsecurity_auth::device_pairing::{self, PairingError, PairingKind, PairingState};
use diesel::RunQueryDsl;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::pairing_http::{client_metadata, free_pair_error, pair_error, same_origin_request};
use super::shared::ApiError;

const FREE_PAIR_MESSAGE: &str =
    "Scan the QR code or enter this pairing code in the General Bots browser extension → Free AI Router.";

/// Browser-facing login origin used for pairing URLs and QR codes.
pub(super) fn login_base_url(headers: &HeaderMap) -> String {
    if let Ok(base) = std::env::var("GB_LOGIN_URL") {
        let trimmed = base.trim().trim_end_matches('/');
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            return trimmed.to_string();
        }
    }
    let host = headers
        .get("x-forwarded-host")
        .or_else(|| headers.get(header::HOST))
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| safe_host_name(value));
    let Some(host) = host else {
        return "http://localhost:5000".to_string();
    };
    let scheme = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| value == "http" || value == "https")
        .unwrap_or_else(|| {
            if host.starts_with("localhost") || host.starts_with("127.") || host.starts_with("[::1]")
            {
                "http".to_string()
            } else {
                "https".to_string()
            }
        });
    format!("{scheme}://{host}")
}

fn safe_host_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 255
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(character, '.' | '-' | ':' | '[' | ']')
        })
}

/// Renders a local SVG QR code (no external service or CDN).
pub(super) fn render_qr_svg(data: &str) -> Option<String> {
    let code = qrcode::QrCode::new(data.as_bytes()).ok()?;
    let width = code.width();
    let colors = code.to_colors();
    let mut path = String::new();
    for y in 0..width {
        for x in 0..width {
            if colors.get(y * width + x) == Some(&qrcode::Color::Dark) {
                path.push_str(&format!("M{x},{y}h1v1h-1z"));
            }
        }
    }
    Some(format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {width}" width="220" height="220" role="img" aria-hidden="true" focusable="false" shape-rendering="crispEdges"><rect width="{width}" height="{width}" fill="#ffffff"/><path d="{path}" fill="#000000"/></svg>"##
    ))
}

/// Serializes one one-time pairing code with its scannable URL and QR image.
pub(super) fn pairing_payload(
    code: &str,
    expires_at: i64,
    kind: PairingKind,
    base_url: &str,
) -> Value {
    let base = base_url.trim_end_matches('/');
    let verification_uri = format!("{base}/login");
    let complete = if kind == PairingKind::FreeAi {
        format!("{base}/login?pair={code}&purpose={}", kind.as_str())
    } else {
        format!("{base}/login?pair={code}")
    };
    let qr_svg = render_qr_svg(&complete);
    let now = device_pairing::now();
    let expires_in = (expires_at - now).max(0);
    let expires_at_iso = chrono::DateTime::<chrono::Utc>::from_timestamp(expires_at, 0)
        .map(|stamp| stamp.to_rfc3339())
        .unwrap_or_else(|| expires_at.to_string());
    json!({
        "code": code,
        "purpose": kind.as_str(),
        "verification_uri": verification_uri,
        "verification_uri_complete": complete,
        "qr_svg": qr_svg,
        "expires_in": expires_in,
        "expires_at": expires_at_iso,
    })
}

/// Status-only payload (no raw code or QR: plaintext codes are never persisted).
pub(super) fn request_status_payload(
    row: &device_pairing::PairingRequestRow,
    base_url: &str,
) -> Value {
    let base = base_url.trim_end_matches('/');
    let state = row.state();
    let now = chrono::Utc::now().timestamp();
    json!({
        "request_id": row.id,
        "status": state.as_str(),
        "purpose": row.kind,
        "device_name": row.device_name,
        "platform": row.device_platform,
        "device_label": if row.device_name.is_empty() { Value::Null } else { json!(row.device_name) },
        "verification_uri": format!("{base}/login"),
        "expires_in": (row.expires_at.timestamp() - now).max(0),
        "expires_at": row.expires_at.to_rfc3339(),
        "active": matches!(state, PairingState::Pending | PairingState::Approved)
            && row.expires_at.timestamp() > now,
    })
}

/// Adds the latest active Free AI pairing request metadata to an account JSON.
pub(super) fn attach_pairing(
    account: &mut Value,
    pool: &DbPool,
    user_id: Uuid,
    headers: &HeaderMap,
) {
    let Ok(Some(row)) = pool
        .get()
        .map_err(|_| ())
        .and_then(|mut conn| {
            device_pairing::active_request(&mut conn, user_id, PairingKind::FreeAi)
                .map_err(|_| ())
        })
    else {
        return;
    };
    let base = login_base_url(headers);
    let payload = request_status_payload(&row, &base);
    if let Some(fields) = account.as_object_mut() {
        fields.insert("pairing_status".into(), json!(row.state().as_str()));
        fields.insert("pairing_request_id".into(), json!(row.id));
        fields.insert("pairing".into(), payload);
    }
}

/// Handles `POST /api/ai-accounts/free/connect`.
pub(super) fn connect_free(
    locale: &botcore::i18n::Locale,
    state: &Arc<AppState>,
    user_id: Uuid,
    headers: &HeaderMap,
) -> Result<Json<Value>, ApiError> {
    if crate::llm::free_relay::is_connected(user_id) {
        let info = crate::llm::free_relay::info(user_id).unwrap_or_default();
        if let Err(error) = crate::core::ai_accounts::mark_linked(
            &state.conn,
            user_id,
            crate::core::ai_accounts::FREE,
            info.email.as_deref(),
            info.plan.as_deref().or(Some("free")),
            None,
            None,
        ) {
            log::warn!("free connect: mark_linked failed: {error}");
        }
        return Ok(Json(json!({
            "provider": crate::core::ai_accounts::FREE,
            "state": "linked",
            "status": "linked",
            "plan": info.plan,
            "account_email": info.email,
            "message": "The free AI router is connected through the General Bots browser extension."
        })));
    }
    let metadata = client_metadata(headers, None, None);
    let created = {
        let mut conn = state.conn.get().map_err(|_| pairing_unavailable_error(locale))?;
        device_pairing::create_request(
            &mut conn,
            user_id,
            PairingKind::FreeAi,
            true,
            "owner",
            &metadata,
        )
        .map_err(|error| {
            let code = error.code();
            log::warn!("free connect: pairing unavailable: {code}");
            pairing_unavailable_error(locale)
        })?
    };
    let base = login_base_url(headers);
    let mut payload = pairing_payload(
        &created.code,
        created.request.expires_at_unix(),
        PairingKind::FreeAi,
        &base,
    );
    if let Some(fields) = payload.as_object_mut() {
        fields.insert("request_id".into(), json!(created.request.id));
    }
    Ok(Json(json!({
        "provider": crate::core::ai_accounts::FREE,
        "state": "waiting",
        "status": "connecting",
        "status_detail": created.request.state().as_str(),
        "request_id": created.request.id,
        "request": created.request.to_json(),
        "pairing_code": created.code,
        "pairing": payload,
        "message": FREE_PAIR_MESSAGE,
    })))
}

fn pairing_unavailable_error(locale: &botcore::i18n::Locale) -> ApiError {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({
            "error": "pairing-unavailable",
            "message": botcore::i18n::t(locale, "login-pair-error-unavailable"),
        })),
    )
}

/// Cancels pending Free AI pairing requests and revokes paired devices.
pub(super) fn clear_pairing_for_user(pool: &DbPool, user_id: Uuid) {
    if let Ok(mut conn) = pool.get() {
        let _ = device_pairing::cancel_pairings(&mut conn, user_id, Some(PairingKind::FreeAi));
        let _ = device_pairing::revoke_grants(&mut conn, user_id, Some(PairingKind::FreeAi));
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct PairBody {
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
pub struct RefreshPairBody {
    #[serde(default)]
    pub refresh_token: String,
}

pub(super) fn user_email(state: &AppState, user_id: Uuid) -> String {
    #[derive(diesel::QueryableByName)]
    struct EmailRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        email: String,
    }
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(_) => return "user@localhost".to_string(),
    };
    diesel::sql_query("SELECT email FROM users WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result::<EmailRow>(&mut conn)
        .map(|row| row.email)
        .unwrap_or_else(|_| "user@localhost".to_string())
}

fn pairing_client_origin_allowed(headers: &HeaderMap) -> bool {
    if same_origin_request(headers) {
        return true;
    }
    let extension_bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            let lower = value.trim().to_ascii_lowercase();
            lower == "bearer free-router-pairing" || lower == "bearer free-router-refresh"
        });
    if extension_bearer {
        return true;
    }
    headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            let lower = value.trim().to_ascii_lowercase();
            lower.starts_with("chrome-extension://")
                || lower.starts_with("moz-extension://")
                || lower.starts_with("safari-web-extension://")
        })
}

fn token_response(
    user_id: Uuid,
    email: &str,
    device_id: Uuid,
    request_id: Option<Uuid>,
    tokens: &device_pairing::RelayTokens,
) -> Json<Value> {
    let mut body = json!({
        "success": true,
        "access_token": tokens.access.token,
        "refresh_token": tokens.refresh.token,
        "token_type": "Bearer",
        "scope": device_pairing::SCOPE_RELAY,
        "expires_in": tokens.access.expires_in,
        "expires_at": tokens.access.expires_at.to_rfc3339(),
        "refresh_expires_in": tokens.refresh.expires_in,
        "refresh_expires_at": tokens.refresh.expires_at.to_rfc3339(),
        "user_id": user_id,
        "email": email,
        "device_id": device_id,
    });
    if let Some(request_id) = request_id {
        if let Some(fields) = body.as_object_mut() {
            fields.insert("request_id".into(), json!(request_id));
        }
    }
    Json(body)
}

/// POST /api/ai-accounts/free/pair — redeem a Free AI pairing code for scoped
/// relay access + refresh tokens bound to a paired-device grant.
pub async fn pair_free(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<PairBody>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !pairing_client_origin_allowed(&headers) {
        return Err(free_pair_error(PairingError::CrossOrigin));
    }
    if device_pairing::normalize_code(&body.code).is_empty() {
        return Err(pair_error(
            StatusCode::BAD_REQUEST,
            "pairing-invalid-code",
            "Enter the pairing code shown in General Bots Settings.",
        ));
    }
    if !device_pairing::is_valid_code_shape(&body.code) {
        return Err(free_pair_error(PairingError::Invalid));
    }
    let metadata = client_metadata(
        &headers,
        body.device_name.as_deref().or(body.device_label.as_deref()),
        body.platform.as_deref(),
    );
    let (claimed, tokens) = {
        let mut conn = state
            .conn
            .get()
            .map_err(|_| free_pair_error(PairingError::Unavailable))?;
        let claimed =
            device_pairing::claim_request(&mut conn, &body.code, PairingKind::FreeAi, &metadata)
                .map_err(free_pair_error)?;
        let tokens = device_pairing::issue_relay_tokens(
            &mut conn,
            claimed.user_id,
            claimed.id,
            &metadata,
        )
        .map_err(free_pair_error)?;
        (claimed, tokens)
    };
    let email = user_email(&state, claimed.user_id);
    Ok(token_response(
        claimed.user_id,
        &email,
        tokens.grant_id,
        Some(claimed.id),
        &tokens,
    ))
}

/// POST /api/ai-accounts/free/pair/refresh — rotate a single-use Free AI
/// refresh token into a fresh access/refresh pair for the same device.
pub async fn pair_free_refresh(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<RefreshPairBody>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !pairing_client_origin_allowed(&headers) {
        return Err(free_pair_error(PairingError::CrossOrigin));
    }
    if body.refresh_token.trim().is_empty() {
        return Err(pair_error(
            StatusCode::BAD_REQUEST,
            "pairing-invalid-refresh",
            "A refresh token is required.",
        ));
    }
    let (validated, tokens) = {
        let mut conn = state
            .conn
            .get()
            .map_err(|_| free_pair_error(PairingError::Unavailable))?;
        device_pairing::refresh_relay_tokens(&mut conn, &body.refresh_token)
            .map_err(free_pair_error)?
    };
    let email = user_email(&state, validated.user_id);
    Ok(token_response(
        validated.user_id,
        &email,
        tokens.grant_id,
        None,
        &tokens,
    ))
}

#[cfg(test)]
#[path = "free_tests.rs"]
mod tests;
