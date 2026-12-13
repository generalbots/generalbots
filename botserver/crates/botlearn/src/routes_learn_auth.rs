//! Learner identity resolution for the Learn API (#2773, #3536).
//!
//! Kept out of `routes_learn.rs` so the route table stays under the 450-line
//! limit. A JWT-shaped token must pass SaaS verification; an opaque suite token
//! is a server-issued secret and keeps a stable derived id.

use axum::http::{HeaderMap, StatusCode};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use botsecurity_core::verified_jwt::{bearer_token, verify_saas_jwt, VerifiedJwt};
use uuid::Uuid;

/// User id named by a **verified** JWT subject: a UUID is used as-is, any
/// other subject becomes `UUIDv5("zitadel:{sub}")` (#2773).
pub fn user_id_from_verified(claims: &VerifiedJwt) -> Option<Uuid> {
    let raw = claims.sub.trim();
    if raw.is_empty() {
        return None;
    }
    Some(Uuid::parse_str(raw).unwrap_or_else(|_| {
        Uuid::new_v5(&Uuid::NAMESPACE_DNS, format!("zitadel:{raw}").as_bytes())
    }))
}

/// Resolve the current user id for an enrollment. JWT-shaped tokens must pass
/// [`verify_saas_jwt`]; opaque suite tokens are server-issued secrets.
pub fn user_id_from_headers(headers: &HeaderMap) -> Uuid {
    let Some(token) = bearer_token(headers) else {
        return Uuid::nil();
    };

    if token.split('.').count() == 3 {
        return match verify_saas_jwt(token) {
            Ok(claims) => user_id_from_verified(&claims).unwrap_or(Uuid::nil()),
            Err(_) => Uuid::nil(),
        };
    }

    Uuid::new_v5(&Uuid::NAMESPACE_OID, token.as_bytes())
}

/// Prefer the cookie session the auth middleware already verified; keep the
/// bearer/opaque-token path for native clients.
pub fn resolved_user_id(headers: &HeaderMap, user: &AuthenticatedUser) -> Uuid {
    let from_headers = user_id_from_headers(headers);
    if from_headers != Uuid::nil() {
        return from_headers;
    }
    if user.is_authenticated() && user.user_id != Uuid::nil() {
        return user.user_id;
    }
    Uuid::nil()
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
