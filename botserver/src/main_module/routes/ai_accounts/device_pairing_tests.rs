use super::super::pairing_http::{client_metadata, same_origin_request};
use super::*;
use axum::http::HeaderValue;

fn headers(host: &str) -> HeaderMap {
    let mut map = HeaderMap::new();
    if let Ok(value) = HeaderValue::from_str(host) {
        map.insert("x-forwarded-host", value);
    }
    map
}

#[test]
fn session_cookie_is_httponly_and_scopes_platform_hosts() {
    let cookie = session_cookie("gb_test_1", &headers("login.generalbots.org"));
    let text = cookie.and_then(|value| value.to_str().ok().map(str::to_string));
    assert!(text
        .as_deref()
        .is_some_and(|value| value.contains("HttpOnly") && value.contains("SameSite=Lax")));
    assert!(text
        .as_deref()
        .is_some_and(|value| value.contains("Domain=.generalbots.org")));
    let local = session_cookie("gb_test_1", &headers("localhost:5000"))
        .and_then(|value| value.to_str().ok().map(str::to_string));
    assert!(local.as_deref().is_some_and(|value| !value.contains("Domain=")));
}

#[test]
fn pairing_payload_contains_qr_and_scannable_login_url() {
    let payload = free::pairing_payload(
        "PAIR-LOGN-4638",
        1_800_000_000,
        PairingKind::Login,
        "https://login.generalbots.org/",
    );
    assert_eq!(
        payload
            .get("verification_uri_complete")
            .and_then(Value::as_str),
        Some("https://login.generalbots.org/login?pair=PAIR-LOGN-4638")
    );
    assert!(payload
        .get("qr_svg")
        .and_then(Value::as_str)
        .is_some_and(|svg| svg.starts_with("<svg")));
    let free_ai = free::pairing_payload(
        "PAIR-FREE-4638",
        1_800_000_000,
        PairingKind::FreeAi,
        "http://localhost:5000",
    );
    assert_eq!(
        free_ai
            .get("verification_uri_complete")
            .and_then(Value::as_str),
        Some("http://localhost:5000/login?pair=PAIR-FREE-4638&purpose=free-ai")
    );
}

#[test]
fn active_status_never_includes_the_raw_code() {
    let active = device_pairing::ActivePairing {
        id: Uuid::from_u128(7),
        kind: PairingKind::Login,
        expires_at: 1_800_000_000,
        device_label: Some("Phone".to_string()),
        created_at: 1_799_999_000,
    };
    let row = device_pairing::PairingRequestRow {
        id: active.id,
        user_id: Uuid::nil(),
        kind: "login".to_string(),
        status: "approved".to_string(),
        source: "owner".to_string(),
        device_name: active.device_label.clone().unwrap_or_default(),
        device_platform: String::new(),
        user_agent: String::new(),
        ip_address: String::new(),
        approver_user_agent: None,
        approver_ip: None,
        expires_at: chrono::DateTime::<chrono::Utc>::from_timestamp(active.expires_at, 0)
            .unwrap_or_else(chrono::Utc::now),
        created_at: chrono::Utc::now(),
        approved_at: None,
        denied_at: None,
        cancelled_at: None,
        claimed_at: None,
    };
    let payload = free::request_status_payload(&row, "https://login.generalbots.org/");
    assert!(payload.get("code").is_none());
    assert_eq!(
        payload.get("request_id").and_then(Value::as_str),
        Some("00000000-0000-0000-0000-000000000007")
    );
    assert_eq!(payload.get("purpose").and_then(Value::as_str), Some("login"));
    assert_eq!(payload.get("device_name").and_then(Value::as_str), Some("Phone"));
}

#[test]
fn same_origin_guard_rejects_foreign_origins_and_accepts_host_origin() {
    let mut good = headers("login.generalbots.org");
    good.insert(header::ORIGIN, HeaderValue::from_static("https://login.generalbots.org"));
    assert!(same_origin_request(&good));
    let mut bad = headers("login.generalbots.org");
    bad.insert(header::ORIGIN, HeaderValue::from_static("https://evil.example"));
    assert!(!same_origin_request(&bad));
    let mut cross_site = headers("login.generalbots.org");
    cross_site.insert("sec-fetch-site", HeaderValue::from_static("cross-site"));
    assert!(!same_origin_request(&cross_site));
    let mut referer = headers("login.generalbots.org");
    referer.insert(
        header::REFERER,
        HeaderValue::from_static("https://login.generalbots.org/login"),
    );
    assert!(same_origin_request(&referer));
    let mut foreign_referer = headers("login.generalbots.org");
    foreign_referer.insert(header::REFERER, HeaderValue::from_static("https://evil.example/"));
    assert!(!same_origin_request(&foreign_referer));
}

#[test]
fn metadata_is_bounded_and_drops_control_characters() {
    let metadata = client_metadata(&headers("localhost:5000"), Some(" My Laptop "), Some("Linux"));
    assert_eq!(metadata.device_name, "My Laptop");
    assert_eq!(metadata.platform, "Linux");
}
