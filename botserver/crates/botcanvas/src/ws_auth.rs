//! Canvas WebSocket authentication (split from [`crate::websocket`]).
//!
//! Identity comes only from [`botsecurity_core::verified_jwt::verify_saas_jwt`]:
//! HS256 pinned, HMAC compared in constant time, `exp`/`nbf` enforced, so a
//! hand-made `{"alg":"none"}` payload can never join a canvas.
//!
//! #3210 — the id this module returns is compared with the canvas owner and the
//! collaborator grants (`crate::websocket::authorize_canvas_ws`), so it has to be
//! the *same* id the Canvas REST handlers use. See [`canonical_user_id`].

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use botsecurity_core::verified_jwt::{verify_saas_jwt, JwtVerifyError};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Debug, Deserialize, Default)]
pub struct WsAuthQuery {
    #[serde(default)]
    pub token: String,
}

/// Canonical user id for a verified token subject.
///
/// The Canvas REST middleware (`botserver/src/canvas/user_middleware.rs`) hands
/// every handler `CanvasUser::new(user_id)`, which the SaaS provider derives as
/// `Uuid::parse_str(sub)` or `UUIDv5(NAMESPACE_DNS, "zitadel:{sub}")`
/// (`botsecurity-auth/src/saas_jwt_auth.rs:77-79`, the same derivation as
/// `botcoredirectory`'s `stable_user_uuid` at
/// `botcoredirectory/src/auth_routes/login/resolve_role.rs:160-170`).
///
/// A SaaS subject is the directory user id — a decimal string under Zitadel — so
/// the raw claim could never be a UUID. `authorize_canvas_ws` parses the socket
/// identity into a [`Uuid`] (`crate::websocket`, `InvalidIdentity`) and compares
/// it with `canvas.created_by` and `canvas_collaborators.user_id`: passing the
/// raw claim through refused every directory account its own canvas and matched
/// no grant.
///
/// Both spellings are folded into the one id the rest of the server uses for
/// `users.id`. An empty subject cannot name an owner and is refused.
pub fn canonical_user_id(sub: &str) -> Result<String, JwtVerifyError> {
    let trimmed = sub.trim();
    if trimmed.is_empty() {
        return Err(JwtVerifyError::MissingSubject);
    }
    match Uuid::parse_str(trimmed) {
        Ok(uuid) => Ok(uuid.to_string()),
        Err(_) => Ok(Uuid::new_v5(
            &Uuid::NAMESPACE_DNS,
            format!("zitadel:{trimmed}").as_bytes(),
        )
        .to_string()),
    }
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
    let verified = verify_saas_jwt(token)?;
    let name = verified
        .email
        .clone()
        .unwrap_or_else(|| verified.sub.clone());
    Ok((canonical_user_id(&verified.sub)?, name))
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
