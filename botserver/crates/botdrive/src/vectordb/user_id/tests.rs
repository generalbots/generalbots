//! Offline tests for the Drive vector DB: collection naming (#2819), scope
//! re-checks (#2820) and the chunk payload contract (#3204).
//!
//! Split out of `user_id.rs` to keep that file under the 450-line limit.

use super::*;

#[cfg(feature = "vectordb")]
use botqdrant::drive_vectordb::{chunk_is_authorized, VectorScope};
#[cfg(feature = "vectordb")]
use serde_json::{json, Map, Value};

#[test]
fn the_collection_name_scopes_bot_and_user() {
    let bot = Uuid::parse_str("11111111-1111-1111-1111-111111111111").expect("bot");
    let user = Uuid::parse_str("22222222-2222-2222-2222-222222222222").expect("user");
    let db = UserDriveVectorDB::new(user, bot, PathBuf::from("/tmp/vdb"));

    assert_eq!(db.collection_name(), format!("drive_{bot}_{user}"));
    assert_eq!(db.user_id(), user);
    assert_eq!(db.bot_id(), bot);
    assert_eq!(db.db_path(), std::path::Path::new("/tmp/vdb"));
}

#[test]
fn two_users_of_the_same_bot_get_distinct_collections() {
    let bot = Uuid::nil();
    let first = UserDriveVectorDB::new(Uuid::new_v4(), bot, PathBuf::from("/tmp/a"));
    let second = UserDriveVectorDB::new(Uuid::new_v4(), bot, PathBuf::from("/tmp/b"));
    assert_ne!(first.collection_name(), second.collection_name());
}

#[test]
fn the_same_user_on_two_bots_gets_distinct_collections() {
    let user = Uuid::new_v4();
    let first = UserDriveVectorDB::new(user, Uuid::new_v4(), PathBuf::from("/tmp/a"));
    let second = UserDriveVectorDB::new(user, Uuid::new_v4(), PathBuf::from("/tmp/b"));
    assert_ne!(first.collection_name(), second.collection_name());
}

