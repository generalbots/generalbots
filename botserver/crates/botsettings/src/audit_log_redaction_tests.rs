use super::{redact_details, MAX_DETAILS_LEN};

#[test]
fn webhook_url_keeps_the_host_and_drops_the_delivery_secret() {
    let details = "registered webhook for https://hooks.example.com/services/T000/B000/SUPERSECRET";
    let redacted = redact_details(details);
    assert!(
        redacted.contains("https://hooks.example.com/[redacted]"),
        "{redacted}"
    );
    assert!(!redacted.contains("SUPERSECRET"), "{redacted}");
    assert!(!redacted.contains("/services/"), "{redacted}");
}

#[test]
fn callback_url_drops_query_and_fragment_tokens() {
    let redacted = redact_details(
        "oauth callback https://id.example.com/cb?code=abc123&state=deadbeef#access_token=xyz",
    );
    assert!(
        redacted.contains("https://id.example.com/[redacted]"),
        "{redacted}"
    );
    for secret in ["abc123", "deadbeef", "access_token", "xyz"] {
        assert!(
            !redacted.contains(secret),
            "{secret} survived in {redacted}"
        );
    }
}

#[test]
fn credential_assignments_are_redacted_with_their_key_kept() {
    let details = "rotate token=ghp_123456789 password: hunter2 api_key=\"sk-live-999\"";
    let redacted = redact_details(details);
    assert!(redacted.contains("token=[redacted]"), "{redacted}");
    assert!(redacted.contains("password: [redacted]"), "{redacted}");
    assert!(redacted.contains("api_key=\"[redacted]\""), "{redacted}");
    for secret in ["ghp_123456789", "hunter2", "sk-live-999"] {
        assert!(
            !redacted.contains(secret),
            "{secret} survived in {redacted}"
        );
    }
}

#[test]
fn a_jwt_and_a_bare_api_key_are_redacted_without_a_label() {
    let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U";
    let key = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4";
    let redacted = redact_details(&format!("linked account {jwt} with key {key}"));
    assert!(!redacted.contains(jwt), "{redacted}");
    assert!(!redacted.contains(key), "{redacted}");
}

#[test]
fn short_well_known_tokens_are_redacted_without_a_label() {
    for token in [
        "AKIAIOSFODNN7EXAMPLE",
        "sk-live1234567890",
        "gb_session_token",
    ] {
        let redacted = redact_details(&format!("linked {token} to the account"));
        assert!(!redacted.contains(token), "{token} survived in {redacted}");
    }
}

#[test]
fn actor_and_target_uuids_stay_traceable() {
    let role = "7f3c1a2b-4c5d-4e6f-8a9b-0c1d2e3f4a5b";
    let user = "00000000-0000-0000-0000-000000000002";
    let details = format!("Assigned role {role} to user {user}");
    assert_eq!(redact_details(&details), details);
}

#[test]
fn ordinary_audit_prose_is_preserved() {
    let details = "Created role 'analyst' for user 7f3c and assigned 2 scopes";
    assert_eq!(redact_details(details), details);
    assert_eq!(redact_details("Deactivated role"), "Deactivated role");
}

#[test]
fn a_keyword_is_not_redacted_when_it_is_not_an_assignment() {
    let details = "the api_key setting was reviewed; no secret value is stored here";
    let redacted = redact_details(details);
    assert!(
        redacted.contains("api_key setting was reviewed"),
        "{redacted}"
    );
}

#[test]
fn details_are_capped_and_control_characters_are_removed() {
    let long = "x".repeat(MAX_DETAILS_LEN * 2);
    let redacted = redact_details(&format!("note\nlong\u{0}{long}"));
    assert!(
        redacted.chars().count() <= MAX_DETAILS_LEN,
        "{}",
        redacted.len()
    );
    assert!(!redacted.contains('\n'));
    assert!(!redacted.contains('\u{0}'));
}

#[test]
fn redaction_is_idempotent() {
    let once = redact_details("token=secret123 https://hooks.example.com/services/T/B/X");
    let twice = redact_details(&once);
    assert_eq!(once, twice);
}
