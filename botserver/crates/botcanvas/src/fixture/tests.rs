//! Offline tests for the Canvas fixture plan (#4733).

use super::*;
use chrono::{TimeZone, Utc};
use std::collections::BTreeSet;
use uuid::Uuid;

fn now() -> chrono::DateTime<Utc> {
    match Utc.with_ymd_and_hms(2026, 12, 27, 12, 0, 0).single() {
        Some(value) => value,
        None => Utc::now(),
    }
}

fn scope() -> FixtureScope {
    FixtureScope::new(
        Uuid::from_u128(0x4733_0000_0000_0000_0000_0000_0000_0001),
        Uuid::from_u128(0x4733_0000_0000_0000_0000_0000_0000_0002),
        Uuid::from_u128(0x4733_0000_0000_0000_0000_0000_0000_0003),
        Uuid::from_u128(0x4733_0000_0000_0000_0000_0000_0000_0004),
    )
}

fn plan() -> FixturePlan {
    FixturePlan::build(scope(), now())
}

#[test]
fn fixture_covers_board_shapes_text_connector_version_comment_and_collaborator() {
    let plan = plan();
    assert_eq!(plan.board.name, "Product Roadmap Board");
    assert!(!plan.board.is_template);
    let kinds: Vec<&str> = plan
        .elements
        .iter()
        .map(|element| element.element_type.as_str())
        .collect();
    for required in ["rectangle", "ellipse", "text", "arrow", "connector"] {
        assert!(kinds.contains(&required), "fixture includes {required}");
    }
    assert_eq!(plan.version.version_number, 1);
    assert_eq!(
        plan.version
            .elements_snapshot
            .as_array()
            .map(Vec::len)
            .unwrap_or(0),
        plan.elements.len()
    );
    let comment_target = plan
        .elements
        .iter()
        .find(|element| element.id == plan.comment.element_id);
    assert!(comment_target.is_some(), "comment points at a fixture element");
    assert_eq!(plan.collaborator.permission, "edit");
    assert_ne!(plan.collaborator.user_id, plan.board.created_by);
    assert!(!plan.comment.content.is_empty());
}

#[test]
fn fixture_rows_are_tenant_branch_scoped_deterministic_and_unique() {
    let first = plan();
    let second = plan();
    assert_eq!(first.rows(), second.rows(), "ids are deterministic");
    assert_eq!(
        first.board.id,
        canvas_fixture_id(&scope(), "board"),
        "board id uses the documented derivation"
    );
    let other_branch = FixtureScope::new(
        scope().org_id,
        Uuid::from_u128(0x4733_0000_0000_0000_0000_0000_0000_0099),
        scope().bot_id,
        scope().actor_id,
    );
    let other_org = FixtureScope::new(
        Uuid::from_u128(0x4733_0000_0000_0000_0000_0000_0000_0098),
        scope().branch_id,
        scope().bot_id,
        scope().actor_id,
    );
    assert_ne!(
        first.board.id,
        FixturePlan::build(other_branch, now()).board.id,
        "branch changes row ids"
    );
    assert_ne!(
        first.board.id,
        FixturePlan::build(other_org, now()).board.id,
        "org changes row ids"
    );

    let mut ids = BTreeSet::new();
    for (table, id) in first.rows() {
        assert!(!table.is_empty());
        assert!(!id.is_nil(), "fixture id is never nil");
        assert!(ids.insert(id), "fixture row ids are unique");
    }
    assert_eq!(ids.len(), first.rows().len());
}

#[test]
fn fixture_seed_is_idempotent_and_never_uses_a_nil_tenant() {
    let source = include_str!("seed.rs");
    assert!(
        source.matches("ON CONFLICT (id) DO NOTHING").count() >= 5,
        "every fixture insert must be idempotent"
    );
    for column in ["org_id", "branch_id", "bot_id"] {
        assert!(source.contains(column), "seed scopes by {column}");
    }
    assert!(!source.contains("Uuid::nil()"));
    assert!(source.contains("requires tenant, branch and bot ids"));
    let lowered = source.to_lowercase();
    for forbidden in ["password", "api_key", "secret", "bearer"] {
        assert!(
            !lowered.contains(forbidden),
            "fixture source mentions {forbidden}"
        );
    }
}

#[test]
fn sample_snapshot_decodes_as_version_input() {
    let plan = FixturePlan::build(sample_canvas_scope(), now());
    let elements: Vec<crate::VersionElement> =
        serde_json::from_value(plan.version.elements_snapshot).expect("valid initial version");
    assert_eq!(elements.len(), plan.elements.len());
    assert_eq!(elements[4].drawing.element_type, crate::ElementType::Connector);
    assert_eq!(plan.collaborator.user_id, SAMPLE_EDITOR);
    assert_ne!(plan.collaborator.user_id, plan.scope.actor_id);
}
