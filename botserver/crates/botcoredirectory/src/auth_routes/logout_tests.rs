use super::super::{SessionUserData, SESSION_CACHE};
use super::{
    logout_response, presented_tokens, redact_session_token, revoke_presented_tokens,
    session_lookup_log_message,
};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use log::{LevelFilter, Log, Metadata, Record};
use std::sync::{Mutex, OnceLock};

// Distinctive token: its fragments contain non-hex letters so they cannot
// coincide with the fingerprint's hex digits (no flaky matches).
const RAW: &str = "sess_supersecret_9f8e7d6c5b4a3210_verification_token_ZZZ";

#[test]
fn redacted_session_token_never_contains_raw_secret() {
    let redacted = redact_session_token(RAW);
    assert!(!redacted.contains(RAW), "raw token leaked: {redacted}");
    assert!(!redacted.contains("supersecret"), "fragment leaked: {redacted}");
    assert!(redacted.starts_with("redacted:"), "marker missing: {redacted}");
}

// Capturing logger proves the real `info!` output carries no token material.
static CAPTURED: Mutex<Vec<String>> = Mutex::new(Vec::new());
struct CaptureLogger;
impl Log for CaptureLogger {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }
    fn log(&self, record: &Record<'_>) {
        if let Ok(mut captured) = CAPTURED.lock() {
            captured.push(record.args().to_string());
        }
    }
    fn flush(&self) {}
}
static LOGGER: CaptureLogger = CaptureLogger;
static INSTALLED: OnceLock<bool> = OnceLock::new();

#[test]
fn captured_info_log_has_no_token_material() {
    let using_capture = *INSTALLED.get_or_init(|| log::set_logger(&LOGGER).is_ok());
    log::set_max_level(LevelFilter::Trace);
    if let Ok(mut captured) = CAPTURED.lock() {
        captured.clear();
    }
    log::info!("{}", session_lookup_log_message(RAW)); // get_current_user's call
    let snapshot = match CAPTURED.lock() {
        Ok(captured) if using_capture => captured.join("\n"),
        // Another test owns the global logger: assert the exact payload
        // that was handed to info! instead of its unobservable output.
        _ => session_lookup_log_message(RAW),
    };
    assert!(snapshot.contains("looking up session token"), "missing entry: {snapshot}");
    for fragment in [RAW, &RAW[..20], "supersecret", "verification_token_ZZZ"] {
        assert!(!snapshot.contains(fragment), "token material leaked: {fragment:?}");
    }
    assert!(snapshot.contains("fingerprint=redacted:"), "no fingerprint: {snapshot}");
    assert!(snapshot.contains(&format!("len={}", RAW.len())), "no length: {snapshot}");
}

fn session() -> SessionUserData {
    SessionUserData {
        user_id: "11111111-1111-1111-1111-111111111111".to_string(),
        email: "logout-test@example.com".to_string(),
        username: "logout-test".to_string(),
        first_name: None,
        last_name: None,
        display_name: None,
        organization_id: None,
        roles: vec!["user".to_string()],
        bucket: None,
        created_at: chrono::Utc::now().timestamp(),
    }
}

fn platform_headers(extra: Option<(&str, &str)>) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        "x-forwarded-host",
        HeaderValue::from_static("pragmatismo.generalbots.org"),
    );
    if let Some((name, value)) = extra {
        headers.insert(
            axum::http::HeaderName::from_bytes(name.as_bytes()).expect("header name"),
            HeaderValue::from_str(value).expect("ascii header value"),
        );
    }
    headers
}

fn cookie_headers(token: &str) -> HeaderMap {
    platform_headers(Some((
        "cookie",
        &format!("theme=dark; gb-access-token={token}; lang=en"),
    )))
}

#[tokio::test]
async fn logout_response_carries_both_cookie_clearing_headers() {
    let response = logout_response(Ok(()), &platform_headers(None));
    assert_eq!(response.status(), StatusCode::OK);
    let cookies: Vec<String> = response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|value| value.to_str().expect("ascii").to_string())
        .collect();
    assert_eq!(cookies.len(), 4, "{cookies:?}");
    assert_eq!(
        cookies[0],
        "gb-access-token=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax"
    );
    assert_eq!(
        cookies[1],
        "gb-auth=; Path=/; Max-Age=0; SameSite=Lax; Secure"
    );
    assert_eq!(
        cookies[2],
        "gb-access-token=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax; Domain=.generalbots.org"
    );
    assert_eq!(
        cookies[3],
        "gb-auth=; Path=/; Max-Age=0; SameSite=Lax; Secure; Domain=.generalbots.org"
    );
}

