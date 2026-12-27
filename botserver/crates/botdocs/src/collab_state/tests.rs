//! #3209 — offline tests for the persisted co-editing state.
//!
//! Every test drives the same operations the handlers call, over the in-memory
//! store and a fixed instant, so the versioning, transition and permission
//! contracts are verified without a bucket, a database or a clock.

use chrono::{DateTime, Utc};

use super::model::{CollabError, CollabKey, CollabRecord};
use super::operations::{put_model, put_permissions, replace_block, transition_review};
use super::permissions::{Capability, PermissionsMatrix};
use super::review::ReviewStatus;
use super::store::{
    CollabStateStore, DriveCollabStateStore, MemoryCollabStateStore, read_record,
};

const NOW: DateTime<Utc> = DateTime::<Utc>::MIN_UTC;

/// Extracts an `Ok` and fails the test otherwise — without `unwrap`/`expect`.
fn must<T>(result: Result<T, CollabError>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            assert_eq!(format!("{error:?}"), "expected Ok");
            None
        }
    }
}

/// Fails whenever an operation the test expected to be refused returned `Ok`.
fn unexpected<T: std::fmt::Debug>(value: T) {
    assert_eq!(format!("unexpected Ok({value:?})"), "no Ok expected");
}

fn key(branch: &str, owner: &str, document: &str) -> Option<CollabKey> {
    CollabKey::new(branch, owner, document).ok()
}

fn model(value: &str) -> serde_json::Value {
    serde_json::json!({ "doc": { "text": value }, "ops": [] })
}

fn blocks_model(a: &str, b: &str) -> serde_json::Value {
    serde_json::json!({
        "doc": { "blocks": [
            { "id": "a", "text": a },
            { "id": "b", "text": b }
        ] },
        "ops": []
    })
}

fn owner() -> crate::access_control::Role {
    crate::access_control::Role::Owner
}

#[tokio::test]
async fn model_round_trips_and_advances_its_version() {
    let Some(key) = key("branch-a", "owner-1", "doc-1") else {
        return;
    };
    let store = MemoryCollabStateStore::new();

    let Some(first) = must(put_model(&store, &key, 0, model("hello"), "Ana", owner(), NOW).await)
    else {
        return;
    };
    assert_eq!(first.model.version, 1);
    assert_eq!(first.model.updated_by, "Ana");

    // A fresh read (as a reloading editor would do) returns the same model.
    let Some(reloaded) = must(read_record(&store, &key).await) else {
        return;
    };
    assert_eq!(reloaded.model.version, 1);
    assert_eq!(reloaded.model.model, model("hello"));
    assert_eq!(reloaded.branch_id, "branch-a");

    let Some(second) =
        must(put_model(&store, &key, 1, model("hello world"), "Ana", owner(), NOW).await)
    else {
        return;
    };
    assert_eq!(second.model.version, 2);
    assert_eq!(second.model.model, model("hello world"));
}

#[tokio::test]
async fn stale_model_write_is_rejected_with_the_current_version() {
    let Some(key) = key("branch-a", "owner-1", "doc-stale") else {
        return;
    };
    let store = MemoryCollabStateStore::new();
    let Some(_) = must(put_model(&store, &key, 0, model("v1"), "Ana", owner(), NOW).await) else {
        return;
    };

    match put_model(&store, &key, 0, model("lost update"), "Ana", owner(), NOW).await {
        Err(CollabError::StaleVersion { current_version }) => assert_eq!(current_version, 1),
        Ok(record) => unexpected(record.model.version),
        Err(other) => assert_eq!(format!("{other:?}"), "stale version expected"),
    }

    let Some(reloaded) = must(read_record(&store, &key).await) else {
        return;
    };
    assert_eq!(
        reloaded.model.model,
        model("v1"),
        "the rejected write must not have changed the model"
    );
}

