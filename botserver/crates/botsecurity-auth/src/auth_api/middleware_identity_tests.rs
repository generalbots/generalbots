//! #3313 — one identity rule for the suite API.
//!
//! `Authorization: Bearer <token>` is canonical and the `gb-access-token`
//! cookie is the documented fallback (see `auth_api_utils::extraction`). These
//! tests pin both directions plus the absent-identity answer, at the layer the
//! middleware actually calls (`authenticate_with_extracted_data`), so a future
//! change to a single endpoint cannot re-open the "cookie-only is half
//! accepted" drift.
//!
//! The credential is a real HS256 SaaS/cloud JWT: `SaasJwtAuthProvider` is what
//! production registers for cloud tokens, and it needs no session store, so the
//! test holds without a database or the `directory` feature.

use super::auth_api_auth::authenticate_with_extracted_data;
use super::auth_api_utils::{ExtractedAuthData, ACCESS_TOKEN_COOKIE};
use super::config::AuthConfig;
use crate::auth_provider::AuthProviderRegistry;
use crate::saas_jwt_auth::SaasJwtAuthProvider;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use serde_json::json;
use std::sync::Arc;

const SECRET: &str = "issue-3313-identity-rule-secret";
const CALLER_ID: &str = "6ba7b810-9dad-11d1-80b4-00c04fd430c8";

fn config() -> AuthConfig {
    // `require_auth = true` is the default and the only mode the rule has to
    // answer 401 in; the desktop profile is covered in `middleware_tests`.
    AuthConfig::default()
}

async fn registry() -> AuthProviderRegistry {
    let registry = AuthProviderRegistry::new();
    registry
        .register(Arc::new(SaasJwtAuthProvider::new(SECRET)))
        .await;
    registry
}

fn signed_token(subject: &str, email: &str) -> String {
    signed_token_with_jti(subject, email, None)
}

fn signed_token_with_jti(subject: &str, email: &str, jti: Option<&str>) -> String {
    let mut claims = json!({
        "sub": subject,
        "email": email,
        "exp": chrono::Utc::now().timestamp() + 3600,
    });
    if let Some(jti) = jti {
        claims["jti"] = json!(jti);
    }
    jsonwebtoken::encode(
        &jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256),
        &claims,
        &jsonwebtoken::EncodingKey::from_secret(SECRET.as_bytes()),
    )
    .expect("test JWT encodes")
}

fn request_with_header(token: &str) -> axum::http::Request<axum::body::Body> {
    request_with_header_uri("/api/user/profile", token)
}

fn request_with_header_uri(
    uri: &str,
    token: &str,
) -> axum::http::Request<axum::body::Body> {
    axum::http::Request::builder()
        .uri(uri)
        .header(axum::http::header::AUTHORIZATION, format!("Bearer {token}"))
        .body(axum::body::Body::empty())
        .expect("request builds")
}

fn request_with_cookie(token: &str) -> axum::http::Request<axum::body::Body> {
    request_with_cookie_uri("/api/user/profile", token)
}

fn request_with_cookie_uri(uri: &str, token: &str) -> axum::http::Request<axum::body::Body> {
    axum::http::Request::builder()
        .uri(uri)
        .header(
            axum::http::header::COOKIE,
            format!("theme=dark; {ACCESS_TOKEN_COOKIE}={token}; lang=en"),
        )
        .body(axum::body::Body::empty())
        .expect("request builds")
}

#[tokio::test]
async fn the_authorization_header_identifies_the_caller() {
    let config = config();
    let registry = registry().await;
    let request = request_with_header(&signed_token(CALLER_ID, "header@example.com"));

    let user = authenticate_with_extracted_data(
        ExtractedAuthData::from_request(&request, &config),
        &config,
        &registry,
    )
    .await
    .expect("a signed bearer token identifies the caller");

    assert!(user.is_authenticated());
    assert_eq!(user.email.as_deref(), Some("header@example.com"));
}

/// Finding 1: with the `gb-access-token` cookie and NO header, the same
/// identity must be accepted. `/api/auth/me` already answered 200 for this
/// session while every other route answered 401.
#[tokio::test]
async fn the_gb_access_token_cookie_is_an_accepted_fallback() {
    let config = config();
    let registry = registry().await;
    let request = request_with_cookie(&signed_token(CALLER_ID, "cookie@example.com"));

    let extracted = ExtractedAuthData::from_request(&request, &config);
    assert!(
        extracted.bearer_token.is_none(),
        "the fixture must carry no Authorization header"
    );
    assert!(
        extracted.cookie_token.is_some(),
        "the fixture must carry the gb-access-token cookie"
    );

    let user = authenticate_with_extracted_data(extracted, &config, &registry)
        .await
        .expect("the cookie is an accepted fallback");

    assert!(user.is_authenticated());
    assert_eq!(user.email.as_deref(), Some("cookie@example.com"));
}

