//! Deck WebSocket authentication (split from [`super::ws`]).
//!
//! #2075 — the token used to be base64-decoded and trusted as-is, so anyone
//! could join a deck as another user, or as a writable "guest", by handing over
//! a hand-made `{"alg":"none"}` payload. Identity now comes only from
//! [`botsecurity_core::verified_jwt::verify_saas_jwt`]: HS256 pinned, HMAC
//! compared in constant time, `exp`/`nbf` enforced. A refusal carries a stable
//! machine-readable code so the client sees why the upgrade was rejected.
//!
//! #3210 — the id this module returns is the actor every presence frame,
//! presenter claim and mention is attributed to, so it has to be the *same* id
//! the Slides REST handlers use for the same person. See [`canonical_user_id`].

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use botsecurity_core::canonical_identity;
use botsecurity_core::verified_jwt::{self, JwtVerifyError};
use serde::Deserialize;

#[derive(Debug, Deserialize, Default)]
pub struct WsAuthQuery {
    #[serde(default)]
    pub token: String,
}

/// Reads the suite credential cookie for cookie-only WebSocket upgrades.
/// The value is still verified as a signed JWT by [`extract_user_from_token`].
pub fn access_token_cookie(headers: &HeaderMap) -> Option<String> {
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

/// Deterministic signing secret used only by this module's unit tests.
///
/// Production builds never read it: [`verify_token`] resolves the persisted
/// SaaS secret through `verify_saas_jwt`. Tests inject this value into
/// `verify_hs256_jwt` so they are independent of the process working directory
/// and of a provisioned `botserver-stack`, while exercising the very same
/// header / algorithm / HMAC / expiry checks production relies on.
#[cfg(test)]
pub(crate) const TEST_JWT_SECRET: &str = "botslides-ws-auth-test-only-secret";

/// Verifies `token` into claims.
///
/// The `#[cfg(test)]` overload is the seam that keeps the unit tests hermetic;
/// the production overload is unchanged and keeps failing closed when no secret
/// has been persisted.
#[cfg(test)]
fn verify_token(token: &str) -> Result<verified_jwt::VerifiedJwt, JwtVerifyError> {
    verified_jwt::verify_hs256_jwt(token, TEST_JWT_SECRET)
}

#[cfg(not(test))]
fn verify_token(token: &str) -> Result<verified_jwt::VerifiedJwt, JwtVerifyError> {
    verified_jwt::verify_saas_jwt(token)
}

/// Resolves `(user_id, display_name)` from a **verified** deck token.
///
/// The display name prefers the verified `email` claim and falls back to the
/// subject, so a collaborator never gets to choose their own label. The id is
/// the canonical one from [`canonical_user_id`], never the raw claim.
pub fn extract_user_from_token(token: &str) -> Result<(String, String), JwtVerifyError> {
    match verify_token(token) {
        Ok(verified) => {
            let name = verified
                .email
                .clone()
                .unwrap_or_else(|| verified.sub.clone());
            Ok((canonical_user_id(&verified.sub)?, name))
        }
        Err(error) => {
            // Suite/cloud cookie sessions use an opaque `gb_*` server-issued
            // token rather than a signed JWT. It is valid only when it is
            // present in the verified login-session cache (which also
            // rehydrates from `login_sessions` after restarts). Unknown or
            // forged values keep the original JWT refusal.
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

/// Canonical user id for a verified token subject.
///
/// The Slides REST middleware (`botserver/src/slides/user_middleware.rs`) hands
/// every handler `AuthenticatedUser::user_id`, which the SaaS provider derives
/// with [`canonical_identity::canonical_user_id`] — the same derivation
/// `botcoredirectory`'s `stable_user_uuid` calls.
///
/// A SaaS subject is the directory user id — a decimal string under Zitadel — so
/// passing the raw claim through made the socket a *third* spelling of the same
/// person: `access::resolve_deck_scope` compares grants against
/// `SlidesUser.id`/`SlidesUser.name` (`botslides/src/access.rs:64-67`) and the
/// storage prefix is `users/{uuid}/presentations` (`botslides/src/storage.rs:64`),
/// while presence, typing, selections, the presenter claim and the mention
/// record's `from_user_id` were keyed by the raw claim. A client that resolves
/// those against the REST identity saw a stranger, and no grant could ever match
/// the socket actor.
///
/// Both spellings are folded into the one id the rest of the server uses for
/// `users.id`. An empty subject cannot name an owner and is refused.
pub fn canonical_user_id(sub: &str) -> Result<String, JwtVerifyError> {
    canonical_identity::canonical_user_id(sub)
        .map(|id| id.to_string())
        .ok_or(JwtVerifyError::MissingSubject)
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
            "code": "slides_ws_unauthorized",
            "reason": reason_code(&reason),
        })),
    )
        .into_response()
}

#[cfg(test)]
#[path = "ws_auth_tests.rs"]
mod ws_auth_tests;