#[tokio::test]
async fn review_transitions_follow_the_table_and_version() {
    let Some(key) = key("branch-a", "owner-1", "doc-review") else {
        return;
    };
    let store = MemoryCollabStateStore::new();

    // Draft -> SignedOff is not in the table: 400 territory, never a jump.
    match transition_review(&store, &key, "draft", "signed_off", 0, "Ana", "", owner(), NOW).await {
        Err(CollabError::InvalidTransition { from, to }) => {
            assert_eq!(from, "draft");
            assert_eq!(to, "signed_off");
        }
        Ok(record) => unexpected(record.review.status.as_str()),
        Err(other) => assert_eq!(format!("{other:?}"), "invalid transition expected"),
    }

    // The legal path records who moved it and bumps the review version.
    let Some(reviewed) =
        must(transition_review(&store, &key, "draft", "in_review", 0, "Ana", "ready", owner(), NOW).await)
    else {
        return;
    };
    assert_eq!(reviewed.review.status, ReviewStatus::InReview);
    assert_eq!(reviewed.review.version, 1);
    assert_eq!(reviewed.review.reviewer, "Ana");
    assert_eq!(reviewed.review.comment, "ready");

    // Replaying the same transition is a version race, not a second move.
    match transition_review(&store, &key, "draft", "in_review", 0, "Ana", "", owner(), NOW).await {
        Err(CollabError::StaleVersion { current_version }) => assert_eq!(current_version, 1),
        Ok(record) => unexpected(record.review.version),
        Err(other) => assert_eq!(format!("{other:?}"), "stale version expected"),
    }

    // An unknown wire word is refused instead of folded into Draft.
    match transition_review(&store, &key, "in_review", "signd_off", 1, "Ana", "", owner(), NOW).await
    {
        Err(CollabError::InvalidTransition { .. }) => {}
        Ok(record) => unexpected(record.review.status.as_str()),
        Err(other) => assert_eq!(format!("{other:?}"), "invalid transition expected"),
    }
}

#[tokio::test]
async fn a_non_owner_role_cannot_edit_or_manage() {
    use crate::access_control::Role;

    let Some(key) = key("branch-a", "owner-1", "doc-roles") else {
        return;
    };
    let store = MemoryCollabStateStore::new();

    // Viewer: no edit capability at all.
    match put_model(&store, &key, 0, model("viewer edit"), "Vic", Role::Viewer, NOW).await {
        Err(CollabError::NotPermitted(capability)) => assert_eq!(capability, "edit"),
        Ok(record) => unexpected(record.model.version),
        Err(other) => assert_eq!(format!("{other:?}"), "forbidden expected"),
    }

    // Editor: edit yes, manage no.
    let Some(_) = must(put_model(&store, &key, 0, model("editor edit"), "Eva", Role::Editor, NOW).await)
    else {
        return;
    };
    match put_permissions(&store, &key, 1, PermissionsMatrix::default(), "Eva", Role::Editor, NOW).await {
        Err(CollabError::NotPermitted(capability)) => assert_eq!(capability, "manage"),
        Ok(record) => unexpected(record.permissions.version),
        Err(other) => assert_eq!(format!("{other:?}"), "forbidden expected"),
    }

    // Commenter: cannot submit for review (that needs edit).
    match transition_review(&store, &key, "draft", "in_review", 0, "Cy", "", Role::Commenter, NOW).await
    {
        Err(CollabError::NotPermitted(capability)) => assert_eq!(capability, "edit"),
        Ok(record) => unexpected(record.review.status.as_str()),
        Err(other) => assert_eq!(format!("{other:?}"), "forbidden expected"),
    }

    // Editor can review once the document is in review.
    assert!(
        must(transition_review(&store, &key, "draft", "in_review", 0, "Eva", "", Role::Editor, NOW).await)
            .is_some()
    );
    assert!(
        must(transition_review(&store, &key, "in_review", "approved", 1, "Eva", "ok", Role::Editor, NOW).await)
            .is_some()
    );
    assert!(PermissionsMatrix::default().allows(Role::Editor, Capability::Review));
}

