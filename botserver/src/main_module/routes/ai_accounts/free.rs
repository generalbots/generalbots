//! Pairing the browser extension with the signed-in web account (#4638).
//!
//! The signed-in page creates a short-lived code for the authenticated person.
//! The extension either scans the QR code / opens the pairing URL or posts the
//! code to `/api/ai-accounts/free/pair` and receives a fresh suite session
//! token, so the user never copies a JWT by hand.

use std::sync::Arc;

use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::Json;
use botcore::shared::state::AppState;
use botlib::db_pool::DbPool;
use botsecurity_auth::device_pairing::{self, PairingError, PairingKind};
use diesel::RunQueryDsl;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::shared::ApiError;

const FREE_PAIR_MESSAGE: &str =
    "Scan the QR code or enter this pairing code in the General Bots browser extension → Free AI Router.";

/// Browser-facing login origin used for pairing URLs and QR codes.
///
/// `GB_LOGIN_URL` is authoritative when configured; direct requests fall back
/// to the validated Host/forwarded headers so local and self-hosted instances
/// generate scannable links without hardcoding a public domain.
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

/// Serializes one pairing code with its scannable URL and QR image.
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

/// Adds the active Free AI pairing request metadata to an account JSON object.
/// The raw code is only returned once by `connect_free`; later reads expose
/// the request id and expiry so the database never needs plaintext codes.
pub(super) fn attach_pairing(
    account: &mut Value,
    pool: &DbPool,
    user_id: Uuid,
    headers: &HeaderMap,
) {
    let active = pool
        .get()
        .ok()
        .and_then(|mut conn| device_pairing::active_pairing(&mut conn, user_id, PairingKind::FreeAi));
    let Some(active) = active else {
        return;
    };
    let base = login_base_url(headers);
    let expires_in = (active.expires_at - device_pairing::now()).max(0);
    let expires_at = chrono::DateTime::<chrono::Utc>::from_timestamp(active.expires_at, 0)
        .map(|stamp| stamp.to_rfc3339())
        .unwrap_or_else(|| active.expires_at.to_string());
    let payload = json!({
        "request_id": active.id,
        "purpose": active.kind.as_str(),
        "verification_uri": format!("{}/login", base.trim_end_matches('/')),
        "expires_in": expires_in,
        "expires_at": expires_at,
        "device_label": active.device_label,
    });
    if let Some(fields) = account.as_object_mut() {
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
    let issued = {
        let mut conn = state.conn.get().map_err(|_| pairing_unavailable_error(locale))?;
        device_pairing::create_pairing(
            &mut conn,
            user_id,
            PairingKind::FreeAi,
            None,
        )
        .map_err(|error| {
            let code = error.code();
            log::warn!("free connect: pairing unavailable: {code}");
            pairing_unavailable_error(locale)
        })?
    };
    let base = login_base_url(headers);
    let mut payload = pairing_payload(&issued.code, issued.expires_at, PairingKind::FreeAi, &base);
    if let Some(fields) = payload.as_object_mut() {
        fields.insert("request_id".into(), json!(issued.id));
    }
    Ok(Json(json!({
        "provider": crate::core::ai_accounts::FREE,
        "state": "waiting",
        "status": "connecting",
        "pairing_code": issued.code,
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

#[derive(Debug, Deserialize)]
pub struct PairBody {
    pub code: String,
    #[serde(default)]
    pub device_label: Option<String>,
}

fn pair_error(status: StatusCode, message: &str) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": message })))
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

/// POST /api/ai-accounts/free/pair — redeem a pairing code for a suite token.
pub async fn pair_free(
    State(state): State<Arc<AppState>>,
    Json(body): Json<PairBody>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if device_pairing::normalize_code(&body.code).is_empty() {
        return Err(pair_error(
            StatusCode::BAD_REQUEST,
            "Enter the pairing code shown in General Bots Settings.",
        ));
    }
    let claimed = {
        let mut conn = state
            .conn
            .get()
            .map_err(|_| pair_error(StatusCode::SERVICE_UNAVAILABLE, "Pairing is unavailable right now."))?;
        device_pairing::claim_pairing(&mut conn, &body.code, PairingKind::FreeAi).map_err(
            |error| match error {
                PairingError::Invalid => pair_error(
                    StatusCode::BAD_REQUEST,
                    "This pairing code is invalid or already used.",
                ),
                PairingError::Expired => pair_error(
                    StatusCode::BAD_REQUEST,
                    "This pairing code expired. Generate a new one in Settings.",
                ),
                PairingError::Unavailable => pair_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Pairing is unavailable right now.",
                ),
            },
        )?
    };
    let email = user_email(&state, claimed.user_id);
    let role = crate::security::user_role::resolve_user_role(&state.conn, claimed.user_id);
    let token = crate::main_module::routes::cloud_sso_handler::session::create_suite_session(
        &email,
        &claimed.user_id.to_string(),
        None,
        vec![role],
        None,
    )
    .await;
    let grant_id = state.conn.get().ok().and_then(|mut conn| {
        device_pairing::record_grant(
            &mut conn,
            claimed.user_id,
            claimed.id,
            claimed.kind,
            &token,
            body.device_label.as_deref(),
        )
        .map_err(|error| {
            log::warn!("free pair: device grant not recorded: {error}");
        })
        .ok()
    });
    Ok(Json(json!({
        "success": true,
        "access_token": token,
        "user_id": claimed.user_id,
        "email": email,
        "device_grant_id": grant_id,
        "scopes": ["free-router"],
    })))
}
