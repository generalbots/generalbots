//! Offline unit tests for the sheet collaboration token verifier (#2136).
//!
//! The sheet WebSocket identifies a collaborator from a JWT that must now be
//! *verified*, not merely decoded: `extract_user_from_token` delegates to
//! `botsecurity_core::verified_jwt::verify_saas_jwt`, which pins HS256,
//! compares the HMAC in constant time and enforces `exp`/`nbf`. These tests
//! mint real tokens with the secret the verifier resolves in this process and
//! pin the accept/reject boundary: a forged, unsigned (`alg: none`), expired or
//! foreign-key token yields an error instead of an identity, so the upgrade is
//! refused and no writable guest session is created.

use super::{
    canonical_user_id, extract_user_from_request, extract_user_from_token, reason_code, unauthorized,
};
use axum::http::{HeaderMap, StatusCode};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use botsecurity_core::verified_jwt::{resolve_saas_jwt_secret, JwtVerifyError};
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
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("hmac key");
    mac.update(signing_input.as_bytes());
    format!("{signing_input}.{}", b64url(&mac.finalize().into_bytes()))
}

fn token(claims: serde_json::Value) -> String {
    sign_with(claims, &resolve_saas_jwt_secret().expect("saas jwt secret"))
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
    let token = token(serde_json::json!({
        "sub": "u2",
        "exp": chrono::Utc::now().timestamp() + 3600,
    }));
    let expected_id = match canonical_user_id("u2") {
        Ok(id) => id,
        Err(error) => panic!("a non-empty subject must resolve: {error:?}"),
    };
    assert_eq!(
        extract_user_from_token(&token),
        Ok((expected_id, "u2".to_string()))
    );
}

/// #3210 — the socket and the REST handlers must name the same person, or a
/// REST-recorded undo history can never be reverted by an `undo` frame.
#[test]
fn a_zitadel_subject_resolves_to_the_same_uuid_the_rest_middleware_uses() {
    // Pinned against `botsecurity-auth/src/saas_jwt_auth.rs` and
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
    // A blank subject can never own a workbook.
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
fn a_header_that_is_not_json_is_refused() {
    // Three segments, but the header is not JSON.
    assert_eq!(
        extract_user_from_token("h.bm90LWpzb24.s"),
        Err(JwtVerifyError::InvalidHeader)
    );
}

#[test]
fn a_refusal_is_a_401_with_a_reason_code() {
    let response = unauthorized(JwtVerifyError::Expired);

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response
            .headers()
            .get("x-auth-reason")
            .and_then(|value| value.to_str().ok()),
        Some("token_expired")
    );
}

#[test]
fn every_refusal_maps_to_a_distinct_machine_readable_code() {
    let codes = [
        reason_code(&JwtVerifyError::Malformed),
        reason_code(&JwtVerifyError::InvalidHeader),
        reason_code(&JwtVerifyError::UnsupportedAlgorithm),
        reason_code(&JwtVerifyError::InvalidSignature),
        reason_code(&JwtVerifyError::MissingSecret),
        reason_code(&JwtVerifyError::InvalidPayload),
        reason_code(&JwtVerifyError::MissingSubject),
        reason_code(&JwtVerifyError::MissingExpiry),
        reason_code(&JwtVerifyError::Expired),
        reason_code(&JwtVerifyError::NotYetValid),
    ];

    let mut unique = codes.to_vec();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), codes.len(), "{codes:?}");
}

/// #3705 — the browser WebSocket upgrade carries no Authorization header and
/// the SSO flow deliberately leaves JavaScript unable to read the HttpOnly
/// `gb-access-token` cookie. The handshake must therefore authenticate from
/// the cookie itself, or a cookie-only session never connects.
fn handshake_with(cookie: Option<&str>, header: Option<&str>) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if let Some(value) = cookie {
        headers.insert(
            "cookie",
            axum::http::HeaderValue::from_str(value).expect("cookie value"),
        );
    }
    if let Some(value) = header {
        headers.insert(
            axum::http::header::AUTHORIZATION,
            axum::http::HeaderValue::from_str(value).expect("authorization value"),
        );
    }
    headers
}

fn expected_identity() -> (String, String) {
    match canonical_user_id("u1") {
        Ok(id) => (id, "ana@example.com".to_string()),
        Err(error) => panic!("a non-empty subject must resolve: {error:?}"),
    }
}

#[test]
fn a_cookie_only_ws_handshake_authenticates() {
    let cookie = format!("theme=dark; gb-access-token={}; lang=en", token(claims()));
    let headers = handshake_with(Some(&cookie), None);

    assert_eq!(
        extract_user_from_request(&headers, ""),
        Ok(expected_identity()),
        "the HttpOnly SSO cookie is the only credential a browser session has"
    );
}

#[test]
fn a_query_token_is_used_before_the_cookie() {
    let cookie = format!("gb-access-token={}", token(claims()));
    let other = token(serde_json::json!({
        "sub": "u2",
        "email": "bob@example.com",
        "exp": chrono::Utc::now().timestamp() + 3600,
    }));
    let headers = handshake_with(Some(&cookie), None);
    let expected_id = match canonical_user_id("u2") {
        Ok(id) => id,
        Err(error) => panic!("a non-empty subject must resolve: {error:?}"),
    };

    assert_eq!(
        extract_user_from_request(&headers, &other),
        Ok((expected_id, "bob@example.com".to_string())),
        "the documented order is Bearer, then ?token=, then the cookie"
    );
}

#[test]
fn a_bad_query_token_falls_back_to_a_valid_cookie() {
    let cookie = format!("gb-access-token={}", token(claims()));
    let headers = handshake_with(Some(&cookie), None);

    assert_eq!(
        extract_user_from_request(&headers, "not-a-jwt"),
        Ok(expected_identity()),
        "a later source may verify when the earlier one does not"
    );
}

#[test]
fn a_bearer_header_wins_over_a_foreign_cookie() {
    let valid = token(claims());
    let headers = handshake_with(
        Some("gb-access-token=forged-cookie"),
        Some(&format!("Bearer {valid}")),
    );

    assert_eq!(
        extract_user_from_request(&headers, ""),
        Ok(expected_identity())
    );
}

#[test]
fn a_ws_handshake_without_credentials_is_refused() {
    let headers = HeaderMap::new();
    assert_eq!(
        extract_user_from_request(&headers, ""),
        Err(JwtVerifyError::Malformed),
        "no credential must never create a socket identity"
    );
}

#[test]
fn a_forged_cookie_and_query_are_both_refused() {
    let forged = sign_with(claims(), "attacker-controlled-secret");
    let cookie = format!("gb-access-token={forged}");
    let headers = handshake_with(Some(&cookie), None);

    assert_eq!(
        extract_user_from_request(&headers, &forged),
        Err(JwtVerifyError::InvalidSignature),
        "reading the cookie must not weaken signature verification"
    );
}