#[tokio::test]
async fn permissions_round_trip_and_owner_row_is_normalised() {
    let Some(key) = key("branch-a", "owner-1", "doc-perm") else {
        return;
    };
    let store = MemoryCollabStateStore::new();

    let mut matrix = PermissionsMatrix::default();
    matrix.owner.manage = false;
    matrix.viewer.comment = false;
    let Some(record) = must(put_permissions(&store, &key, 0, matrix, "Ana", owner(), NOW).await) else {
        return;
    };
    assert_eq!(record.permissions.version, 1);
    assert!(record.permissions.matrix.owner.manage, "owner must keep manage");
    assert!(!record.permissions.matrix.viewer.comment);

    let Some(reloaded) = must(read_record(&store, &key).await) else {
        return;
    };
    assert_eq!(reloaded.permissions.matrix, record.permissions.matrix);

    match put_permissions(&store, &key, 0, PermissionsMatrix::default(), "Ana", owner(), NOW).await {
        Err(CollabError::StaleVersion { current_version }) => assert_eq!(current_version, 1),
        Ok(record) => unexpected(record.permissions.version),
        Err(other) => assert_eq!(format!("{other:?}"), "stale version expected"),
    }
}

#[tokio::test]
async fn branches_never_share_a_document_id() {
    let (Some(branch_a), Some(branch_b)) = (
        key("branch-a", "owner-1", "doc-1"),
        key("branch-b", "owner-1", "doc-1"),
    ) else {
        return;
    };
    let store = MemoryCollabStateStore::new();
    assert!(must(put_model(&store, &branch_a, 0, model("branch a"), "Ana", owner(), NOW).await).is_some());

    let Some(other) = must(read_record(&store, &branch_b).await) else {
        return;
    };
    assert_eq!(other.model.version, 0, "another branch must see no state");
    assert_eq!(other.model.model, serde_json::Value::Null);
    assert_eq!(store.len(), 1);

    // A record decoded under the wrong key is refused, not reinterpreted.
    let bytes = match store.read(&branch_a).await {
        Ok(bytes) => bytes,
        Err(_) => None,
    };
    let Some(bytes) = bytes else {
        return;
    };
    assert!(CollabRecord::decode(&bytes, &branch_b).is_err());
}

#[tokio::test]
async fn document_ids_are_validated_before_they_become_paths() {
    for invalid in ["", "current", ".", "..", "a/b", "a\\b", "..\\x"] {
        assert!(
            CollabKey::new("branch", "owner", invalid).is_err(),
            "{invalid} must be refused"
        );
    }
    assert!(CollabKey::new("", "owner", "doc").is_err());
    assert!(CollabKey::new("branch", "", "doc").is_err());
    assert!(CollabKey::new("branch", "owner", "6b3c1f6e-9c0b-4c1e-9d0a-5f2a7f1b8c9d").is_ok());
}

#[tokio::test]
async fn corrupt_state_is_an_error_not_an_empty_record() {
    let Some(key) = key("branch-a", "owner-1", "doc-corrupt") else {
        return;
    };
    let store = MemoryCollabStateStore::new();
    assert!(store.write(&key, b"not json".to_vec()).await.is_ok());
    assert!(matches!(
        read_record(&store, &key).await,
        Err(CollabError::Store(_))
    ));
}

#[test]
fn both_stores_implement_the_same_trait() {
    fn assert_store<T: CollabStateStore + ?Sized>() {}
    assert_store::<DriveCollabStateStore>();
    assert_store::<MemoryCollabStateStore>();
}

#[tokio::test]
async fn a_non_object_model_is_rejected_before_anything_is_written() {
    let Some(key) = key("branch-a", "owner-1", "doc-bad-model") else {
        return;
    };
    let store = MemoryCollabStateStore::new();
    match put_model(&store, &key, 0, serde_json::json!("plain text"), "Ana", owner(), NOW).await {
        Err(CollabError::InvalidModel) => {}
        Ok(record) => unexpected(record.model.version),
        Err(other) => assert_eq!(format!("{other:?}"), "invalid model expected"),
    }
    assert!(store.is_empty(), "a rejected model must not be persisted");
}

