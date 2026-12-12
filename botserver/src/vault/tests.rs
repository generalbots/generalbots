//! Pure unit tests for the Vault metadata contract (#3321).

use serde_json::json;
use uuid::Uuid;

use super::models::{
    normalize_metadata, normalize_optional, normalize_tags, valid_category, valid_share_role,
    valid_status, vault_path_for, SecretFields,
};

#[test]
fn credential_path_is_stable() {
    let id = Uuid::from_u128(0x1111_1111_2222_3333_4444_5555_5555_5555);
    assert_eq!(
        vault_path_for(id),
        "gbo/credentials/11111111-2222-3333-4444-555555555555"
    );
}

#[test]
fn categories_and_statuses_are_allowlisted() {
    for category in ["app", "infra", "llm", "other"] {
        assert!(valid_category(category), "{category} should be allowed");
    }
    assert!(!valid_category("secret"));
    for status in ["active", "archived", "expired"] {
        assert!(valid_status(status), "{status} should be allowed");
    }
    assert!(!valid_status("deleted"));
    assert!(valid_share_role("viewer"));
    assert!(valid_share_role("revealer"));
    assert!(!valid_share_role("owner"));
}

#[test]
fn empty_secret_fields_are_omitted() {
    let empty = SecretFields {
        username: Some("  ".into()),
        password: None,
        notes: None,
        api_key: None,
    };
    assert!(empty.to_fields().is_none());

    let filled = SecretFields {
        username: Some("User One".into()),
        password: Some("synthetic-password".into()),
        notes: Some("".into()),
        api_key: Some("synthetic-key".into()),
    };
    let fields = filled.to_fields().unwrap_or_default();
    assert!(!fields.is_empty(), "filled fields should not be empty");
    assert_eq!(fields.get("username").map(String::as_str), Some("User One"));
    assert_eq!(fields.get("api_key").map(String::as_str), Some("synthetic-key"));
    assert!(!fields.contains_key("notes"));
}

#[test]
fn metadata_and_tags_are_normalized() {
    assert_eq!(
        normalize_metadata(Some(json!({"provider": "example"}))),
        json!({"provider": "example"})
    );
    assert_eq!(normalize_metadata(Some(json!("not-an-object"))), json!({}));
    assert_eq!(
        normalize_metadata(Some(json!({
            "provider": "example",
            "password": "synthetic",
            "nested": { "api_key": "synthetic", "models": ["one"] }
        }))),
        json!({ "provider": "example", "nested": { "models": ["one"] } })
    );
    assert!(normalize_tags(None).is_empty());
    assert_eq!(
        normalize_tags(Some(vec![" one ".into(), "".into(), "two".into()])),
        vec![Some("one".to_string()), Some("two".to_string())]
    );
    assert_eq!(normalize_optional(Some(" x ".to_string())), Some("x".to_string()));
    assert_eq!(normalize_optional(Some(" ".into())), None);
}