#[test]
fn the_collection_name_uses_only_qdrant_safe_characters() {
    let db = UserDriveVectorDB::new(Uuid::new_v4(), Uuid::new_v4(), PathBuf::from("/tmp/v"));
    // Qdrant accepts alphanumerics, underscore and hyphen; the UUID hyphens
    // are part of the scoped name.
    assert!(db
        .collection_name()
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'));
}

#[cfg(feature = "vectordb")]
#[test]
fn a_revoked_document_chunk_is_no_longer_returned() {
    let scope = VectorScope::new(Uuid::from_u128(1), Uuid::from_u128(2));
    let mut payload = Map::new();
    scope.stamp(&mut payload);

    // Trusted source initially grants access to this path. The verifier is
    // `'static`, so it owns an Arc clone of the grant state.
    let granted = std::sync::Arc::new(std::sync::Mutex::new(true));
    let g = std::sync::Arc::clone(&granted);
    let verifier =
        move |_scope: &VectorScope, _path: &str, _bucket: &str| g.lock().is_ok_and(|v| *v);
    assert!(chunk_is_authorized(
        &scope,
        &payload,
        "docs/a.pdf",
        "bucket",
        Some(&verifier)
    ));

    // Permission revoked; the stale Qdrant payload is unchanged.
    if let Ok(mut g) = granted.lock() {
        *g = false;
    }
    assert!(!chunk_is_authorized(
        &scope,
        &payload,
        "docs/a.pdf",
        "bucket",
        Some(&verifier)
    ));
}

#[cfg(feature = "vectordb")]
#[test]
fn a_foreign_tenant_payload_is_rejected_even_with_a_verifier() {
    let owner = VectorScope::new(Uuid::from_u128(1), Uuid::from_u128(2));
    let attacker = VectorScope::new(Uuid::from_u128(3), Uuid::from_u128(4));
    let mut payload = Map::new();
    owner.stamp(&mut payload);
    let permissive = |_scope: &VectorScope, _path: &str, _bucket: &str| true;
    assert!(!chunk_is_authorized(
        &attacker,
        &payload,
        "docs/a.pdf",
        "bucket",
        Some(&permissive)
    ));
}

#[cfg(feature = "vectordb")]
fn query() -> FileSearchQuery {
    FileSearchQuery {
        query_text: "q".into(),
        bucket: Some("finance".into()),
        file_type: Some("pdf".into()),
        date_from: None,
        date_to: None,
        tags: vec!["hr".into()],
        limit: 10,
    }
}

#[cfg(feature = "vectordb")]
fn document() -> FileDocument {
    FileDocument {
        id: "f1".into(),
        file_path: "docs/a.pdf".into(),
        file_name: "a.pdf".into(),
        file_type: "pdf".into(),
        file_size: 1,
        bucket: "finance".into(),
        content_text: "x".into(),
        content_summary: None,
        mime_type: None,
        created_at: chrono::Utc::now(),
        modified_at: chrono::Utc::now(),
        indexed_at: chrono::Utc::now(),
        tags: vec!["hr".into()],
    }
}

/// The real search filter must be present, non-empty and combine the trusted
/// scope with every caller-supplied condition (#2819).
#[cfg(feature = "vectordb")]
#[test]
fn effective_filter_is_present_and_non_empty() {
    let scope = VectorScope::new(Uuid::from_u128(1), Uuid::from_u128(2));
    let filter = build_effective_filter(&scope, &query());
    let must = filter["must"].as_array().expect("must");
    assert_eq!(must.len(), 5, "{filter}");
    assert!(must.iter().any(|c| c["key"] == "scope_bot_id"));
    assert!(must.iter().any(|c| c["key"] == "scope_user_id"));
    assert!(must
        .iter()
        .any(|c| c["key"] == "bucket" && c["match"]["value"] == "finance"));
    assert!(must
        .iter()
        .any(|c| c["key"] == "file_type" && c["match"]["value"] == "pdf"));
    assert!(must
        .iter()
        .any(|c| c["key"] == "tags" && c["match"]["value"] == "hr"));
}

/// Simulate Qdrant's `must` evaluation: a foreign bucket/tag document cannot
/// satisfy the filter, so the query returns no results (#2819).
#[cfg(feature = "vectordb")]
#[test]
fn a_foreign_bucket_and_tag_yield_no_results() {
    let scope = VectorScope::new(Uuid::from_u128(1), Uuid::from_u128(2));
    let filter = build_effective_filter(&scope, &query());
    let mut payload = Map::new();
    scope.stamp(&mut payload);
    payload.insert("bucket".into(), Value::String("other".into()));
    payload.insert("file_type".into(), Value::String("png".into()));
    payload.insert("tags".into(), json!(["other"]));

    let must = filter["must"].as_array().expect("must");
    let matches = must.iter().all(|c| match c["key"].as_str() {
        Some("tags") => payload["tags"]
            .as_array()
            .is_some_and(|t| t.contains(&c["match"]["value"])),
        Some(key) => payload.get(key) == Some(&c["match"]["value"]),
        None => false,
    });
    assert!(
        !matches,
        "a foreign bucket/file_type/tag must yield no results"
    );
}

/// The stored values must be native JSON, not `v.to_string()` wrapped
/// strings, otherwise the filter conditions above can never match. Also pins
/// the chunk contract: one point = chunk 0 of 1 for the whole-file path.
#[cfg(feature = "vectordb")]
#[test]
fn indexed_payload_values_are_native_not_double_encoded() {
    let scope = VectorScope::new(Uuid::from_u128(1), Uuid::from_u128(2));
    let payload = file_payload(&document(), &scope).expect("payload");
    assert_eq!(payload["bucket"], Value::String("finance".into()));
    assert_eq!(payload["file_type"], Value::String("pdf".into()));
    assert_eq!(payload["tags"], json!(["hr"]));
    assert_eq!(
        payload["scope_bot_id"],
        Value::String(scope.bot_id.to_string())
    );
    assert_eq!(payload["point_type"], Value::String("chunk".into()));
    assert_eq!(payload["chunk_index"], json!(0));
    assert_eq!(payload["total_chunks"], json!(1));
}
