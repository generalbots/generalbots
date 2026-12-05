//! Offline tests for the goals hierarchy (#3251).
//!
//! Every rule is a pure function, so the acceptance criteria are asserted
//! without a database:
//!
//! * the four levels parse strictly and an unknown label is a typed 422;
//! * level ↔ unit is validated (company owns no unit, department owns a
//!   department, team owns both);
//! * alignment is legal only where the parent's level/unit allows it — a
//!   company parent accepts every level, a department only its own
//!   department/team/individual, a team only its own team/individual, and an
//!   individual parent only its owner's individual objectives;
//! * the list filter parses `level`/`department_id`/`team_id` strictly;
//! * the tree groups roots by level, keeping every subtree whole;
//! * the archive cascade refuses a parent with an active child at any level.
//!
//! The migration is included by text too, so the column, its `individual`
//! default and the reversibility are part of the contract.

use super::*;
use crate::goals::archive::{decide_archive, ArchiveDecision};
use crate::goals_types::{AlignmentNode, ListObjectivesQuery, Objective, ObjectiveStatus,
    ScoreSource, StatusSource, Visibility};
use axum::response::IntoResponse;
use chrono::Utc;
use uuid::Uuid;

const UP: &str = include_str!("../../../../migrations/6.9.25-objective-hierarchy/up.sql");
const DOWN: &str = include_str!("../../../../migrations/6.9.25-objective-hierarchy/down.sql");

fn target(id: u128, level: HierarchyLevel, department: Option<u128>) -> HierarchyTarget {
    HierarchyTarget::new(
        Uuid::from_u128(id),
        level,
        department.map(Uuid::from_u128),
        None,
        Uuid::from_u128(99),
    )
}

fn reason_of(error: &GoalsError) -> String {
    match error {
        GoalsError::IllegalHierarchy { reason, .. } => (*reason).to_string(),
        other => format!("expected IllegalHierarchy, got {other}"),
    }
}

#[test]
fn the_four_levels_parse_and_an_unknown_label_is_a_typed_422() {
    for (label, level) in [
        ("company", HierarchyLevel::Company),
        ("department", HierarchyLevel::Department),
        ("team", HierarchyLevel::Team),
        ("individual", HierarchyLevel::Individual),
        ("  Company  ", HierarchyLevel::Company),
    ] {
        assert_eq!(HierarchyLevel::parse(label), Ok(level));
    }

    let error = HierarchyLevel::parse("division").unwrap_err();
    assert_eq!(reason_of(&error), REASON_UNKNOWN_LEVEL);
    assert_eq!(error.into_response().status().as_u16(), 422);
}

#[test]
fn the_level_unit_contract_is_typed() {
    let department = Some(Uuid::from_u128(1));
    let team = Some(Uuid::from_u128(2));

    // Company owns no unit.
    assert_eq!(
        reason_of(&validate_level_units(HierarchyLevel::Company, department, None, None)
            .unwrap_err()),
        REASON_UNIT_NOT_ALLOWED
    );
    assert!(validate_level_units(HierarchyLevel::Company, None, None, None).is_ok());

    // Department owns a department and no team.
    assert_eq!(
        reason_of(&validate_level_units(HierarchyLevel::Department, None, None, None).unwrap_err()),
        REASON_UNIT_REQUIRED
    );
    assert_eq!(
        reason_of(
            &validate_level_units(HierarchyLevel::Department, department, team, None).unwrap_err()
        ),
        REASON_UNIT_NOT_ALLOWED
    );
    assert!(validate_level_units(HierarchyLevel::Department, department, None, None).is_ok());

    // Team owns both, because the department rule must be decidable.
    assert_eq!(
        reason_of(&validate_level_units(HierarchyLevel::Team, department, None, None).unwrap_err()),
        REASON_UNIT_REQUIRED
    );
    assert!(validate_level_units(HierarchyLevel::Team, department, team, None).is_ok());

    // An individual objective is owner-based and may carry units as context.
    assert!(validate_level_units(HierarchyLevel::Individual, department, team, None).is_ok());
    assert!(validate_level_units(HierarchyLevel::Individual, None, None, None).is_ok());
}

#[test]
fn a_company_objective_aligns_from_any_level() {
    let company = target(1, HierarchyLevel::Company, None);
    for child in [
        target(2, HierarchyLevel::Company, None),
        target(3, HierarchyLevel::Department, Some(10)),
        target(4, HierarchyLevel::Team, Some(10)),
        target(5, HierarchyLevel::Individual, None),
    ] {
        assert!(check_alignment(&company, &child).is_ok());
    }
}

