//! Sheet WebSocket authentication (split from [`super::websocket`]).
//!
//! #2136 — the token used to be base64-decoded and trusted as-is, so anyone
//! could join a sheet as another user, or as a writable "guest", by handing
//! over a hand-made `{"alg":"none"}` payload. Identity now comes only from
//! [`botsecurity_core::verified_jwt::verify_saas_jwt`]: HS256 pinned, HMAC
//! compared in constant time, `exp`/`nbf` enforced. A refusal carries a stable
//! machine-readable code so the client sees why the upgrade was rejected.
//!
//! #3210 — the id this module returns is the actor every collaboration write is
//! attributed to, so it has to be the *same* id the REST sheet handlers use, or
//! per-author undo, the op log cursor and the ACL all address two different
//! people. See [`canonical_user_id`].

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use botsecurity_core::canonical_identity;
use botsecurity_core::verified_jwt::{bearer_token, verify_saas_jwt, JwtVerifyError};
use serde::Deserialize;

/// HttpOnly session cookie the suite/cloud SSO hop sets.
///
/// It carries the same signed JWT as a `Bearer` header, but page JavaScript
/// cannot read it. A cookie-only browser therefore has no token to put in
/// `?token=` (#3705), so the socket handler has to read the cookie itself.
pub const ACCESS_TOKEN_COOKIE: &str = "gb-access-token";

#[derive(Debug, Deserialize, Default)]
pub struct WsAuthQuery {
    #[serde(default)]
    pub token: String,
}

/// Canonical user id for a verified token subject.
///
/// The REST sheet middleware (`botserver/src/sheet/user_middleware.rs`) hands
/// every handler `AuthenticatedUser::user_id`, which the SaaS provider derives
/// with [`botsecurity_core::canonical_identity::canonical_user_id`]. A SaaS
/// subject is the directory user id — a decimal string under Zitadel — so
/// passing the raw claim through made the socket a *different* collaborator
/// than the same person's REST writes:
///
/// * the undo history recorded by `POST /api/sheet/cell` was keyed by the UUID
///   while an `undo` frame asked for the raw subject, so every server-side undo
///   came back `empty` (#3210),
/// * `GET /api/sheet/:id/ops?since=` read the REST session's op log while the
///   socket appended to a second one, so a reconnect replayed only half the
///   edits (#3208),
/// * ACL grants recorded per UUID never matched the socket caller.
///
/// Both spellings are folded into the one id the rest of the server uses for
/// `users.id`. An empty subject cannot name an owner and is refused.
pub fn canonical_user_id(sub: &str) -> Result<String, JwtVerifyError> {
    canonical_identity::canonical_user_id(sub)
        .map(|id| id.to_string())
        .ok_or(JwtVerifyError::MissingSubject)
}

/// Resolves `(user_id, display_name)` from a **verified** sheet token.
///
/// The display name prefers the verified `email` claim and falls back to the
/// subject, so a collaborator never gets to choose their own label. The id is
/// the canonical one from [`canonical_user_id`], never the raw claim.
pub fn extract_user_from_token(token: &str) -> Result<(String, String), JwtVerifyError> {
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

/// Resolves the collaborator from every credential a WS upgrade can carry.
///
/// The order is the same one the HTTP middleware documents — `Authorization:
/// Bearer` first, then `?token=`, then the HttpOnly `gb-access-token` cookie —
/// and a later source is only consulted when the earlier one does not verify.
/// Browser WebSocket upgrades cannot set a header, and the cookie is invisible
/// to page JavaScript, so the cookie fallback is what makes a cookie-only SSO
/// session connect at all (#3705). The absence of any credential is refused
/// exactly like a malformed token: no guest socket is ever created.
pub fn extract_user_from_request(
    headers: &HeaderMap,
    query_token: &str,
) -> Result<(String, String), JwtVerifyError> {
    let header = bearer_token(headers).map(str::to_string);
    let query = (!query_token.trim().is_empty()).then(|| query_token.trim().to_string());
    let candidates = [header, query, cookie_token(headers)];

    let mut last_error = None;
    for candidate in candidates.into_iter().flatten() {
        match extract_user_from_token(&candidate) {
            Ok(identity) => return Ok(identity),
            Err(error) => last_error = Some(error),
        }
    }
    match last_error {
        Some(error) => Err(error),
        None => Err(JwtVerifyError::Malformed),
    }
}

/// The `gb-access-token` cookie value, if the upgrade carried one.
///
/// Multiple `Cookie` headers are honoured (HTTP/2 may split them) and only the
/// first non-empty value of the canonical cookie name is returned.
fn cookie_token(headers: &HeaderMap) -> Option<String> {
    for value in headers.get_all("cookie") {
        let Ok(raw) = value.to_str() else { continue };
        for part in raw.split(';') {
            let Some((name, value)) = part.trim().split_once('=') else {
                continue;
            };
            if name.trim() == ACCESS_TOKEN_COOKIE && !value.is_empty() {
                return Some(value.trim().to_string());
            }
        }
    }
    None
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
/// The connection never upgrades, so no presence row and no write-capable
/// socket exists for a rejected token.
pub fn unauthorized(reason: JwtVerifyError) -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [
            ("x-auth-error", "invalid_token"),
            ("x-auth-reason", reason_code(&reason)),
        ],
        Json(serde_json::json!({
            "error": "invalid_token",
            "code": "sheet_ws_unauthorized",
            "reason": reason_code(&reason),
        })),
    )
        .into_response()
}

#[cfg(test)]
#[path = "websocket_auth_tests.rs"]
mod websocket_auth_tests;
