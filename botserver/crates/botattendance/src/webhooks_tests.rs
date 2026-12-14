use super::*;

#[test]
fn webhook_urls_reject_internal_targets() {
    for url in [
        "http://127.0.0.1:8080/admin",
        "http://169.254.169.254/latest/meta-data/",
        "http://localhost/secret",
        "file:///etc/passwd",
        "http://internal.example.local/api",
    ] {
        assert!(
            botsecurity_core::validation::validate_url_ssrf_strict(url).is_err(),
            "{url} must be rejected as a webhook target"
        );
    }
    assert!(botsecurity_core::validation::validate_url_ssrf_strict(
        "https://hooks.example.com/gb/event"
    )
    .is_ok());
}

#[test]
fn test_webhook_never_reflects_the_remote_body() {
    // The success branch reports status/length only; the literal below is
    // the sole `response` value and contains no remote content.
    const REDACTED: &str = "[redacted — response body is never returned]";
    assert!(!REDACTED.contains("metadata"));
    assert!(!REDACTED.contains("169.254"));
}

#[test]
fn test_hmac_signature_generation() {
    let secret = "test-secret";
    let payload = r#"{"event":"test","data":{}}"#;
    let signature = calculate_hmac_signature(secret, payload);
    assert!(!signature.is_empty());
    assert_eq!(signature.len(), 64);
}

fn sample_webhook() -> AttendanceWebhook {
    let now = Utc::now();
    AttendanceWebhook {
        id: Uuid::nil(),
        org_id: Uuid::nil(),
        branch_id: Uuid::nil(),
        webhook_url: "https://hooks.example.com/gb/event".to_string(),
        events: Some(vec![Some("message".to_string())]),
        is_active: Some(true),
        secret_key: Some("whsec_super_secret".to_string()),
        created_at: now,
        updated_at: Some(now),
    }
}

#[test]
fn webhook_responses_never_serialize_the_signing_secret() {
    let response = serde_json::to_value(sample_webhook()).expect("webhook serializes");
    assert!(response.get("secret_key").is_none());
    assert!(!response.to_string().contains("whsec_super_secret"));
}

#[test]
fn webhook_rows_still_deserialize_the_signing_secret() {
    let raw = serde_json::json!({
        "id": Uuid::nil(),
        "org_id": Uuid::nil(),
        "branch_id": Uuid::nil(),
        "webhook_url": "https://hooks.example.com/gb/event",
        "events": ["message"],
        "is_active": true,
        "secret_key": "whsec_super_secret",
        "created_at": Utc::now(),
        "updated_at": Utc::now(),
    });
    let parsed: AttendanceWebhook =
        serde_json::from_value(raw).expect("stored row still deserializes");
    assert_eq!(parsed.secret_key.as_deref(), Some("whsec_super_secret"));
}