#[test]
fn a_department_objective_aligns_only_from_its_own_department() {
    let department = target(1, HierarchyLevel::Department, Some(10));
    assert!(check_alignment(&department, &target(2, HierarchyLevel::Department, Some(10))).is_ok());
    assert!(check_alignment(&department, &target(3, HierarchyLevel::Team, Some(10))).is_ok());
    assert!(check_alignment(&department, &target(4, HierarchyLevel::Individual, Some(10))).is_ok());

    // Another department, a company child and a missing unit are all refused.
    assert_eq!(
        reason_of(
            &check_alignment(&department, &target(5, HierarchyLevel::Team, Some(20))).unwrap_err()
        ),
        REASON_CROSS_DEPARTMENT
    );
    assert_eq!(
        reason_of(
            &check_alignment(&department, &target(6, HierarchyLevel::Individual, None)).unwrap_err()
        ),
        REASON_CROSS_DEPARTMENT
    );
    assert_eq!(
        reason_of(
            &check_alignment(&department, &target(7, HierarchyLevel::Company, None)).unwrap_err()
        ),
        REASON_CROSS_LEVEL
    );
}

#[test]
fn a_team_objective_aligns_only_from_its_own_team() {
    let team = target(1, HierarchyLevel::Team, Some(10));
    let mut same_team = target(2, HierarchyLevel::Team, Some(10));
    same_team.team_id = Some(Uuid::from_u128(50));
    let mut other_team = target(3, HierarchyLevel::Team, Some(10));
    other_team.team_id = Some(Uuid::from_u128(51));
    let mut individual = target(4, HierarchyLevel::Individual, Some(10));
    individual.team_id = Some(Uuid::from_u128(50));

    let parent = HierarchyTarget {
        team_id: Some(Uuid::from_u128(50)),
        ..team
    };
    assert!(check_alignment(&parent, &same_team).is_ok());
    assert!(check_alignment(&parent, &individual).is_ok());
    assert_eq!(
        reason_of(&check_alignment(&parent, &other_team).unwrap_err()),
        REASON_CROSS_TEAM
    );
    assert_eq!(
        reason_of(
            &check_alignment(&parent, &target(5, HierarchyLevel::Department, Some(10))).unwrap_err()
        ),
        REASON_CROSS_LEVEL
    );
}

#[test]
fn an_individual_objective_aligns_only_from_its_owner() {
    let parent = HierarchyTarget::new(
        Uuid::from_u128(1),
        HierarchyLevel::Individual,
        None,
        None,
        Uuid::from_u128(7),
    );
    let own = HierarchyTarget::new(
        Uuid::from_u128(2),
        HierarchyLevel::Individual,
        None,
        None,
        Uuid::from_u128(7),
    );
    let other = HierarchyTarget::new(
        Uuid::from_u128(3),
        HierarchyLevel::Individual,
        None,
        None,
        Uuid::from_u128(8),
    );
    assert!(check_alignment(&parent, &own).is_ok());
    assert_eq!(
        reason_of(&check_alignment(&parent, &other).unwrap_err()),
        REASON_CROSS_OWNER
    );
    assert_eq!(
        reason_of(
            &check_alignment(&parent, &target(4, HierarchyLevel::Team, None)).unwrap_err()
        ),
        REASON_CROSS_LEVEL
    );
}

#[test]
fn a_child_cannot_be_its_parent() {
    let node = target(1, HierarchyLevel::Company, None);
    let error = check_alignment(&node, &node).unwrap_err();
    assert_eq!(reason_of(&error), REASON_SELF_PARENT);
    assert_eq!(error.into_response().status().as_u16(), 422);
}

#[test]
fn demoting_a_parent_rejects_the_edges_it_can_no_longer_hold() {
    // A company objective with a department child that is demoted to a team:
    // the child no longer fits, so the write must be refused.
    let department_child = target(2, HierarchyLevel::Department, Some(20));
    let demoted = target(1, HierarchyLevel::Team, Some(10));
    assert_eq!(
        reason_of(&check_alignment(&demoted, &department_child).unwrap_err()),
        REASON_CROSS_LEVEL
    );
}

#[test]
fn the_list_filter_parses_level_and_units() {
    // `unwrap_or_default` (not `expect`): a parse failure leaves every filter
    // empty, so the assertions below fail instead of hiding it.
    let query: ListObjectivesQuery = serde_urlencoded::from_str(
        "level=team&department_id=00000000-0000-0000-0000-00000000000a&team_id=00000000-0000-0000-0000-00000000000b",
    )
    .unwrap_or_default();
    assert_eq!(query.level.as_deref(), Some("team"));
    assert_eq!(query.department_id, Some(Uuid::from_u128(10)));
    assert_eq!(query.team_id, Some(Uuid::from_u128(11)));

    let filter = HierarchyFilter::from_query(&HierarchyQuery {
        level: query.level.clone(),
        department_id: query.department_id,
        team_id: query.team_id,
    })
    .unwrap_or_default();
    assert_eq!(filter.level, Some(HierarchyLevel::Team));
    assert_eq!(filter.level_text().as_deref(), Some("team"));
    assert_eq!(filter.department_id, Some(Uuid::from_u128(10)));

    let invalid = HierarchyFilter::from_query(&HierarchyQuery {
        level: Some("division".to_string()),
        department_id: None,
        team_id: None,
    })
    .unwrap_err();
    assert_eq!(reason_of(&invalid), REASON_UNKNOWN_LEVEL);
}

