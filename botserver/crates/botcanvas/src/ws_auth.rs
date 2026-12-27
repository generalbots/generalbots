//! Canvas WebSocket authentication (split from [`crate::websocket`]).
//!
//! Identity comes only from [`botsecurity_core::verified_jwt::verify_saas_jwt`]:
//! HS256 pinned, HMAC compared in constant time, `exp`/`nbf` enforced, so a
//! hand-made `{"alg":"none"}` payload can never join a canvas.
//!
//! #3210 — the id this module returns is compared with the canvas owner and the
//! collaborator grants (`crate::websocket::authorize_canvas_ws`), so it has to be
//! the *same* id the Canvas REST handlers use. See [`canonical_user_id`].

use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use botsecurity_core::canonical_identity;
use botsecurity_core::verified_jwt::{verify_saas_jwt, JwtVerifyError};
use serde::Deserialize;

/// Reads the HttpOnly suite session cookie for the WebSocket upgrade.
///
/// Cookie-only sessions have no JS-readable token, so the socket authenticates
/// from the same `gb-access-token` cookie the REST layer receives.
pub fn token_from_cookie(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        let Some((name, value)) = part.split_once('=') else {
            continue;
        };
        if name.trim() != "gb-access-token" {
            continue;
        }
        let token = value.trim().trim_matches('"');
        if !token.is_empty() {
            return Some(token.to_string());
        }
    }
    None
}

#[derive(Debug, Deserialize, Default)]
pub struct WsAuthQuery {
    #[serde(default)]
    pub token: String,
}

/// Canonical user id for a verified token subject.
///
/// The Canvas REST middleware (`botserver/src/canvas/user_middleware.rs`) hands
/// every handler `CanvasUser::new(user_id)`, which the SaaS provider derives
/// with [`canonical_identity::canonical_user_id`] — the same derivation
/// `botcoredirectory`'s `stable_user_uuid` calls.
///
/// A SaaS subject is the directory user id — a decimal string under Zitadel — so
/// the raw claim could never be a UUID. `authorize_canvas_ws` parses the socket
/// identity into a [`uuid::Uuid`] (`crate::websocket`, `InvalidIdentity`) and
/// compares it with `canvas.created_by` and `canvas_collaborators.user_id`:
/// passing the raw claim through refused every directory account its own canvas
/// and matched no grant.
///
/// Both spellings are folded into the one id the rest of the server uses for
/// `users.id`. An empty subject cannot name an owner and is refused.
pub fn canonical_user_id(sub: &str) -> Result<String, JwtVerifyError> {
    canonical_identity::canonical_user_id(sub)
        .map(|id| id.to_string())
        .ok_or(JwtVerifyError::MissingSubject)
}

/// Resolves `(user_id, display_name)` from a **verified** canvas token.
///
/// The display name prefers the verified `email` claim and falls back to the
/// subject, so a collaborator never gets to choose their own label. The id is
/// the canonical one from [`canonical_user_id`], never the raw claim.
///
/// A request without a token is refused here, before any identity exists: a
/// canvas socket is never opened anonymously, and a placeholder id must never be
/// turned into a canonical one (that would make it a grantable principal).
pub fn extract_user_from_token(token: &str) -> Result<(String, String), JwtVerifyError> {
    if token.trim().is_empty() {
        return Err(JwtVerifyError::Malformed);
    }
    match verify_saas_jwt(token) {
        Ok(verified) => {
            let name = verified
                .email
                .clone()
                .unwrap_or_else(|| verified.sub.clone());
            Ok((canonical_user_id(&verified.sub)?, name))
        }
        Err(error) => {
            // Suite/cloud cookie sessions use an opaque `gb_*` server-issued
            // token rather than a signed JWT. Accept it only when it is present
            // in the verified login-session cache (which rehydrates after
            // restarts); unknown or forged values keep the JWT refusal.
            if let Some(entry) = botsecurity_core::lookup_session_cache(token) {
                let subject = if entry.user_id.trim().is_empty() {
                    entry.email.clone()
                } else {
                    entry.user_id.clone()
                };
                let name = if entry.email.trim().is_empty() {
                    subject.clone()
                } else {
                    entry.email.clone()
                };
                return Ok((canonical_user_id(&subject)?, name));
            }
            Err(error)
        }
    }
}

/// Stable machine-readable code for a refusal, safe to log and to return.
pub fn reason_code(reason: &JwtVerifyError) -> &'static str {
    match reason {
        JwtVerifyError::Malformed => "malformed_token",
        JwtVerifyError::InvalidHeader => "invalid_header",
        JwtVerifyError::UnsupportedAlgorithm => "unsupported_algorithm",
        JwtVerifyError::InvalidSignature => "invalid_signature",
        JwtVerifyError::MissingSecret => "verifier_unavailable",
        JwtVerifyError::InvalidPayload => "invalid_payload",
        JwtVerifyError::MissingSubject => "missing_subject",
        JwtVerifyError::MissingExpiry => "missing_expiry",
        JwtVerifyError::Expired => "token_expired",
        JwtVerifyError::NotYetValid => "token_not_yet_valid",
    }
}

/// Refuses the WebSocket upgrade with a machine-readable 401.
///
/// The connection never upgrades, so no presence frame and no channel
/// subscription exists for a rejected token.
pub fn unauthorized(reason: JwtVerifyError) -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [
            ("x-auth-error", "invalid_token"),
            ("x-auth-reason", reason_code(&reason)),
        ],
        Json(serde_json::json!({
            "error": "invalid_token",
            "code": "canvas_ws_unauthorized",
            "reason": reason_code(&reason),
        })),
    )
        .into_response()
}

#[cfg(test)]
#[path = "ws_auth_tests.rs"]
mod ws_auth_tests;
