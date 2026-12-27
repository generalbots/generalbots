//! SendPulse catalog, connection normalization and rotation tests (#4795).

use serde_json::{json, Value};

use super::*;
use crate::providers::ProviderAdapter;

#[test]
fn catalog_exposes_all_five_verbs_with_risks_and_approval() {
    let adapter = SendPulseAdapter::default();
    assert_eq!(adapter.provider(), "sendpulse");
    assert_eq!(
        adapter.implemented_actions(),
        SENDPULSE_IMPLEMENTED_ACTIONS
    );
    assert_eq!(adapter.implemented_actions().len(), 5);
    let actions = adapter.safe_action_catalog();
    let names: Vec<&str> = actions.iter().map(|action| action.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "sendpulse.messages.list",
            "sendpulse.messages.get",
            "sendpulse.domains.list",
            "sendpulse.messages.send",
            "sendpulse.domains.delete",
        ]
    );
    let risks: Vec<(&str, &str, bool)> = actions
        .iter()
        .map(|action| {
            (
                action.name.as_str(),
                action.risk.as_str(),
                action.requires_approval,
            )
        })
        .collect();
    assert_eq!(
        risks,
        vec![
            ("sendpulse.messages.list", "low", false),
            ("sendpulse.messages.get", "low", false),
            ("sendpulse.domains.list", "low", false),
            ("sendpulse.messages.send", "medium", true),
            ("sendpulse.domains.delete", "high", true),
        ]
    );
}

#[test]
fn connection_lifecycle_normalizes_and_rotates_credentials() -> Result<(), String> {
    let mut secrets = serde_json::Map::new();
    let mut configuration = serde_json::Map::new();
    configuration.insert("client_id".to_string(), json!("synthetic-id"));
    configuration.insert("client_secret".to_string(), json!("synthetic-secret"));
    normalize_request_secrets("sendpulse", &mut secrets, &mut configuration)
        .map_err(|error| error.to_string())?;
    assert_eq!(
        secrets.get("client_id").and_then(Value::as_str),
        Some("synthetic-id")
    );
    assert_eq!(
        secrets.get("client_secret").and_then(Value::as_str),
        Some("synthetic-secret")
    );
    assert!(!configuration.contains_key("client_id"));
    assert!(!configuration.contains_key("client_secret"));

    let mut incomplete_secrets = serde_json::Map::new();
    let mut incomplete_configuration = serde_json::Map::new();
    incomplete_configuration.insert("client_id".to_string(), json!("only-id"));
    assert!(normalize_request_secrets(
        "sendpulse",
        &mut incomplete_secrets,
        &mut incomplete_configuration
    )
    .is_err());

    let existing: Value = json!({
        "client_id": "synthetic-id",
        "client_secret": "synthetic-old-secret"
    });
    let mut rotation = json!({"client_secret": "synthetic-new-secret"});
    merge_rotation("sendpulse", &mut rotation, &existing)
        .map_err(|error| error.to_string())?;
    assert_eq!(rotation["client_id"], json!("synthetic-id"));
    assert_eq!(rotation["client_secret"], json!("synthetic-new-secret"));

    let stored_envelope = Value::Object(secrets.clone());
    assert!(SendPulseCredentials::from_stored(
        &stored_envelope,
        &json!({"access_token": "must-not-live-in-configuration"})
    )
    .is_err());
    Ok(())
}
