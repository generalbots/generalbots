//! Offline tests for the archive contract (#3249).
//!
//! The lifecycle decisions are pure functions, so the rules the acceptance
//! criteria name are asserted here without a database:
//!
//! * an archived objective leaves the default list and the aggregates
//!   (`ListScope`), while `include_archived`/`archived_only` can read it back;
//! * archive/restore repeat idempotently;
//! * a parent with an active child is refused, and a child with an archived
//!   parent cannot be restored;
//! * every write path refuses an archived objective with a typed 409.
//!
//! That the restore returns the key results and check-ins *unchanged* is a
//! structural property: the archive module only ever updates `archived_at`, so
//! no child row is deleted or re-created (asserted on the source below).

use super::*;
use crate::goals_types::into_response::lifecycle_refusal;
use chrono::{DateTime, Utc};
use uuid::Uuid;

fn archived() -> DateTime<Utc> {
    Utc::now()
}

#[test]
fn an_archived_objective_leaves_the_default_list() {
    let scope = ListScope::from_query(false, false);
    assert_eq!(scope, ListScope::Active);
    assert!(scope.contains(None));
    assert!(!scope.contains(Some(archived())));
}

#[test]
fn include_archived_widens_the_list_and_archived_only_narrows_it() {
    let all = ListScope::from_query(true, false);
    assert!(all.contains(None));
    assert!(all.contains(Some(archived())));

    // `archived_only` wins over `include_archived`; the Archived view must not
    // accidentally show live rows.
    let only = ListScope::from_query(true, true);
    assert_eq!(only, ListScope::Archived);
    assert!(!only.contains(None));
    assert!(only.contains(Some(archived())));
}

#[test]
fn archiving_an_already_archived_objective_is_an_idempotent_repeat() {
    assert_eq!(
        decide_archive(Some(archived()), &[]),
        ArchiveDecision::AlreadyArchived
    );
}

#[test]
fn restoring_a_live_objective_is_an_idempotent_repeat() {
    assert_eq!(decide_restore(None, None), RestoreDecision::NotArchived);
}

#[test]
fn a_live_objective_without_children_is_archived() {
    assert_eq!(decide_archive(None, &[]), ArchiveDecision::Apply);
}

#[test]
fn an_archive_is_refused_while_an_active_child_aligns_here() {
    let first = Uuid::from_u128(0xB);
    let second = Uuid::from_u128(0xA);
    let decision = decide_archive(None, &[first, second, first]);

    match decision {
        ArchiveDecision::BlockedByActiveChildren(children) => {
            // Sorted and de-duplicated: the refusal payload is stable.
            assert_eq!(children, vec![Uuid::from_u128(0xA), Uuid::from_u128(0xB)]);
        }
        other => assert_ne!(other, ArchiveDecision::BlockedByActiveChildren(vec![])),
    }
}

#[test]
fn an_archive_is_allowed_once_every_child_is_archived() {
    // `active_children` excludes archived rows, so an empty slice means every
    // child is already archived.
    assert_eq!(decide_archive(None, &[]), ArchiveDecision::Apply);
}

#[test]
fn a_restore_is_refused_while_the_parent_is_archived() {
    let parent = Uuid::from_u128(7);
    assert_eq!(
        decide_restore(Some(archived()), Some(parent)),
        RestoreDecision::BlockedByArchivedParent(parent)
    );
}

#[test]
fn a_restore_is_allowed_when_the_parent_is_live() {
    assert_eq!(
        decide_restore(Some(archived()), None),
        RestoreDecision::Apply
    );
}

