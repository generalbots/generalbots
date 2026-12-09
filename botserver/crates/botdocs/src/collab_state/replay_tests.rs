//! #3210 — offline replay of a review decision (#3210, docs half).
//!
//! The scenarios are the three the issue names: an edit queued offline is
//! applied on reconnect, two machines converge instead of one overwriting the
//! other, and a decision that is no longer reachable is refused without
//! writing anything.

use chrono::{DateTime, Utc};

use crate::access_control::Role;

use super::super::model::{CollabError, CollabKey, CollabRecord};
use super::super::operations::transition_review;
use super::super::review::ReviewStatus;
use super::super::store::{MemoryCollabStateStore, read_record};
use super::{ReplayCode, ReplayOutcome, replay_review};

const NOW: DateTime<Utc> = DateTime::<Utc>::MIN_UTC;

/// Fails the test (without `unwrap`) when an operation that should have
/// succeeded returned an error.
fn must<T>(result: Result<T, CollabError>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            assert_eq!(format!("{error:?}"), "expected Ok");
            None
        }
    }
}

fn key(document: &str) -> Option<CollabKey> {
    CollabKey::new("branch-a", "owner-1", document).ok()
}

/// Seeds a document at `in_review` by `author`, with `comment` on the
/// transition — the state a peer would see after an ordinary live review.
async fn seeded(
    store: &MemoryCollabStateStore,
    key: &CollabKey,
    author: &str,
    comment: &str,
) -> Option<CollabRecord> {
    must(
        transition_review(
            store,
            key,
            "draft",
            "in_review",
            0,
            author,
            comment,
            Role::Owner,
            NOW,
        )
        .await,
    )
}

fn outcome(result: Result<ReplayOutcome, CollabError>) -> Option<ReplayOutcome> {
    must(result)
}

#[tokio::test]
async fn offline_decision_is_rebased_onto_the_moved_document() {
    let Some(key) = key("doc-offline-apply") else {
        return;
    };
    let store = MemoryCollabStateStore::new();
    let Some(seed) = seeded(&store, &key, "bob", "ship it").await else {
        return;
    };
    // The offline client decided "approved" while the server was still at a
    // different version than the one it had cached. There is no `from` and no
    // `base_version` in the call: the decision is rebased, not compared.
    assert_eq!(seed.review.version, 1);

    let Some(result) = outcome(
        replay_review(
            &store,
            &key,
            "approved",
            "looks good to me",
            "ana",
            Role::Owner,
            NOW,
        )
        .await,
    ) else {
        return;
    };
    assert_eq!(result.code, ReplayCode::Applied);
    assert!(result.applied() && result.settled());
    assert_eq!(result.record.review.status, ReviewStatus::Approved);
    assert_eq!(result.record.review.version, 2, "one version per applied replay");
    assert_eq!(result.record.review.updated_by, "ana");
    // Bob's note on the same decision is kept; the offline note is reported as
    // dropped rather than silently replacing it.
    assert_eq!(result.record.review.comment, "ship it");
    assert_eq!(result.comment_kept_from.as_deref(), Some("bob"));
}

#[tokio::test]
async fn replay_is_idempotent_when_the_server_already_matches() {
    let Some(key) = key("doc-offline-idempotent") else {
        return;
    };
    let store = MemoryCollabStateStore::new();
    if must(
        transition_review(
            &store,
            &key,
            "draft",
            "in_review",
            0,
            "bob",
            "review please",
            Role::Owner,
            NOW,
        )
        .await,
    )
    .is_none()
    {
        return;
    }
    let Some(first) = outcome(
        replay_review(&store, &key, "approved", "ok", "ana", Role::Owner, NOW).await,
    ) else {
        return;
    };
    assert_eq!(first.code, ReplayCode::Applied);

    // The client lost the response and retries the same queued decision: the
    // status already matches, so nothing is written and no version is bumped.
    let Some(retry) = outcome(
        replay_review(&store, &key, "approved", "ok", "ana", Role::Owner, NOW).await,
    ) else {
        return;
    };
    assert_eq!(retry.code, ReplayCode::AlreadyApplied);
    assert!(retry.settled(), "a retry of an applied replay is settled");
    assert_eq!(retry.record.review.version, first.record.review.version);
    assert_eq!(retry.record.review.comment, first.record.review.comment);
}

