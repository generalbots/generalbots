//! Rust port of scripts/tests/test_vault_import_credentials.py.

use crate::vault_import::{
    batches, build_payload, fixture_path, normalize_status, parse_jsonl, parse_jsonl_text, run_with,
    sanitize_item, ALLOWED_STATUSES,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

#[test]
fn fixture_parses_and_has_twenty_items() {
    let items = parse_jsonl(&fixture_path()).unwrap_or_default();
    assert_eq!(items.len(), 20);
    assert!(items.iter().all(|item| item
        .get("name")
        .and_then(Value::as_str)
        .map_or(false, |name| !name.is_empty())));
    let statuses: BTreeSet<String> = items
        .iter()
        .filter_map(|item| item.get("status").and_then(Value::as_str))
        .map(|text| text.to_string())
        .collect();
    assert_eq!(
        statuses,
        ["active", "archived", "expired"]
            .iter()
            .map(|text| (*text).to_string())
            .collect()
    );
}

#[test]
fn payload_contains_no_secret_fields() {
    let items = parse_jsonl(&fixture_path()).unwrap_or_default();
    let payload = build_payload(&items);
    assert_eq!(
        payload
            .get("items")
            .and_then(Value::as_array)
            .map(Vec::len),
        Some(20)
    );
    let serialized = serde_json::to_string(&payload).unwrap_or_default();
    for forbidden in ["password", "api_key", "secret", "secret_value"] {
        assert!(!serialized.contains(&format!("\"{forbidden}\"")));
    }
}

#[test]
fn payload_is_idempotent() {
    let items = parse_jsonl(&fixture_path()).unwrap_or_default();
    assert_eq!(build_payload(&items), build_payload(&items));
}

#[test]
fn status_mapping_matches_contract() {
    assert_eq!(normalize_status(&json!("Active")), "active");
    assert_eq!(normalize_status(&json!(" archived ")), "archived");
    assert_eq!(normalize_status(&json!("expired")), "expired");
    assert_eq!(normalize_status(&json!("deleted")), "active");
    assert_eq!(normalize_status(&Value::Null), "active");
}

#[test]
fn sanitize_strips_secret_fields_and_blank_names() {
    let row = json!({
        "name": "Example", "category": "llm", "status": "ARCHIVED",
        "password": "synthetic", "api_key": "synthetic",
        "secret": {"password": "synthetic"},
        "metadata": {"provider": "example"}
    });
    let clean = sanitize_item(&row).unwrap_or(Value::Null);
    assert_eq!(clean["status"], json!("archived"));
    assert!(clean.get("password").is_none());
    assert!(clean.get("api_key").is_none());
    assert!(clean.get("secret").is_none());
    assert_eq!(clean["metadata"], json!({"provider": "example"}));
    assert!(sanitize_item(&json!({"name": "  "})).is_none());
}

#[test]
fn nested_metadata_secrets_are_stripped() {
    let row = json!({
        "name": "Example",
        "metadata": {"provider": "example", "auth": {"password": "synthetic", "token": "synthetic"}}
    });
    let clean = sanitize_item(&row).unwrap_or(Value::Null);
    assert_eq!(
        clean["metadata"],
        json!({"provider": "example", "auth": {}})
    );
}

#[test]
fn dry_run_never_calls_the_endpoint() {
    let items = parse_jsonl(&fixture_path()).unwrap_or_default();
    let mut calls = 0usize;
    let mut post = |_endpoint: &str,
                    _payload: &Value,
                    _cookie: &str,
                    _csrf: &str,
                    _timeout: f64|
     -> Result<Map<String, Value>, String> {
        calls += 1;
        Ok(Map::new())
    };
    let result = run_with(
        &items,
        "http://127.0.0.1:1/never",
        "",
        "",
        100,
        false,
        30.0,
        &mut post,
    )
    .unwrap_or_default();
    assert_eq!(calls, 0);
    assert_eq!(result.get("applied"), Some(&json!(false)));
    assert_eq!(result.get("planned"), Some(&json!(20)));
}

#[test]
fn apply_sends_idempotent_batches() {
    let items = parse_jsonl(&fixture_path()).unwrap_or_default();
    let mut calls: Vec<Value> = Vec::new();
    let mut post = |_endpoint: &str,
                    payload: &Value,
                    _cookie: &str,
                    _csrf: &str,
                    _timeout: f64|
     -> Result<Map<String, Value>, String> {
        calls.push(payload.clone());
        let count = payload
            .get("items")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let mut result = Map::new();
        result.insert("inserted".into(), json!(count));
        result.insert("updated".into(), json!(0));
        result.insert("skipped".into(), json!(0));
        Ok(result)
    };
    let result = run_with(
        &items,
        "http://127.0.0.1:1/apply",
        "",
        "",
        7,
        true,
        30.0,
        &mut post,
    )
    .unwrap_or_default();
    assert_eq!(result.get("applied"), Some(&json!(true)));
    assert_eq!(result.get("inserted"), Some(&json!(20)));
    let sizes: Vec<usize> = calls
        .iter()
        .map(|payload| {
            payload
                .get("items")
                .and_then(Value::as_array)
                .map_or(0, Vec::len)
        })
        .collect();
    assert_eq!(sizes, vec![7, 7, 6]);
    let statuses_ok = calls.iter().all(|payload| {
        payload
            .get("items")
            .and_then(Value::as_array)
            .map(|items| {
                items.iter().all(|item| {
                    let status = item.get("status").and_then(Value::as_str).unwrap_or("active");
                    ALLOWED_STATUSES.contains(&status)
                })
            })
            .unwrap_or(false)
    });
    assert!(statuses_ok);
}

#[test]
fn invalid_json_line_is_reported() {
    assert!(parse_jsonl_text("{\"name\": \"Example\"}\nnot-json\n").is_err());
}

#[test]
fn batches_reject_invalid_size() {
    assert!(batches(&[json!({"name": "Example"})], 0).is_err());
}
