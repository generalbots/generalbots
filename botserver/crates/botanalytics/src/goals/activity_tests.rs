//! Offline tests for the goals audit trail (#3221). No database: rows are
//! produced by the pure builder and the read query is inspected through
//! diesel's `debug_query`, which renders the real SQL for PostgreSQL.

use super::super::activity::{
    build_activity_record, ActivityContext, ActivityDraft, OkrActivityType,
};
use super::*;
use diesel::pg::Pg;

fn context() -> ActivityContext {
    ActivityContext::new(
        Uuid::from_u128(0xa1),
        Uuid::from_u128(0xb2),
        Uuid::from_u128(0xb3),
        Uuid::from_u128(0xc3),
    )
}

fn all_kinds() -> [OkrActivityType; 10] {
    [
        OkrActivityType::ObjectiveCreated,
        OkrActivityType::ObjectiveUpdated,
        OkrActivityType::ObjectiveDeleted,
        OkrActivityType::KeyResultCreated,
        OkrActivityType::KeyResultUpdated,
        OkrActivityType::KeyResultDeleted,
        OkrActivityType::CheckInRecorded,
        OkrActivityType::AlignmentChanged,
        OkrActivityType::CommentAdded,
        OkrActivityType::CommentDeleted,
    ]
}

#[test]
fn every_mutation_kind_builds_exactly_one_audit_row() {
    let expected = [
        "objective_created",
        "objective_updated",
        "objective_deleted",
        "key_result_created",
        "key_result_updated",
        "key_result_deleted",
        "check_in_recorded",
        "alignment_changed",
        "comment_added",
        "comment_deleted",
    ];
    let context = context();
    let objective_id = Uuid::from_u128(0x51);

    for (kind, label) in all_kinds().into_iter().zip(expected) {
        let row = build_activity_record(
            ActivityDraft::new(context, kind)
                .objective(objective_id)
                .key_result(Uuid::from_u128(0x52))
                .metadata(serde_json::json!({ "title": label })),
        );

        assert_eq!(row.activity_type, label, "kind {kind:?}");
        assert_eq!(row.org_id, context.org_id);
        assert_eq!(row.bot_id, context.bot_id);
        assert_eq!(row.branch_id, context.branch_id);
        assert_eq!(row.user_id, context.user_id, "the actor is recorded");
        assert_eq!(row.objective_id, Some(objective_id));
        assert_eq!(row.key_result_id, Some(Uuid::from_u128(0x52)));
        assert_eq!(row.metadata["title"], label);
        assert!(row.description.is_none(), "no untranslatable prose");
    }
}

#[test]
fn old_and_new_values_are_stored_as_json_text() {
    let row = build_activity_record(
        ActivityDraft::new(context(), OkrActivityType::ObjectiveUpdated)
            .objective(Uuid::from_u128(7))
            .old_value(serde_json::json!({ "title": "before" }))
            .new_value(serde_json::json!({ "title": "after", "progress": 40 })),
    );

    assert_eq!(row.old_value.as_deref(), Some(r#"{"title":"before"}"#));
    assert_eq!(
        row.new_value.as_deref(),
        Some(r#"{"progress":40,"title":"after"}"#)
    );
    let parsed = parse_stored_json(row.new_value).unwrap_or(serde_json::Value::Null);
    assert_eq!(parsed["progress"], 40);
}

#[test]
fn a_delete_entry_survives_without_its_foreign_key() {
    let row = build_activity_record(
        ActivityDraft::new(context(), OkrActivityType::ObjectiveDeleted)
            .metadata(serde_json::json!({ "objective_id": Uuid::from_u128(9) })),
    );

    // The FK cascades with the entity, so the column stays empty and the id
    // lives in metadata — the audit row outlives the objective.
    assert!(row.objective_id.is_none());
    assert_eq!(row.metadata["objective_id"], Uuid::from_u128(9).to_string());
}

#[test]
fn page_bounds_applies_defaults_and_caps() {
    assert_eq!(page_bounds(None, None), (DEFAULT_ACTIVITY_PAGE, 0));
    assert_eq!(page_bounds(Some(0), None), (1, 0));
    assert_eq!(page_bounds(Some(5_000), Some(10)), (MAX_ACTIVITY_PAGE, 10));
    assert_eq!(page_bounds(Some(7), Some(-3)), (7, 0));
}

#[test]
fn activity_reads_are_newest_first_and_paginated() {
    let query = scoped_activity_query(Uuid::from_u128(1), Uuid::from_u128(2))
        .limit(10)
        .offset(20);
    let sql = diesel::debug_query::<Pg, _>(&query).to_string();

    let order = sql.find("ORDER BY").unwrap_or(usize::MAX);
    let created = sql.find("\"created_at\" DESC").unwrap_or(usize::MAX);
    let id = sql
        .find("\"okr_activity_log\".\"id\" DESC")
        .unwrap_or(usize::MAX);
    assert!(order < created, "ORDER BY before created_at: {sql}");
    assert!(created < id, "id tiebreaker follows created_at: {sql}");
    assert!(sql.contains("LIMIT"), "limit applied: {sql}");
    assert!(sql.contains("OFFSET"), "offset applied: {sql}");
}

#[test]
fn activity_reads_are_scoped_to_org_and_branch() {
    let branch_id = Uuid::from_u128(0xbeef);
    let sql = diesel::debug_query::<Pg, _>(&scoped_activity_query(Uuid::from_u128(1), branch_id))
        .to_string();

    assert!(
        sql.contains("\"okr_activity_log\".\"branch_id\" = "),
        "{sql}"
    );
    assert!(sql.contains(branch_id.to_string().as_str()), "{sql}");
    assert!(sql.contains("\"okr_activity_log\".\"org_id\" = "), "{sql}");
}

#[test]
fn a_private_objective_hides_its_feed_from_colleagues() {
    let owner = Uuid::from_u128(0x01);
    let colleague = Uuid::from_u128(0x02);

    assert!(visible_to("private", owner, owner, false));
    assert!(
        !visible_to("private", owner, colleague, true),
        "private stays owner-only even for an admin"
    );
    assert!(!visible_to("private", owner, colleague, false));
    assert!(visible_to("team", owner, colleague, false));
    assert!(visible_to("organization", owner, colleague, false));
}

#[test]
fn invalid_json_falls_back_to_the_raw_text() {
    let parsed = parse_stored_json(Some("not json".to_string()));
    assert_eq!(
        parsed,
        Some(serde_json::Value::String("not json".to_string()))
    );
    assert_eq!(parse_stored_json(None), None);
}