#[tokio::test]
async fn decision_that_the_current_state_cannot_reach_is_refused_without_writing() {
    let Some(key) = key("doc-offline-illegal") else {
        return;
    };
    let store = MemoryCollabStateStore::new();
    let Some(seed) = seeded(&store, &key, "bob", "ship it").await else {
        return;
    };
    // The owner signs the document off while the reviewer is offline.
    if must(
        transition_review(
            &store,
            &key,
            "in_review",
            "approved",
            1,
            "bob",
            "",
            Role::Owner,
            NOW,
        )
        .await,
    )
    .is_none()
    {
        return;
    }
    let Some(signed) = must(
        transition_review(
            &store,
            &key,
            "approved",
            "signed_off",
            2,
            "owner",
            "signed",
            Role::Owner,
            NOW,
        )
        .await,
    ) else {
        return;
    };
    assert_eq!(signed.review.version, 3);

    // The offline "approved" is no longer reachable from `signed_off`. The
    // replay says so and writes nothing: the peer's state is not overwritten.
    let Some(result) = outcome(
        replay_review(&store, &key, "approved", "late", "ana", Role::Owner, NOW).await,
    ) else {
        return;
    };
    assert_eq!(result.code, ReplayCode::IllegalTransition);
    assert!(!result.applied());
    assert!(!result.settled(), "the client keeps the intent queued");
    assert_eq!(result.record.review.status, ReviewStatus::SignedOff);
    assert_eq!(result.record.review.version, 3, "refusal writes nothing");
    assert_eq!(result.record.review.comment, "signed");

    let Some(reread) = must(read_record(&store, &key).await) else {
        return;
    };
    assert_eq!(seed.review.version, 1);
    assert_eq!(reread.review.status, ReviewStatus::SignedOff);
    assert_eq!(reread.review.comment, "signed", "stored state is untouched");
}

#[tokio::test]
async fn the_same_author_supersedes_their_own_note() {
    let Some(key) = key("doc-offline-same-author") else {
        return;
    };
    let store = MemoryCollabStateStore::new();
    if seeded(&store, &key, "ana", "first draft of my note")
        .await
        .is_none()
    {
        return;
    }
    let Some(result) = outcome(
        replay_review(&store, &key, "approved", "final note", "ana", Role::Owner, NOW).await,
    ) else {
        return;
    };
    assert_eq!(result.code, ReplayCode::Applied);
    assert_eq!(result.record.review.comment, "final note");
    assert_eq!(result.comment_kept_from, None);
}

#[tokio::test]
async fn replay_requires_the_capability_the_transition_needs() {
    let Some(key) = key("doc-offline-forbidden") else {
        return;
    };
    let store = MemoryCollabStateStore::new();
    if seeded(&store, &key, "bob", "ship it").await.is_none() {
        return;
    }
    // in_review -> approved needs `review`, which a viewer does not hold.
    let result = replay_review(&store, &key, "approved", "", "eve", Role::Viewer, NOW).await;
    match result {
        Err(CollabError::NotPermitted(capability)) => assert_eq!(capability, "review"),
        other => assert_eq!(format!("{other:?}"), "expected NotPermitted"),
    }
}

#[tokio::test]
async fn unknown_status_word_is_a_client_error_not_a_merge() {
    let Some(key) = key("doc-offline-unknown") else {
        return;
    };
    let store = MemoryCollabStateStore::new();
    if seeded(&store, &key, "bob", "ship it").await.is_none() {
        return;
    }
    let result = replay_review(&store, &key, "aproved", "", "ana", Role::Owner, NOW).await;
    match result {
        Err(CollabError::InvalidTransition { from, to }) => {
            assert_eq!(from, "offline");
            assert_eq!(to, "aproved");
        }
        other => assert_eq!(format!("{other:?}"), "expected InvalidTransition"),
    }
}