#[tokio::test]
async fn the_header_stays_canonical_when_both_transports_verify() {
    let config = config();
    let registry = registry().await;
    let header = signed_token(CALLER_ID, "header-wins@example.com");
    let cookie = signed_token("11111111-1111-1111-1111-111111111111", "cookie@example.com");

    let request = axum::http::Request::builder()
        .uri("/api/user/profile")
        .header(axum::http::header::AUTHORIZATION, format!("Bearer {header}"))
        .header(
            axum::http::header::COOKIE,
            format!("{ACCESS_TOKEN_COOKIE}={cookie}"),
        )
        .body(axum::body::Body::empty())
        .expect("request builds");

    let user = authenticate_with_extracted_data(
        ExtractedAuthData::from_request(&request, &config),
        &config,
        &registry,
    )
    .await
    .expect("the header identifies the caller");

    assert_eq!(
        user.email.as_deref(),
        Some("header-wins@example.com"),
        "the explicit credential must describe the caller, not the ambient cookie"
    );
}

/// A stale token left in `localStorage` must not lock out a browser that still
/// holds a valid cookie — the two-transport version of the same "looks signed
/// in here, 401 there" symptom.
#[tokio::test]
async fn an_unverifiable_header_falls_back_to_the_cookie() {
    let config = config();
    let registry = registry().await;
    let request = axum::http::Request::builder()
        .uri("/api/user/profile")
        .header(
            axum::http::header::AUTHORIZATION,
            "Bearer not.a.valid-token",
        )
        .header(
            axum::http::header::COOKIE,
            format!("{ACCESS_TOKEN_COOKIE}={}", signed_token(CALLER_ID, "cookie@example.com")),
        )
        .body(axum::body::Body::empty())
        .expect("request builds");

    let user = authenticate_with_extracted_data(
        ExtractedAuthData::from_request(&request, &config),
        &config,
        &registry,
    )
    .await
    .expect("the cookie still identifies the caller");

    assert_eq!(user.email.as_deref(), Some("cookie@example.com"));
}

/// No credential at all is still a 401, with the body every client already
/// parses (`IntoResponse for AuthError`): `{"error","message"}`.
#[tokio::test]
async fn an_absent_identity_is_a_401_with_the_documented_body() {
    let config = config();
    let registry = registry().await;
    let request = axum::http::Request::builder()
        .uri("/api/user/profile")
        .header(axum::http::header::COOKIE, "theme=dark; lang=en")
        .body(axum::body::Body::empty())
        .expect("request builds");

    let error = authenticate_with_extracted_data(
        ExtractedAuthData::from_request(&request, &config),
        &config,
        &registry,
    )
    .await
    .expect_err("a request with no credential must not be authenticated");

    let response = error.into_response();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let bytes = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .expect("the error body drains");
    let body: serde_json::Value = serde_json::from_slice(&bytes).expect("json error body");
    assert_eq!(
        body,
        json!({"error": "missing_token", "message": "Authentication token is required"})
    );
}

/// Mirrors what `POST /api/auth/logout` writes for a cloud JWT: the shared
/// blacklist entry (what every verifier consults) and the synchronous mirror.
async fn revoke_like_logout(jti: &str) {
    let exp = chrono::Utc::now().timestamp() + 3600;
    let entry = crate::jwt::revocation::revocation_entry(jti, exp, chrono::Utc::now());
    crate::jwt::revocation::global_blacklist()
        .insert(entry)
        .await
        .expect("the in-memory blacklist accepts the entry");
    crate::jwt::revocation::record_local_revocation(jti);
}

/// After `POST /api/auth/logout` puts the cookie JWT's `jti` on the shared
/// blacklist, the very same cookie must not authenticate a Drive call. This is
/// the regression the anonymous-but-files split brain exposed: the page showed
/// "Sign in" while `/api/files/list` still answered 200.
#[tokio::test]
async fn a_logged_out_cookie_jwt_is_rejected_on_the_files_route() {
    let config = config();
    let registry = registry().await;
    let jti = crate::jwt::revocation::generate_jti();
    let token = signed_token_with_jti(CALLER_ID, "cookie@example.com", Some(&jti));
    revoke_like_logout(&jti).await;
    let request = request_with_cookie_uri("/api/files/list", &token);

    let outcome = authenticate_with_extracted_data(
        ExtractedAuthData::from_request(&request, &config),
        &config,
        &registry,
    )
    .await;

    assert!(
        outcome.is_err(),
        "a revoked gb-access-token cookie must not pass the auth middleware"
    );
}

/// Bearer-only logout keeps working: the header transport is revoked the same
/// way, so a replayed Authorization header is rejected too.
#[tokio::test]
async fn a_logged_out_header_jwt_is_rejected_on_the_files_route() {
    let config = config();
    let registry = registry().await;
    let jti = crate::jwt::revocation::generate_jti();
    let token = signed_token_with_jti(CALLER_ID, "header@example.com", Some(&jti));
    revoke_like_logout(&jti).await;
    let request = request_with_header_uri("/api/files/list", &token);

    let outcome = authenticate_with_extracted_data(
        ExtractedAuthData::from_request(&request, &config),
        &config,
        &registry,
    )
    .await;

    assert!(
        outcome.is_err(),
        "a replayed bearer that logout revoked must not pass the auth middleware"
    );
}
