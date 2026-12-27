//! Offline unit tests for the Canvas socket identity (#3210).
//!
//! The canvas socket authorizes against `canvas.created_by` and
//! `canvas_collaborators.user_id`, both UUIDs written from the REST
//! `CanvasUser`. These tests pin that the verified subject is folded into that
//! same id — and that a token with no subject never becomes a grantable
//! principal.

use super::{canonical_user_id, extract_user_from_token, reason_code, token_from_cookie};
use axum::http::{HeaderMap, HeaderValue};
use botsecurity_core::verified_jwt::JwtVerifyError;

#[test]
fn a_zitadel_subject_resolves_to_the_same_uuid_the_rest_middleware_uses() {
    // Pinned against `botsecurity-auth/src/saas_jwt_auth.rs:77-79` and
    // `botcoredirectory`'s `stable_user_uuid`: both derive the `users.id` of a
    // numeric Zitadel subject with `UUIDv5(NAMESPACE_DNS, "zitadel:{sub}")`.
    assert_eq!(
        canonical_user_id("380726576955786242"),
        Ok("7abd9115-8b4c-5fda-a77c-249563796719".to_string())
    );
    // A subject that is already a UUID is the same id, not a second one.
    let uuid = "11111111-1111-1111-1111-111111111111";
    assert_eq!(canonical_user_id(uuid), Ok(uuid.to_string()));
    // Surrounding whitespace from a claim must not fork the identity.
    assert_eq!(
        canonical_user_id(" 380726576955786242 "),
        canonical_user_id("380726576955786242")
    );
    // A blank subject can never own a canvas.
    assert_eq!(
        canonical_user_id("   "),
        Err(JwtVerifyError::MissingSubject)
    );
    // Two different collaborators must never collapse into one id.
    assert_ne!(canonical_user_id("u1"), canonical_user_id("u2"));
}

#[test]
fn a_canonical_id_is_always_a_uuid_the_access_check_can_parse() {
    // `authorize_canvas_ws` parses the socket identity with `Uuid::parse_str`
    // and refuses `InvalidIdentity` otherwise; every non-empty subject must
    // survive that parse.
    for subject in ["380726576955786242", "u1", "ana@example.com"] {
        let id = match canonical_user_id(subject) {
            Ok(id) => id,
            Err(error) => panic!("{subject} must canonicalise: {error:?}"),
        };
        assert!(uuid::Uuid::parse_str(&id).is_ok(), "{subject} -> {id}");
    }
}

#[test]
fn a_tokenless_request_is_refused_before_any_identity_exists() {
    // An empty token must not mint a placeholder identity: a canonical id is a
    // grantable principal, so a guest would become one.
    assert_eq!(
        extract_user_from_token(""),
        Err(JwtVerifyError::Malformed)
    );
    assert_eq!(
        extract_user_from_token("   "),
        Err(JwtVerifyError::Malformed)
    );
    assert_eq!(reason_code(&JwtVerifyError::Malformed), "malformed_token");
}

#[test]
fn a_cookie_session_token_is_read_only_from_the_session_cookie() {
    let mut headers = HeaderMap::new();
    assert_eq!(token_from_cookie(&headers), None);
    headers.insert(
        axum::http::header::COOKIE,
        HeaderValue::from_static("theme=dark; gb-access-token=session-token; other=1"),
    );
    assert_eq!(
        token_from_cookie(&headers),
        Some("session-token".to_string())
    );

    let mut empty = HeaderMap::new();
    empty.insert(
        axum::http::header::COOKIE,
        HeaderValue::from_static("gb-access-token=; other=1"),
    );
    assert_eq!(token_from_cookie(&empty), None);
}
