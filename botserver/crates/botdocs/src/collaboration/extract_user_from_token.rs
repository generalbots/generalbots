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

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use botsecurity_core::verified_jwt::{verify_saas_jwt, JwtVerifyError};
use uuid::Uuid;

/// Canonical user id for a verified token subject.
///
/// The Docs REST middleware (`botserver/src/docs/user_middleware.rs`) hands
/// every handler `AuthenticatedUser::user_id`, which the SaaS provider derives
/// as `Uuid::parse_str(sub)` or `UUIDv5(NAMESPACE_DNS, "zitadel:{sub}")`
/// (`botsecurity-auth/src/saas_jwt_auth.rs:77-79`, the same derivation as
/// `botcoredirectory`'s `stable_user_uuid` at
/// `botcoredirectory/src/auth_routes/login/resolve_role.rs:160-170`).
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

/// Resolves `(user_id, display_name)` from a **verified** document token.
///
/// The display name prefers the verified `email` claim and falls back to the
/// subject, so a collaborator never gets to choose their own label. The id is
/// the canonical one from [`canonical_user_id`], never the raw claim.
pub(super) fn extract_user_from_token(token: &str) -> Result<(String, String), JwtVerifyError> {
    let verified = verify_saas_jwt(token)?;
    let name = verified
        .email
        .clone()
        .unwrap_or_else(|| verified.sub.clone());
    Ok((canonical_user_id(&verified.sub)?, name))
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
