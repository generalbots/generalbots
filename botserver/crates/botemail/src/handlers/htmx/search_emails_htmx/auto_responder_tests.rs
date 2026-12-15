//! #3888 — the auto-responder persist path. The handler used to log the form
//! and answer success HTML without a database write. These tests pin the two
//! halves of the fix: the enabled reply is validated into the UPSERT inputs,
//! and only a row returned by the database is acknowledged as persisted.

use super::*;

fn form(fields: &[(&str, &str)]) -> std::collections::HashMap<String, String> {
    fields
        .iter()
        .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
        .collect()
}

fn enabled_reply() -> std::collections::HashMap<String, String> {
    form(&[
        ("enabled", "on"),
        ("start_date", "2026-01-05T09:00"),
        ("end_date", "2026-01-09T18:00"),
        ("subject", "Away"),
        ("body", "I am away until Monday."),
        ("internal_only", "on"),
    ])
}

#[test]
fn persist_binds_the_schedule_and_acknowledges_the_committed_row() {
    let form = enabled_reply();
    let input = parse_auto_responder(&form).expect("a complete enabled reply is valid");
    assert!(input.enabled, "the checkbox enables the reply");
    assert_eq!(input.subject, "Away");
    assert_eq!(input.body, "I am away until Monday.");
    assert!(input.internal_only);
    assert!(input.start_date.is_some() && input.end_date.is_some());
    assert!(AUTO_RESPONDER_UPSERT.contains("ON CONFLICT (user_id, bot_id, responder_type)"));
    assert!(AUTO_RESPONDER_UPSERT.contains("RETURNING is_active"));

    let (status, body) = acknowledge(Ok(Some(PersistedResponder {
        is_active: input.enabled,
        subject: input.subject.clone(),
        body_html: input.body.clone(),
        start_date: input.start_date,
        end_date: input.end_date,
        internal_only: input.internal_only,
    })));

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.0["success"], serde_json::json!(true));
    assert_eq!(body.0["persisted"], serde_json::json!(true));
    assert_eq!(body.0["responder"]["enabled"], serde_json::json!(true));
    assert_eq!(body.0["responder"]["subject"], serde_json::json!("Away"));
    assert_eq!(
        body.0["responder"]["internal_only"],
        serde_json::json!(true)
    );
    assert!(
        body.0["responder"]["start_date"].as_str().is_some(),
        "the acknowledged state carries the committed interval"
    );
}

#[test]
fn a_write_without_a_row_is_not_persisted() {
    let (status, body) = acknowledge(Ok(None));

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body.0["success"], serde_json::json!(false));
    assert_eq!(body.0["persisted"], serde_json::json!(false));
    assert_eq!(
        body.0["error_code"],
        serde_json::json!("auto-responder-not-persisted")
    );
}

#[test]
fn a_failed_write_is_not_persisted() {
    let (status, body) = acknowledge(Err("database unavailable".to_string()));

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body.0["success"], serde_json::json!(false));
    assert_eq!(body.0["persisted"], serde_json::json!(false));
    assert_eq!(
        body.0["error_code"],
        serde_json::json!("auto-responder-not-persisted")
    );
}

#[test]
fn enabled_reply_requires_both_schedule_ends() {
    let mut form = enabled_reply();
    assert!(form.remove("end_date").is_some());

    assert_eq!(
        parse_auto_responder(&form).err(),
        Some(AutoResponderError::InvalidDate)
    );
}

#[test]
fn enabled_reply_rejects_an_end_before_start() {
    let mut form = enabled_reply();
    assert!(form
        .insert("end_date".to_string(), "2026-01-04T09:00".to_string())
        .is_some());

    assert_eq!(
        parse_auto_responder(&form).err(),
        Some(AutoResponderError::EndBeforeStart)
    );
}

#[test]
fn enabled_reply_requires_a_message() {
    let mut form = enabled_reply();
    assert!(form.insert("body".to_string(), "   ".to_string()).is_some());

    assert_eq!(
        parse_auto_responder(&form).err(),
        Some(AutoResponderError::MissingBody)
    );
}

#[test]
fn a_disabled_reply_may_keep_an_expired_schedule() {
    let mut form = enabled_reply();
    assert!(form.remove("enabled").is_some());
    assert!(form
        .insert("start_date".to_string(), "2025-01-01T09:00".to_string())
        .is_some());
    assert!(form
        .insert("end_date".to_string(), "2025-01-02T09:00".to_string())
        .is_some());

    let input = parse_auto_responder(&form).expect("disabling never fails on dates");
    assert!(!input.enabled);

    let (status, body) = acknowledge(Ok(Some(PersistedResponder {
        is_active: input.enabled,
        subject: input.subject,
        body_html: input.body,
        start_date: input.start_date,
        end_date: input.end_date,
        internal_only: input.internal_only,
    })));
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.0["persisted"], serde_json::json!(true));
    assert_eq!(body.0["responder"]["enabled"], serde_json::json!(false));
}