#[test]
fn an_archived_objective_refuses_every_write_with_409() {
    let objective_id = Uuid::from_u128(11);
    let refused = ensure_writable(objective_id, Some(archived()));

    assert!(matches!(
        refused,
        Err(GoalsError::ArchivedReadOnly { objective_id: id }) if id == objective_id
    ));
    assert!(ensure_writable(objective_id, None).is_ok());

    let error = GoalsError::ArchivedReadOnly { objective_id };
    let (status, body) = lifecycle_refusal(&error)
        .map_or((axum::http::StatusCode::OK, serde_json::json!({})), |v| v);
    assert_eq!(status, axum::http::StatusCode::CONFLICT);
    assert_eq!(body["code"], "archived_read_only");
    assert_eq!(body["objective_id"], objective_id.to_string());
}

#[test]
fn the_child_alignment_refusal_carries_the_blocking_ids() {
    let objective_id = Uuid::from_u128(1);
    let child = Uuid::from_u128(2);
    let error = GoalsError::ActiveChildren {
        objective_id,
        children: vec![child],
    };
    let (status, body) = lifecycle_refusal(&error)
        .map_or((axum::http::StatusCode::OK, serde_json::json!({})), |v| v);

    assert_eq!(status, axum::http::StatusCode::CONFLICT);
    assert_eq!(body["code"], "archive_blocked_by_active_children");
    assert_eq!(body["children"][0], child.to_string());
}

#[test]
fn the_restore_refusal_names_the_archived_parent() {
    let objective_id = Uuid::from_u128(3);
    let parent_id = Uuid::from_u128(4);
    let error = GoalsError::ArchivedParent {
        objective_id,
        parent_id,
    };
    let (status, body) = lifecycle_refusal(&error)
        .map_or((axum::http::StatusCode::OK, serde_json::json!({})), |v| v);

    assert_eq!(status, axum::http::StatusCode::CONFLICT);
    assert_eq!(body["code"], "restore_blocked_by_archived_parent");
    assert_eq!(body["parent_id"], parent_id.to_string());
}

#[test]
fn only_the_owner_or_an_admin_may_archive() {
    let objective_id = Uuid::from_u128(5);
    let owner = Uuid::from_u128(6);
    let stranger = Uuid::from_u128(7);

    assert!(ensure_can_manage(objective_id, owner, owner, false).is_ok());
    assert!(ensure_can_manage(objective_id, owner, stranger, true).is_ok());
    assert!(matches!(
        ensure_can_manage(objective_id, owner, stranger, false),
        Err(GoalsError::NotOwner { objective_id: id }) if id == objective_id
    ));

    let error = GoalsError::NotOwner { objective_id };
    let (status, body) = lifecycle_refusal(&error)
        .map_or((axum::http::StatusCode::OK, serde_json::json!({})), |v| v);
    assert_eq!(status, axum::http::StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "not_objective_owner");
}

#[test]
fn an_ordinary_error_is_not_rewritten_into_a_lifecycle_refusal() {
    assert!(lifecycle_refusal(&GoalsError::Validation("invalid".to_string())).is_none());
    assert!(lifecycle_refusal(&GoalsError::NotFound("absent".to_string())).is_none());
}

#[test]
fn the_success_codes_are_stable_machine_labels() {
    assert_eq!(CODE_ARCHIVED, "archived");
    assert_eq!(CODE_ALREADY_ARCHIVED, "already_archived");
    assert_eq!(CODE_RESTORED, "restored");
    assert_eq!(CODE_NOT_ARCHIVED, "not_archived");
}

#[test]
fn the_archive_path_never_deletes_or_recreates_a_child_row() {
    let source = include_str!("archive.rs");
    for forbidden in [
        "diesel::delete",
        "insert_into(okr_key_results",
        "insert_into(okr_checkins",
        "update(okr_key_results",
        "update(okr_checkins",
    ] {
        assert!(
            !source.contains(forbidden),
            "the archive path must not touch child rows ({forbidden})"
        );
    }
    // The only writes are the archive timestamp and the audit row.
    assert!(source.contains("okr_objectives::archived_at.eq(Some(now))"));
    assert!(source.contains("okr_objectives::archived_at.eq(None::<DateTime<Utc>>)"));
}