#[tokio::test]
async fn oversized_typed_replacement_is_rejected_before_store_access() {
    let Some(key) = key("branch-a", "owner-1", "doc-large-replace") else {
        return;
    };
    let store = MemoryCollabStateStore::new();
    let half_limit_plus_one = super::model::MAX_MODEL_BYTES / 2 + 1;
    let base = "a".repeat(half_limit_plus_one);
    let replacement = "b".repeat(half_limit_plus_one);
    assert!(base.len() < super::model::MAX_MODEL_BYTES);
    assert!(replacement.len() < super::model::MAX_MODEL_BYTES);
    assert!(matches!(
        replace_block(
            &store,
            &key,
            0,
            "large-op",
            "block-a",
            &base,
            &replacement,
            "Alice",
            owner(),
            NOW,
        )
        .await,
        Err(CollabError::ModelTooLarge)
    ));
    assert!(store.is_empty(), "an oversized replacement must not read or persist a record");
}

#[tokio::test]
async fn typed_edits_rebase_different_blocks_and_retry_is_idempotent() {
    let Some(key) = key("branch-a", "owner-1", "doc-4831") else { return; };
    let store = MemoryCollabStateStore::new();
    let Some(initial) = must(put_model(&store, &key, 0, blocks_model("North", "South"), "Alice", owner(), NOW).await) else { return; };
    let Some(alice) = must(replace_block(&store, &key, initial.model.version, "alice-op", "a", "North", "North 1", "Alice", owner(), NOW).await) else { return; };
    let Some(bob) = must(replace_block(&store, &key, initial.model.version, "bob-op", "b", "South", "South 2", "Bob", owner(), NOW).await) else { return; };
    assert_eq!(bob.model.version, 3);
    assert_eq!(bob.model.model["doc"]["blocks"][0]["text"], "North 1");
    assert_eq!(bob.model.model["doc"]["blocks"][1]["text"], "South 2");
    let Some(retry) = must(replace_block(&store, &key, initial.model.version, "bob-op", "b", "South", "South 2", "Bob", owner(), NOW).await) else { return; };
    assert_eq!(retry.model.version, bob.model.version);
    assert_eq!(retry.model.model, bob.model.model);
    assert_eq!(alice.model.version, 2);
}

#[tokio::test]
async fn typed_same_block_conflict_preserves_server_and_missing_target_is_explicit() {
    let Some(key) = key("branch-a", "owner-1", "doc-4831-conflict") else { return; };
    let store = MemoryCollabStateStore::new();
    let Some(initial) = must(put_model(&store, &key, 0, blocks_model("North", "South"), "Alice", owner(), NOW).await) else { return; };
    let Some(_) = must(replace_block(&store, &key, initial.model.version, "alice-op", "a", "North", "North 1", "Alice", owner(), NOW).await) else { return; };
    match replace_block(&store, &key, initial.model.version, "bob-op", "a", "North", "North 2", "Bob", owner(), NOW).await {
        Err(CollabError::OperationConflict { kind: "same_block", .. }) => {}
        other => panic!("expected same-block conflict, got {other:?}"),
    }
    match replace_block(&store, &key, initial.model.version, "missing-op", "gone", "Nope", "New", "Bob", owner(), NOW).await {
        Err(CollabError::OperationConflict { kind: "missing_target", .. }) => {}
        other => panic!("expected missing-target conflict, got {other:?}"),
    }
    let Some(current) = must(read_record(&store, &key).await) else { return; };
    assert_eq!(current.model.model["doc"]["blocks"][0]["text"], "North 1");
}

#[test]
fn http_status_mapping_matches_the_contract() {
    use axum::http::StatusCode;

    use super::handlers::collab_error;

    let (status, body) = collab_error(CollabError::StaleVersion { current_version: 7 });
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body.0["code"], "stale_version");
    assert_eq!(body.0["current_version"], 7);

    let (status, body) = collab_error(CollabError::InvalidTransition {
        from: "draft".to_string(),
        to: "approved".to_string(),
    });
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body.0["code"], "invalid_transition");

    let (status, body) = collab_error(CollabError::NotPermitted("edit"));
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body.0["capability"], "edit");
}
