//! #3239 — the editor can actually write the five `attendant-*` switches.
//!
//! These tests sit on the layer the bug was in: the route accepted no write, so
//! a switch an operator changed could never reach `bot_configuration` and the
//! runtime kept reading the imported value.

use super::{refused, switches_json};
use crate::llm_assist_config::{parse_updates, save_switches, SwitchWriteError, SWITCH_FIELDS};
use crate::llm_assist_types::LlmAssistConfig;
use axum::http::StatusCode;
use std::collections::HashMap;
use std::sync::Arc;

fn updates(body: serde_json::Value) -> Result<Vec<(String, String)>, SwitchWriteError> {
    parse_updates(&body).map(|updates| {
        updates
            .into_iter()
            .map(|update| {
                (
                    update.key.to_string(),
                    if update.enabled { "true" } else { "false" }.to_string(),
                )
            })
            .collect()
    })
}

#[test]
fn a_saved_switch_is_the_switch_the_runtime_reads() {
    // Write side: the editor sends `smart_replies_enabled: true`.
    let rows = updates(serde_json::json!({ "smart_replies_enabled": true })).expect("accepted");
    // What `upsert_switches` would store in `bot_configuration`.
    let store: HashMap<String, String> = rows.into_iter().collect();
    // Read side: the runtime's own reader.
    let switches = LlmAssistConfig::from_lookup(|key| store.get(key).cloned());

    assert!(switches.smart_replies_enabled);
    assert_eq!(
        store.get("attendant-smart-replies").map(String::as_str),
        Some("true"),
        "the editor must write the settings key the runtime reads"
    );
}

#[test]
fn every_switch_the_get_answers_is_writable() {
    let body: serde_json::Map<String, serde_json::Value> = SWITCH_FIELDS
        .into_iter()
        .map(|(field, _)| (field.to_string(), serde_json::Value::from(true)))
        .collect();
    let rows = updates(serde_json::Value::Object(body)).expect("all five accepted");
    assert_eq!(rows.len(), 5);

    let read = switches_json(&LlmAssistConfig {
        tips_enabled: true,
        polish_enabled: true,
        smart_replies_enabled: true,
        auto_summary_enabled: true,
        sentiment_enabled: true,
    });
    for (field, _) in SWITCH_FIELDS {
        assert_eq!(
            read.get(field),
            Some(&serde_json::Value::from(true)),
            "GET must answer the field PUT accepts ('{field}')"
        );
    }
}

#[test]
fn a_value_the_runtime_would_not_read_is_a_422_with_its_field() {
    let error = updates(serde_json::json!({ "tips_enabled": "maybe" })).expect_err("refused");
    assert_eq!(error, SwitchWriteError::NotBoolean("tips_enabled".into()));

    let (status, body) = refused(&error);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body.0["error"], serde_json::json!("not_a_boolean"));
    assert_eq!(body.0["field"], serde_json::json!("tips_enabled"));
}

#[test]
fn an_identity_key_is_not_a_switch() {
    let error = updates(serde_json::json!({ "bot-name": "Attendance XRM Bot" })).expect_err("refused");
    let (status, body) = refused(&error);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body.0["error"], serde_json::json!("unknown_field"));
    assert_eq!(body.0["field"], serde_json::json!("bot-name"));
}

#[test]
fn an_empty_body_is_refused_instead_of_silently_saving_nothing() {
    assert_eq!(
        updates(serde_json::json!({})).expect_err("refused"),
        SwitchWriteError::NoFields
    );
    let (status, body) = refused(&SwitchWriteError::NoFields);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body.0["error"], serde_json::json!("no_fields"));
    assert!(body.0.get("field").is_none());
}

#[test]
fn an_unknown_bot_is_a_404_not_a_tenant_wide_write() {
    let (status, body) = refused(&SwitchWriteError::BotNotFound("nobody".into()));
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body.0["error"], serde_json::json!("bot_not_found"));
}

#[test]
fn a_database_refusal_does_not_leak_its_message() {
    let error = SwitchWriteError::Store("upsert 'attendant-llm-tips': permission denied".into());
    let (status, body) = refused(&error);
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body.0["error"], serde_json::json!("store_error"));
    assert!(!body.0.to_string().contains("permission denied"));
}

/// The route the editor calls is the route this acceptance path is wired to: a
/// write without a reachable store fails instead of reporting success, so the
/// editor never shows "Saved" for a value the runtime cannot read.
#[tokio::test]
async fn a_write_without_a_store_fails_instead_of_reporting_success() {
    use diesel::r2d2::{ConnectionManager, Pool};

    let manager = ConnectionManager::<diesel::PgConnection>::new(
        "postgres://attendant:attendant@127.0.0.1:9/attendant_switches_test",
    );
    let pool: crate::DbPool = Pool::builder()
        .max_size(1)
        .connection_timeout(std::time::Duration::from_millis(200))
        .build_unchecked(manager);
    let config = Arc::new(crate::AttendanceConfig {
        pool: Arc::new(pool),
        master_key: Vec::new(),
        get_default_bot: Arc::new(|_: &mut diesel::PgConnection| uuid::Uuid::nil()),
        llm_generate: Arc::new(|_: &str, _: &serde_json::Value, _: &str, _: &str| Ok(String::new())),
        process_content: Arc::new(|_: &str, raw: &str| raw.to_string()),
        config_get: Arc::new(|_: &uuid::Uuid, _: &str| String::new()),
        send_bot_response: None,
        broadcast_notification: None,
        save_message: None,
    });

    let sent = parse_updates(&serde_json::json!({ "tips_enabled": true })).expect("accepted");
    let refused_write = save_switches(&config, "any-bot", sent).await;
    assert!(
        matches!(&refused_write, Err(SwitchWriteError::Store(_))),
        "an unreachable settings store must not answer 200: {refused_write:?}"
    );
    let (status, body) = refused(&SwitchWriteError::Store(String::new()));
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body.0["error"], serde_json::json!("store_error"));
}
