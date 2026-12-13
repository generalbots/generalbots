use super::*;

use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use hmac::{Hmac, Mac};

const HS256_HEADER: &str = r#"{"alg":"HS256","typ":"JWT"}"#;
const NONE_HEADER: &str = r#"{"alg":"none","typ":"JWT"}"#;
const FOREIGN_SECRET: &str = "a-key-the-server-never-issued-0000000000000000";

fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn sign(signing_input: &str, secret: &str) -> String {
    let mut mac = match Hmac::<Sha256>::new_from_slice(secret.as_bytes()) {
        Ok(mac) => mac,
        Err(_) => return String::new(),
    };
    mac.update(signing_input.as_bytes());
    b64(&mac.finalize().into_bytes())
}

fn token(header: &str, payload: &str, secret: &str) -> String {
    let signing_input = format!("{}.{}", b64(header.as_bytes()), b64(payload.as_bytes()));
    format!("{signing_input}.{}", sign(&signing_input, secret))
}

fn server_secret() -> String {
    botsecurity_core::verified_jwt::resolve_saas_jwt_secret()
        .expect("saas jwt secret resolves in tests")
}

fn header_with_token(token: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    let value = format!("Bearer {token}");
    headers.insert(
        "authorization",
        axum::http::HeaderValue::from_str(&value).expect("token is a valid header value"),
    );
    headers
}

fn claims_payload(role: &str) -> String {
    format!(
        r#"{{"sub":"00000000-0000-0000-0000-000000000001","org_id":"00000000-0000-0000-0000-000000000002","roles":["{role}"],"exp":{}}}"#,
        chrono::Utc::now().timestamp() + 3600
    )
}

#[test]
fn signed_admin_token_grants_admin_and_exposes_verified_claims() {
    let token = token(HS256_HEADER, &claims_payload("admin"), &server_secret());
    let headers = header_with_token(&token);
    let claims = verified_admin(&headers).expect("genuine admin token is accepted");
    assert!(claims
        .roles
        .iter()
        .any(|role| role.eq_ignore_ascii_case("admin")));
    assert_eq!(
        claims.org_id,
        Some(Uuid::parse_str("00000000-0000-0000-0000-000000000002").expect("valid uuid"))
    );
    assert_eq!(
        verified_user_id(&claims).expect("uuid subject"),
        Uuid::parse_str("00000000-0000-0000-0000-000000000001").expect("valid uuid")
    );
}

#[test]
fn unsigned_admin_payload_is_rejected() {
    // The pre-fix decoder accepted exactly this shape: any payload, with a
    // placeholder signature and no real signature at all.
    let token = format!(
        "{}.{}.c2ln",
        b64(NONE_HEADER.as_bytes()),
        b64(claims_payload("admin").as_bytes())
    );
    let headers = header_with_token(&token);
    let error = verified_admin(&headers).expect_err("alg:none admin token is refused");
    assert_eq!(error.0, StatusCode::UNAUTHORIZED);
}

#[test]
fn foreign_signed_admin_payload_is_rejected() {
    let token = token(HS256_HEADER, &claims_payload("admin"), FOREIGN_SECRET);
    let headers = header_with_token(&token);
    let error = verified_admin(&headers).expect_err("foreign-key admin token is refused");
    assert_eq!(error.0, StatusCode::UNAUTHORIZED);
}

#[test]
fn tampered_admin_payload_is_rejected() {
    let payload = claims_payload("admin");
    let signing_input = format!(
        "{}.{}",
        b64(HS256_HEADER.as_bytes()),
        b64(payload.as_bytes())
    );
    let signature = sign(&signing_input, &server_secret());
    // Caller rewrites the signed payload but keeps the old signature.
    let tampered = payload.replace(r#""roles":["admin"]"#, r#""roles":["user"]"#);
    assert_ne!(tampered, payload);
    let token = format!(
        "{}.{}.{signature}",
        b64(HS256_HEADER.as_bytes()),
        b64(tampered.as_bytes())
    );
    let headers = header_with_token(&token);
    let error = verified_admin(&headers).expect_err("tampered payload is refused");
    assert_eq!(error.0, StatusCode::UNAUTHORIZED);
}

#[test]
fn signed_non_admin_token_cannot_gain_admin() {
    let token = token(HS256_HEADER, &claims_payload("user"), &server_secret());
    let headers = header_with_token(&token);
    let error = verified_admin(&headers).expect_err("verified non-admin is refused");
    assert_eq!(error.0, StatusCode::FORBIDDEN);
}

#[test]
fn missing_token_is_rejected() {
    let error = verified_admin(&HeaderMap::new()).expect_err("missing token is refused");
    assert_eq!(error.0, StatusCode::UNAUTHORIZED);
}

#[test]
fn hash_is_stable_hex() {
    assert_eq!(sha256_hex("abc").len(), 64);
    assert_eq!(sha256_hex("abc"), sha256_hex("abc"));
    assert_ne!(sha256_hex("abc"), sha256_hex("abd"));
}

include!("api_scope_tests.rs");