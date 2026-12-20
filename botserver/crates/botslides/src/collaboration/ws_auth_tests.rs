//! Offline unit tests for the collaboration token verifier (#2075).
//!
//! The slides WebSocket identifies a collaborator from a JWT that must now be
//! *verified*, not merely decoded: `extract_user_from_token` delegates to
//! `botsecurity_core::verified_jwt`, which pins HS256, compares the HMAC in
//! constant time and enforces `exp`/`nbf`. These tests mint real tokens with a
//! deterministic secret injected through the `#[cfg(test)]` verification seam
//! and pin the accept/reject boundary: a forged, unsigned (`alg: none`),
//! expired or foreign-key token yields an error instead of an identity, so the
//! upgrade is refused and no writable guest session is created. No test depends
//! on the process working directory or on a provisioned `botserver-stack`.

use super::{access_token_cookie, canonical_user_id, extract_user_from_token, TEST_JWT_SECRET};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use botsecurity_core::verified_jwt::JwtVerifyError;
use hmac::{Hmac, Mac};
use sha2::Sha256;

fn b64url(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Signs `claims` as HS256 with `secret`, the way the login path mints tokens.
fn sign_with(claims: serde_json::Value, secret: &str) -> String {
    let header = b64url(br#"{"alg":"HS256","typ":"JWT"}"#);
    let payload = b64url(claims.to_string().as_bytes());
    let signing_input = format!("{header}.{payload}");
    // HMAC-SHA256 accepts any byte string as a key, so this cannot fail.
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return signing_input;
    };
    mac.update(signing_input.as_bytes());
    format!("{signing_input}.{}", b64url(&mac.finalize().into_bytes()))
}

fn token(claims: serde_json::Value) -> String {
    sign_with(claims, TEST_JWT_SECRET)
}

fn claims() -> serde_json::Value {
    serde_json::json!({
        "sub": "u1",
        "email": "ana@example.com",
        "exp": chrono::Utc::now().timestamp() + 3600,
    })
}

#[test]
fn a_valid_token_yields_the_collaborator() {
    let expected_id = match canonical_user_id("u1") {
        Ok(id) => id,
        Err(error) => panic!("a non-empty subject must resolve: {error:?}"),
    };
    assert_eq!(
        extract_user_from_token(&token(claims())),
        Ok((expected_id, "ana@example.com".to_string()))
    );
}

#[test]
fn the_subject_is_the_display_name_when_no_email_is_present() {
    let expected_id = match canonical_user_id("u2") {
        Ok(id) => id,
        Err(error) => panic!("a non-empty subject must resolve: {error:?}"),
    };
    let token = token(serde_json::json!({
        "sub": "u2",
        "exp": chrono::Utc::now().timestamp() + 3600,
    }));
    assert_eq!(
        extract_user_from_token(&token),
        Ok((expected_id, "u2".to_string()))
    );
}

/// #3210 — the socket and the REST handlers must name the same person, or the
/// REST identity (`SlidesUser.id`) and the socket identity are two actors.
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
    // A blank subject can never name a deck owner.
    assert_eq!(
        canonical_user_id("   "),
        Err(JwtVerifyError::MissingSubject)
    );
    // Two different collaborators must never collapse into one id.
    assert_ne!(canonical_user_id("u1"), canonical_user_id("u2"));
}

#[test]
fn a_tampered_payload_is_refused() {
    // Same signature, another subject: the identity claim must not be trusted.
    let valid = token(claims());
    let mut parts: Vec<String> = valid.split('.').map(str::to_string).collect();
    let forged = serde_json::json!({
        "sub": "someone-else",
        "email": "victim@example.com",
        "exp": chrono::Utc::now().timestamp() + 3600,
    });
    parts[1] = b64url(forged.to_string().as_bytes());
    let tampered = parts.join(".");

    assert_eq!(
        extract_user_from_token(&tampered),
        Err(JwtVerifyError::InvalidSignature)
    );
}

#[test]
fn an_unsigned_alg_none_token_is_refused() {
    let header = b64url(br#"{"alg":"none","typ":"JWT"}"#);
    let payload = b64url(claims().to_string().as_bytes());
    let unsigned = format!("{header}.{payload}.");

    assert_eq!(
        extract_user_from_token(&unsigned),
        Err(JwtVerifyError::UnsupportedAlgorithm)
    );
}

#[test]
fn an_expired_token_is_refused() {
    let token = token(serde_json::json!({
        "sub": "u1",
        "email": "ana@example.com",
        "exp": 1,
    }));
    assert_eq!(
        extract_user_from_token(&token),
        Err(JwtVerifyError::Expired)
    );
}

#[test]
fn a_token_without_expiry_is_refused() {
    let token = token(serde_json::json!({ "sub": "u1" }));
    assert_eq!(
        extract_user_from_token(&token),
        Err(JwtVerifyError::MissingExpiry)
    );
}

#[test]
fn a_token_signed_with_another_key_is_refused() {
    let forged = sign_with(claims(), "attacker-controlled-secret");
    assert_eq!(
        extract_user_from_token(&forged),
        Err(JwtVerifyError::InvalidSignature)
    );
}

#[test]
fn a_token_without_subject_is_refused() {
    let token = token(serde_json::json!({
        "email": "ana@example.com",
        "exp": chrono::Utc::now().timestamp() + 3600,
    }));
    assert_eq!(
        extract_user_from_token(&token),
        Err(JwtVerifyError::MissingSubject)
    );
}

#[test]
fn malformed_tokens_are_rejected() {
    for token in ["", "no-dots", "only.two", "a.b.c.d"] {
        assert_eq!(
            extract_user_from_token(token),
            Err(JwtVerifyError::Malformed),
            "{token:?}"
        );
    }
}

#[test]
fn cookie_session_token_is_read_for_websocket_upgrade() {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        axum::http::header::COOKIE,
        axum::http::HeaderValue::from_static("theme=dark; gb-access-token=a.b.c; x=1"),
    );
    assert_eq!(access_token_cookie(&headers), Some("a.b.c".to_string()));
    let mut blank = axum::http::HeaderMap::new();
    blank.insert(
        axum::http::header::COOKIE,
        axum::http::HeaderValue::from_static("gb-access-token=; x=1"),
    );
    assert_eq!(access_token_cookie(&blank), None);
}

#[test]
fn a_header_that_is_not_json_is_refused() {
    // Three segments, but the header is not JSON.
    assert_eq!(
        extract_user_from_token("h.bm90LWpzb24.s"),
        Err(JwtVerifyError::InvalidHeader)
    );
}
