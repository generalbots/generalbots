use super::*;

#[test]
fn login_base_url_prefers_configured_origin_and_rejects_unsafe_hosts() {
    let mut headers = HeaderMap::new();
    if let Ok(value) = header::HeaderValue::from_str("app.example.test") {
        headers.insert(header::HOST, value);
    }
    assert_eq!(login_base_url(&headers), "https://app.example.test");
    let mut unsafe_headers = HeaderMap::new();
    if let Ok(value) = header::HeaderValue::from_str("evil.com/path") {
        unsafe_headers.insert(header::HOST, value);
    }
    assert_eq!(login_base_url(&unsafe_headers), "http://localhost:5000");
}

#[test]
fn request_status_payload_never_contains_a_plaintext_code() {
    let row = device_pairing::PairingRequestRow {
        id: Uuid::nil(),
        user_id: Uuid::nil(),
        kind: "free-ai".to_string(),
        status: "approved".to_string(),
        source: "owner".to_string(),
        device_name: "Laptop".to_string(),
        device_platform: "linux".to_string(),
        user_agent: String::new(),
        ip_address: String::new(),
        approver_user_agent: None,
        approver_ip: None,
        expires_at: chrono::Utc::now() + chrono::Duration::minutes(5),
        created_at: chrono::Utc::now(),
        approved_at: Some(chrono::Utc::now()),
        denied_at: None,
        cancelled_at: None,
        claimed_at: None,
    };
    let payload = request_status_payload(&row, "https://app.example.test");
    assert!(payload.get("code").is_none());
    assert!(payload.get("qr_svg").is_none());
    assert_eq!(payload.get("status").and_then(Value::as_str), Some("approved"));
}
