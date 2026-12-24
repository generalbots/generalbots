//! Document WebSocket authentication (split from [`super`]).
//!
//! #2136 — the token used to be base64-decoded and trusted as-is, so anyone
//! could join a document as another user, or as a writable "guest", by handing
//! over a hand-made `{"alg":"none"}` payload. Identity now comes only from
//! [`botsecurity_core::verified_jwt::verify_saas_jwt`]: HS256 pinned, HMAC
//! compared in constant time, `exp`/`nbf` enforced. A refusal carries a stable
//! machine-readable code so the client sees why the upgrade was rejected.
//!
//! #3210 — the id this module returns is the actor the collaboration frames and
//! the edit gate are attributed to, so it has to be the *same* id the Docs REST
//! handlers use. See [`canonical_user_id`].

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use botsecurity_core::canonical_identity;
use botsecurity_core::verified_jwt::{verify_saas_jwt, JwtVerifyError};

/// Canonical user id for a verified token subject.
///
/// The Docs REST middleware (`botserver/src/docs/user_middleware.rs`) hands
/// every handler `AuthenticatedUser::user_id`, which the SaaS provider derives
/// with [`botsecurity_core::canonical_identity::canonical_user_id`] — the same
/// derivation `botcoredirectory`'s `stable_user_uuid` calls.
///
/// A SaaS subject is the directory user id — a decimal string under Zitadel — so
/// passing the raw claim through made the socket a *different* collaborator than
/// the same person's REST writes:
///
/// * `authorize_doc_ws` probed `users/{owner}/docs/{doc}.html`
///   (`collaboration/get_collab_channels.rs:202`) with the raw subject, while the
///   REST handler had written `users/{uuid}/docs/...`. The owner of a document
///   was therefore refused its own document (`document_access_denied`);
/// * `may_apply_edit` matches `u.id::text = $2`
///   (`collaboration/access_gate.rs:72`), so an `editor`/`owner` grant recorded
///   per `users.id` never matched and every edit frame was dropped.
///
/// Both spellings are folded into the one id the rest of the server uses for
/// `users.id`. An empty subject cannot name an owner and is refused.
pub(super) fn canonical_user_id(sub: &str) -> Result<String, JwtVerifyError> {
    canonical_identity::canonical_user_id(sub)
        .map(|id| id.to_string())
        .ok_or(JwtVerifyError::MissingSubject)
}

/// Reads the suite credential cookie for cookie-only WebSocket upgrades.
/// The value is still verified as a signed JWT by [`extract_user_from_token`].
pub(super) fn access_token_cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get(axum::http::header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|cookie| {
            let (name, value) = cookie.trim().split_once('=')?;
            if name == "gb-access-token" {
                let value = value.trim();
                if value.is_empty() { None } else { Some(value.to_string()) }
            } else {
                None
            }
        })
}

/// The WebSocket credential source order: explicit `?token=` first, then the
/// HttpOnly `gb-access-token` cookie the browser upgrade carries (#3705).
pub(super) fn ws_token(query_token: &str, headers: &HeaderMap) -> String {
    let query = query_token.trim();
    if !query.is_empty() {
        return query.to_string();
    }
    access_token_cookie(headers).unwrap_or_default()
}

/// Resolves `(user_id, display_name)` from a **verified** document token.
///
/// The display name prefers the verified `email` claim and falls back to the
/// subject, so a collaborator never gets to choose their own label. The id is
/// the canonical one from [`canonical_user_id`], never the raw claim.
pub(super) fn extract_user_from_token(token: &str) -> Result<(String, String), JwtVerifyError> {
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
pub(super) fn reason_code(reason: &JwtVerifyError) -> &'static str {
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
/// The connection never upgrades, so no presence row and no write-capable
/// socket exists for a rejected token.
pub(super) fn unauthorized(reason: JwtVerifyError) -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [
            ("x-auth-error", "invalid_token"),
            ("x-auth-reason", reason_code(&reason)),
        ],
        Json(serde_json::json!({
            "error": "invalid_token",
            "code": "docs_ws_unauthorized",
            "reason": reason_code(&reason),
        })),
    )
        .into_response()
}

#[cfg(test)]
#[path = "extract_user_from_token_tests.rs"]
mod extract_user_from_token_tests;
