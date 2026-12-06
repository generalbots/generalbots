//! Export and migration tests of the organization-unit slice (#3251).
//!
//! Kept apart from `org_unit_tests.rs` so both files stay under the size limit.
//! The export gate is the same pure visibility rule the list and the dashboard
//! use; the migration test only inspects the SQL text.

use super::org_unit_rules::{ActorScope, OrgUnitIndex};
use super::*;

const UP: &str = include_str!("../../../../migrations/6.9.27-goals-org-units/up.sql");
const DOWN: &str = include_str!("../../../../migrations/6.9.27-goals-org-units/down.sql");

fn objective(
    owner: u128,
    level: HierarchyLevel,
    department: Option<u128>,
    team: Option<u128>,
) -> ObjectiveRecord {
    let now = Utc::now();
    ObjectiveRecord {
        id: Uuid::from_u128(900),
        org_id: Uuid::from_u128(100),
        bot_id: Uuid::from_u128(101),
        owner_id: Uuid::from_u128(owner),
        parent_id: None,
        title: "Objective".to_string(),
        description: None,
        period: "q4-2026".to_string(),
        period_start: None,
        period_end: None,
        status: "draft".to_string(),
        progress: BigDecimal::from(0),
        visibility: "team".to_string(),
        weight: BigDecimal::from(1),
        tags: Vec::new(),
        created_at: now,
        updated_at: now,
        branch_id: Uuid::from_u128(200),
        archived_at: None,
        level: level.as_str().to_string(),
        department_id: department.map(Uuid::from_u128),
        team_id: team.map(Uuid::from_u128),
    }
}

fn member_scope(user: u128, member_of: u128) -> ActorScope {
    ActorScope::new(
        Uuid::from_u128(user),
        false,
        OrgUnitIndex::default(),
        Vec::new(),
        vec![Uuid::from_u128(member_of)],
    )
}

#[test]
fn export_honors_the_same_visibility_and_tenant_rules() {
    // A legacy unit-less team objective is branch-readable, so the membership
    // list is empty here: the gate still refuses a foreign tenant row.
    let member = member_scope(10, 3);
    let viewer = [Uuid::from_u128(10)];
    let own_team = objective(10, HierarchyLevel::Team, Some(2), Some(3));
    let sibling_team = objective(11, HierarchyLevel::Team, Some(2), Some(4));
    let visible_scope = ExportScope::Visible;
    assert!(super::export_scope::objective_in_export_scope(
        &own_team,
        visible_scope,
        &viewer,
        None,
        false,
        Uuid::from_u128(100),
        Uuid::from_u128(200),
        &member,
    ));
    // The actor carries no unit index, so a unit-scoped team objective of a
    // colleague is not in the visible set.
    assert!(!super::export_scope::objective_in_export_scope(
        &sibling_team,
        visible_scope,
        &viewer,
        None,
        false,
        Uuid::from_u128(100),
        Uuid::from_u128(200),
        &member,
    ));
    // Cross-tenant rows are refused before the visibility rule runs.
    assert!(!super::export_scope::objective_in_export_scope(
        &own_team,
        visible_scope,
        &viewer,
        None,
        false,
        Uuid::from_u128(999),
        Uuid::from_u128(200),
        &member,
    ));
    assert!(!super::export_scope::objective_in_export_scope(
        &own_team,
        visible_scope,
        &viewer,
        None,
        false,
        Uuid::from_u128(100),
        Uuid::from_u128(999),
        &member,
    ));
    // The organization scope is the admin widening: still tenant-gated.
    assert!(super::export_scope::objective_in_export_scope(
        &sibling_team,
        ExportScope::Organization,
        &viewer,
        None,
        false,
        Uuid::from_u128(100),
        Uuid::from_u128(200),
        &member,
    ));
}

#[test]
fn the_migration_creates_both_tables_reversibly() {
    assert!(UP.contains("CREATE TABLE IF NOT EXISTS okr_org_units"));
    assert!(UP.contains("CREATE TABLE IF NOT EXISTS okr_org_unit_members"));
    assert!(UP.contains("okr_org_units_slug_unique"));
    assert!(UP.contains("okr_org_units_company_unique"));
    assert!(UP.contains("okr_org_unit_members_role_check"));
    assert!(UP.contains("kind IN ('company', 'department', 'team')"));
    assert!(DOWN.contains("DROP TABLE IF EXISTS okr_org_unit_members"));
    assert!(DOWN.contains("DROP TABLE IF EXISTS okr_org_units"));
    // The registry never touches the objectives migration.
    assert!(!UP.contains("ALTER TABLE okr_objectives"));
    assert!(!DOWN.contains("okr_objectives"));
}