#[tokio::test]
async fn logout_response_is_still_json_success() {
    let response = logout_response(Ok(()), &platform_headers(None));
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    let json: serde_json::Value = serde_json::from_slice(&body).expect("json body");
    assert_eq!(json["success"], true);
    assert_eq!(json["message"], "Logged out successfully");
}

#[tokio::test]
async fn clearing_headers_are_kept_even_when_revocation_fails() {
    let response = logout_response(
        Err((
            StatusCode::UNAUTHORIZED,
            axum::Json(super::super::ErrorResponse {
                error: "Invalid or expired token".to_string(),
                details: None,
            }),
        )),
        &platform_headers(None),
    );
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response.headers().get_all(header::SET_COOKIE).iter().count(),
        2
    );
}

#[test]
fn partial_revocation_reports_failure_and_still_expires_browser_cookies() {
    let response = logout_response(super::revocation_result(false), &platform_headers(None));
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let cookies = response.headers().get_all(header::SET_COOKIE);
    assert_eq!(cookies.iter().count(), 2);
    assert!(cookies.iter().all(|cookie| {
        cookie.to_str().is_ok_and(|text| text.contains("Max-Age=0"))
    }));
    assert!(super::revocation_result(true).is_ok());
}

#[test]
fn cookie_is_resolved_when_no_bearer_is_present() {
    let tokens = presented_tokens(&cookie_headers("cookie-token"));
    assert_eq!(tokens, vec!["cookie-token".to_string()]);
}

#[test]
fn split_cookies_are_revoked_once_and_ambiguous_identity_is_refused() {
    let mut headers = HeaderMap::new();
    headers.append(header::COOKIE, HeaderValue::from_static("unrelated=1"));
    headers.append(
        header::COOKIE,
        HeaderValue::from_static("gb-access-token=one"),
    );
    headers.append(
        header::COOKIE,
        HeaderValue::from_static("gb-access-token=one"),
    );
    assert_eq!(
        super::current_session_token(&headers).as_deref(),
        Some("one")
    );
    headers.append(
        header::COOKIE,
        HeaderValue::from_static("gb-access-token=two"),
    );
    assert!(super::current_session_token(&headers).is_none());
    assert_eq!(presented_tokens(&headers), vec!["one", "two"]);
    headers.append(
        header::AUTHORIZATION,
        HeaderValue::from_static("bearer two"),
    );
    assert_eq!(
        super::current_session_token(&headers).as_deref(),
        Some("two")
    );
    assert_eq!(presented_tokens(&headers), vec!["two", "one"]);
    headers.append(
        header::AUTHORIZATION,
        HeaderValue::from_static("Bearer three"),
    );
    assert!(super::current_session_token(&headers).is_none());
    assert_eq!(presented_tokens(&headers), vec!["two", "three", "one"]);
}

#[test]
fn bearer_stays_canonical_and_distinct_cookie_is_also_revoked() {
    let headers = platform_headers(Some((
        "authorization",
        "Bearer header-token",
    )));
    let mut headers = headers;
    headers.insert(
        header::COOKIE,
        HeaderValue::from_static("gb-access-token=cookie-token"),
    );
    assert_eq!(
        presented_tokens(&headers),
        vec!["header-token".to_string(), "cookie-token".to_string()]
    );
}

#[tokio::test]
async fn cookie_only_logout_removes_the_opaque_session() {
    let token = "sess_logout_cookie_only_removes_this";
    SESSION_CACHE.write().await.insert(token.to_string(), session());

    revoke_presented_tokens(&cookie_headers(token))
        .await
        .expect("logout accepts a cookie credential");

    assert!(
        !SESSION_CACHE.read().await.contains_key(token),
        "the cookie session must be gone after logout"
    );
}

#[tokio::test]
async fn bearer_only_logout_still_removes_the_session() {
    let token = "sess_logout_bearer_only_removes_this";
    SESSION_CACHE.write().await.insert(token.to_string(), session());
    let mut headers = platform_headers(None);
    headers.insert(
        header::AUTHORIZATION,
        HeaderValue::from_str(&format!("Bearer {token}")).expect("ascii bearer"),
    );

    revoke_presented_tokens(&headers)
        .await
        .expect("logout accepts a bearer credential");

    assert!(!SESSION_CACHE.read().await.contains_key(token));
}

#[tokio::test]
async fn logout_without_credentials_is_a_successful_no_op() {
    revoke_presented_tokens(&platform_headers(None))
        .await
        .expect("a token-less logout still clears the cookies");
}