#[test]
fn the_tree_is_grouped_by_level() {
    let company = node(1, HierarchyLevel::Company, None);
    let department = node(2, HierarchyLevel::Department, None);
    let team = node(3, HierarchyLevel::Team, None);
    let individual = node(4, HierarchyLevel::Individual, None);

    let hierarchy = group_forest_by_level(vec![
        AlignmentNode {
            children: vec![department.clone()],
            ..company.clone()
        },
        team,
        individual,
    ]);

    assert_eq!(hierarchy.levels.len(), 4, "all four sections are present");
    let levels: Vec<HierarchyLevel> = hierarchy.levels.iter().map(|group| group.level).collect();
    assert_eq!(
        levels,
        vec![
            HierarchyLevel::Company,
            HierarchyLevel::Department,
            HierarchyLevel::Team,
            HierarchyLevel::Individual
        ]
    );
    let top = &hierarchy.levels[0].objectives;
    assert_eq!(top.len(), 1);
    assert_eq!(top[0].children.len(), 1, "the subtree travels with its root");
    assert!(hierarchy.levels[1].objectives.is_empty());
    assert_eq!(hierarchy.levels[2].objectives.len(), 1);
    assert_eq!(hierarchy.levels[3].objectives.len(), 1);
}

#[test]
fn archiving_a_parent_is_refused_across_levels() {
    let now = Utc::now();
    // The rule is the same edge rule as #3249: an active child of any level
    // blocks its parent's archive (company → department → team → individual).
    for child in [2_u128, 3, 4] {
        assert_eq!(
            decide_archive(None, &[Uuid::from_u128(child)]),
            ArchiveDecision::BlockedByActiveChildren(vec![Uuid::from_u128(child)])
        );
    }
    assert_eq!(
        decide_archive(Some(now), &[Uuid::from_u128(2)]),
        ArchiveDecision::AlreadyArchived
    );
}

#[test]
fn the_migration_adds_a_defaulted_level_without_reassigning_rows() {
    assert!(
        UP.contains("ADD COLUMN IF NOT EXISTS level VARCHAR(20) NOT NULL DEFAULT 'individual'"),
        "the level must default to individual for every existing row"
    );
    assert!(
        UP.contains("ADD COLUMN IF NOT EXISTS department_id UUID")
            && UP.contains("ADD COLUMN IF NOT EXISTS team_id UUID"),
        "both unit columns must be nullable: pre-hierarchy rows have no unit"
    );
    assert!(
        UP.contains("okr_objectives_level_check") && UP.contains("okr_objectives_unit_check"),
        "the database mirrors the Rust level/unit contract"
    );
    for forbidden in ["UPDATE okr_objectives", "DELETE FROM", "TRUNCATE", "DROP TABLE"] {
        assert!(
            !UP.contains(forbidden),
            "the migration must not reassign or delete rows ({forbidden})"
        );
    }
    for dropped in ["DROP COLUMN IF EXISTS level", "DROP COLUMN IF EXISTS department_id",
        "DROP COLUMN IF EXISTS team_id"] {
        assert!(DOWN.contains(dropped), "down.sql must drop {dropped}");
    }
}

fn node(id: u128, level: HierarchyLevel, parent_id: Option<u128>) -> AlignmentNode {
    let now = Utc::now();
    AlignmentNode {
        objective: Objective {
            id: Uuid::from_u128(id),
            organization_id: Uuid::nil(),
            owner_id: Uuid::from_u128(99),
            owner_name: None,
            parent_id: parent_id.map(Uuid::from_u128),
            title: format!("objective {id}"),
            description: String::new(),
            period: "q4-2026".to_string(),
            period_start: None,
            period_end: None,
            status: ObjectiveStatus::Active,
            progress: 0.0,
            visibility: Visibility::Team,
            weight: 1.0,
            tags: Vec::new(),
            created_at: now,
            updated_at: now,
            archived_at: None,
            level,
            department_id: Some(Uuid::from_u128(10)),
            team_id: Some(Uuid::from_u128(50)),
            score: 0.0,
            score_source: ScoreSource::Derived,
            status_source: StatusSource::Derived,
            pace: None,
            grade: None,
        },
        key_results: Vec::new(),
        children: Vec::new(),
    }
}
