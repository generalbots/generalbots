//! Learner identity resolution for the Learn API (#2773, #3536).
//!
//! Kept out of `routes_learn.rs` so the route table stays under the 450-line
//! limit. JWTs require SaaS verification. Opaque sessions identify the account
//! stored by the server so token rotation does not reset progress.

use axum::http::{HeaderMap, StatusCode};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use botsecurity_core::canonical_identity::canonical_user_id;
use botsecurity_core::tenant;
use botsecurity_core::verified_jwt::VerifiedJwt;
use uuid::Uuid;

/// User id named by a **verified** JWT subject: a UUID is used as-is, any
/// other subject becomes `UUIDv5("zitadel:{sub}")` (#2773).
pub fn user_id_from_verified(claims: &VerifiedJwt) -> Option<Uuid> {
    canonical_user_id(&claims.sub)
}

/// Both the suite cookie and native bearer resolve to the same users.id used
/// by the enrollment, quiz attempt, and certificate foreign keys.
pub fn user_id_from_headers(headers: &HeaderMap) -> Uuid {
    tenant::user_id_from_request(headers)
        .as_deref()
        .and_then(canonical_user_id)
        .unwrap_or_else(Uuid::nil)
}

/// Never pair one authenticated account with a different session's branch.
pub fn resolved_user_id(headers: &HeaderMap, user: &AuthenticatedUser) -> Uuid {
    let request_id = user_id_from_headers(headers);
    if !user.is_authenticated() {
        return request_id;
    }
    if !request_id.is_nil() && request_id != user.user_id {
        return Uuid::nil();
    }
    if let Some(org) = user.organization_id.filter(|id| !id.is_nil()) {
        if tenant::org_from_request(headers).is_some_and(|request_org| request_org != org) {
            return Uuid::nil();
        }
    }
    user.user_id
}

pub fn require_user(
    headers: &HeaderMap,
    user: &AuthenticatedUser,
) -> Result<Uuid, (StatusCode, String)> {
    let user_id = resolved_user_id(headers, user);
    if user_id == Uuid::nil() {
        return Err((
            StatusCode::UNAUTHORIZED,
            "Authentication required".to_string(),
        ));
    }
    Ok(user_id)
}

/// Resolve the learner named by a legacy enroll body. The authenticated
/// caller always wins; a body `user_id` may confirm the caller but can never
/// name someone else (#911 class). A nil id keeps older clients that only send
/// `course_id` working.
pub fn enroll_target_user(
    caller: Uuid,
    body_user: Option<Uuid>,
) -> Result<Uuid, (StatusCode, String)> {
    match body_user {
        Some(claimed) if !claimed.is_nil() && claimed != caller => Err((
            StatusCode::FORBIDDEN,
            "user_id must match the authenticated user".to_string(),
        )),
        _ => Ok(caller),
    }
}
