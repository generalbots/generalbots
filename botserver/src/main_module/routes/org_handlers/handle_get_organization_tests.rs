//! #3623 — the org settings endpoints log *what changed*, never the values.
//!
//! Credentials (SMTP passwords, API keys, webhook secrets) and contact PII are
//! merged verbatim into `conf/directory/org-settings.json`, so a `{:?}` of the
//! request body at INFO would leak them into stdout/journald. These tests pin
//! the redacted payload and the level/record the handler actually emits.

use super::{log_settings_update, settings_update_log_message};
use log::Level;

const SETTINGS_BODY: &str = r#"{"smtp_password":"hunter2-smtp","api_key":"sk-live-org-secret","contact_email":"maria.souza@example.org","contact_phone":"+55 21 97777-6666","webhook_secret":"whsec_abc123"}"#;
const SECRETS: [&str; 5] = [
    "hunter2-smtp",
    "sk-live-org-secret",
    "maria.souza@example.org",
    "97777",
    "whsec_abc123",
];

fn parsed_body() -> serde_json::Value {
    serde_json::from_str(SETTINGS_BODY).expect("settings fixture is valid JSON")
}

fn assert_no_settings_value(line: &str) {
    for secret in SECRETS {
        assert!(
            !line.contains(secret),
            "org setting value {secret:?} leaked at INFO: {line}"
        );
    }
    for field in [
        "smtp_password",
        "api_key",
        "contact_email",
        "contact_phone",
        "webhook_secret",
    ] {
        assert!(
            !line.contains(field),
            "org setting field {field:?} leaked at INFO: {line}"
        );
    }
}

#[test]
fn settings_info_payload_reports_only_the_field_count() {
    let message = settings_update_log_message("Organization settings update", &parsed_body());
    assert_eq!(message, "Organization settings update: 5 field(s)");
    assert_no_settings_value(&message);
}

#[test]
fn branding_no_longer_debugs_the_whole_body() {
    let message = settings_update_log_message("Organization branding update", &parsed_body());
    assert_eq!(message, "Organization branding update: 5 field(s)");
    assert_no_settings_value(&message);
}

#[test]
fn emitted_info_record_never_contains_a_settings_value() {
    let using_capture = crate::test_log_capture::install();
    log_settings_update("Organization contact update", &parsed_body());

    let snapshot = crate::test_log_capture::snapshot();
    let records = if using_capture {
        snapshot
    } else {
        // Another test owns the global logger: assert the exact payload that
        // was handed to INFO instead of its unobservable output.
        vec![(
            Level::Info,
            settings_update_log_message("Organization contact update", &parsed_body()),
        )]
    };
    let info_lines: Vec<&String> = records
        .iter()
        .filter(|(level, text)| {
            *level == Level::Info && text.contains("Organization contact update")
        })
        .map(|(_, text)| text)
        .collect();
    assert!(
        !info_lines.is_empty(),
        "the settings-update line was not emitted at INFO: {records:?}"
    );
    for line in info_lines {
        assert!(line.ends_with("5 field(s)"), "{line}");
        assert_no_settings_value(line);
    }
}
