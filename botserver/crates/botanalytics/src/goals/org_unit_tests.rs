//! Pure tests of the organization-unit registry, its RBAC and the unit-aware
//! visibility (#3251).
//!
//! No database: every rule takes records and an index, so the contract is
//! asserted directly. The migration test only inspects the SQL text.

use super::org_unit_rules::{
    can_create_objective, can_edit_objective, decide_unit_delete, objective_visible_in_scope,
    slug_from_name, validate_parent_kind, validate_unit_name, validate_unit_references,
    validate_unit_slug, would_create_cycle, ActorScope, OrgUnitIndex,
};
use super::org_unit_types::{OrgUnitKind, OrgUnitRecord};
use super::*;

fn unit(id: u128, parent: Option<u128>, kind: OrgUnitKind) -> OrgUnitRecord {
    let now = Utc::now();
    OrgUnitRecord {
        id: Uuid::from_u128(id),
        org_id: Uuid::from_u128(100),
        branch_id: Uuid::from_u128(200),
        parent_id: parent.map(Uuid::from_u128),
        kind: kind.as_str().to_string(),
        name: format!("unit-{id}"),
        slug: format!("unit-{id}"),
        created_at: now,
        updated_at: now,
    }
}

/// company 1 → department 2 → team 3, team 4; department 5 → team 6.
fn tree() -> Vec<OrgUnitRecord> {
    vec![
        unit(1, None, OrgUnitKind::Company),
        unit(2, Some(1), OrgUnitKind::Department),
        unit(3, Some(2), OrgUnitKind::Team),
        unit(4, Some(2), OrgUnitKind::Team),
        unit(5, Some(1), OrgUnitKind::Department),
        unit(6, Some(5), OrgUnitKind::Team),
    ]
}

fn index() -> OrgUnitIndex {
    match OrgUnitIndex::from_units(&tree()) {
        Ok(index) => index,
        Err(_) => OrgUnitIndex::default(),
    }
}

fn actor(user: u128, admin: bool, leads: &[u128], member_of: &[u128]) -> ActorScope {
    ActorScope::new(
        Uuid::from_u128(user),
        admin,
        index(),
        leads.iter().map(|id| Uuid::from_u128(*id)).collect(),
        member_of.iter().map(|id| Uuid::from_u128(*id)).collect(),
    )
}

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

#[test]
fn kinds_parse_strictly_and_rank_in_tree_order() {
    assert_eq!(OrgUnitKind::parse("company"), Ok(OrgUnitKind::Company));
    assert_eq!(
        OrgUnitKind::parse(" Department "),
        Ok(OrgUnitKind::Department)
    );
    assert_eq!(OrgUnitKind::parse("TEAM"), Ok(OrgUnitKind::Team));
    assert_eq!(
        OrgUnitKind::parse("division"),
        Err(GoalsError::OrgUnitInvalid {
            reason: "unknown_kind",
            field: "kind",
        })
    );
    assert!(OrgUnitKind::Company.rank() < OrgUnitKind::Department.rank());
    assert!(OrgUnitKind::Department.rank() < OrgUnitKind::Team.rank());
}

#[test]
fn name_and_slug_contract_is_typed() {
    assert_eq!(validate_unit_name("  Finance  "), Ok("Finance".to_string()));
    assert_eq!(
        validate_unit_name("   "),
        Err(GoalsError::OrgUnitInvalid {
            reason: "name_required",
            field: "name",
        })
    );
    assert_eq!(
        validate_unit_slug(" Customer-Success "),
        Ok("customer-success".to_string())
    );
    for invalid in [
        "a",
        "-lead",
        "lead-",
        "two--dashes",
        "has space",
        "accent-é",
    ] {
        assert!(
            validate_unit_slug(invalid).is_err(),
            "{invalid} must be refused"
        );
    }
    assert_eq!(
        slug_from_name("Customer Success Team"),
        "customer-success-team"
    );
    assert_eq!(slug_from_name("  R&D  "), "r-d");
    assert_eq!(slug_from_name("??"), "unit");
}

#[test]
fn parent_kind_must_be_above_the_child() {
    let company = (Uuid::from_u128(1), OrgUnitKind::Company);
    let department = (Uuid::from_u128(2), OrgUnitKind::Department);
    let team = (Uuid::from_u128(3), OrgUnitKind::Team);
    assert_eq!(validate_parent_kind(OrgUnitKind::Company, None), Ok(()));
    assert!(validate_parent_kind(OrgUnitKind::Company, Some(company)).is_err());
    assert!(validate_parent_kind(OrgUnitKind::Department, None).is_err());
    assert_eq!(
        validate_parent_kind(OrgUnitKind::Department, Some(company)),
        Ok(())
    );
    assert_eq!(
        validate_parent_kind(OrgUnitKind::Team, Some(department)),
        Ok(())
    );
    // Any higher kind is `above`, but a same/lower kind is not.
    assert_eq!(
        validate_parent_kind(OrgUnitKind::Team, Some(company)),
        Ok(())
    );
    assert!(validate_parent_kind(OrgUnitKind::Department, Some(team)).is_err());
    assert!(validate_parent_kind(OrgUnitKind::Team, Some(team)).is_err());
}

#[test]
fn a_reparent_can_never_close_a_cycle() {
    let index = index();
    // Moving department 2 under its own team 3 would close 2 → 3 → 2.
    assert!(would_create_cycle(
        &index,
        Uuid::from_u128(2),
        Uuid::from_u128(3)
    ));
    // Moving a unit under itself is refused too.
    assert!(would_create_cycle(
        &index,
        Uuid::from_u128(2),
        Uuid::from_u128(2)
    ));
    // Moving team 3 under department 5 is legal.
    assert!(!would_create_cycle(
        &index,
        Uuid::from_u128(3),
        Uuid::from_u128(5)
    ));
    assert_eq!(index.subtree_of(Uuid::from_u128(2)).len(), 3);
    assert!(index.is_ancestor_or_self(Uuid::from_u128(1), Uuid::from_u128(3)));
    assert!(!index.is_ancestor_or_self(Uuid::from_u128(2), Uuid::from_u128(6)));
}

#[test]
fn delete_is_refused_while_children_or_objectives_reference_the_unit() {
    let child = Uuid::from_u128(3);
    let objective_id = Uuid::from_u128(900);
    assert_eq!(
        decide_unit_delete(&[child], &[]),
        Err(GoalsError::OrgUnitConflict {
            reason: "unit_has_children",
            blockers: vec![child],
        })
    );
    assert_eq!(
        decide_unit_delete(&[], &[objective_id]),
        Err(GoalsError::OrgUnitConflict {
            reason: "unit_has_objectives",
            blockers: vec![objective_id],
        })
    );
    assert_eq!(decide_unit_delete(&[], &[]), Ok(()));
}

#[test]
fn a_team_objective_must_sit_inside_its_department() {
    let index = index();
    assert_eq!(
        validate_unit_references(&index, Some(Uuid::from_u128(2)), Some(Uuid::from_u128(3))),
        Ok(())
    );
    assert_eq!(
        validate_unit_references(&index, Some(Uuid::from_u128(5)), Some(Uuid::from_u128(3))),
        Err(GoalsError::OrgUnitInvalid {
            reason: "unit_department",
            field: "team_id",
        })
    );
    assert_eq!(
        validate_unit_references(&index, Some(Uuid::from_u128(77)), None),
        Err(GoalsError::OrgUnitInvalid {
            reason: "unit_not_found",
            field: "department_id",
        })
    );
    assert_eq!(
        validate_unit_references(&index, Some(Uuid::from_u128(3)), None),
        Err(GoalsError::OrgUnitInvalid {
            reason: "unit_kind",
            field: "department_id",
        })
    );
}

#[test]
fn a_lead_may_create_only_inside_their_subtree() {
    let department_lead = actor(10, false, &[2], &[2]);
    assert_eq!(
        can_create_objective(
            &department_lead,
            HierarchyLevel::Team,
            Some(Uuid::from_u128(2)),
            Some(Uuid::from_u128(3))
        ),
        Ok(())
    );
    assert_eq!(
        can_create_objective(
            &department_lead,
            HierarchyLevel::Department,
            Some(Uuid::from_u128(2)),
            None
        ),
        Ok(())
    );
    // Team 6 belongs to another department, so it is outside the subtree.
    assert_eq!(
        can_create_objective(
            &department_lead,
            HierarchyLevel::Team,
            Some(Uuid::from_u128(5)),
            Some(Uuid::from_u128(6))
        ),
        Err(GoalsError::OrgUnitForbidden {
            reason: "outside_unit_subtree",
        })
    );
    // A company objective needs the company admin role, never a lead.
    assert_eq!(
        can_create_objective(&department_lead, HierarchyLevel::Company, None, None),
        Err(GoalsError::OrgUnitForbidden {
            reason: "company_admin_required",
        })
    );
    let admin = actor(11, true, &[], &[]);
    assert_eq!(
        can_create_objective(&admin, HierarchyLevel::Company, None, None),
        Ok(())
    );
}

#[test]
fn a_member_may_edit_only_their_own_individual_objective_or_a_led_subtree() {
    let member = actor(10, false, &[], &[3]);
    let own = objective(10, HierarchyLevel::Individual, Some(2), Some(3));
    assert_eq!(can_edit_objective(&member, &own), Ok(()));

    let colleague = objective(11, HierarchyLevel::Individual, Some(2), Some(3));
    assert_eq!(
        can_edit_objective(&member, &colleague),
        Err(GoalsError::NotOwner {
            objective_id: Uuid::from_u128(900),
        })
    );

    // A team lead edits the team objective but not a sibling team's one.
    let team_lead = actor(12, false, &[3], &[3]);
    let team_objective = objective(11, HierarchyLevel::Team, Some(2), Some(3));
    assert_eq!(can_edit_objective(&team_lead, &team_objective), Ok(()));
    let sibling_objective = objective(11, HierarchyLevel::Team, Some(2), Some(4));
    assert_eq!(
        can_edit_objective(&team_lead, &sibling_objective),
        Err(GoalsError::OrgUnitForbidden {
            reason: "outside_unit_subtree",
        })
    );

    // A company objective is always admin-only.
    let company = objective(10, HierarchyLevel::Company, None, None);
    assert_eq!(
        can_edit_objective(&team_lead, &company),
        Err(GoalsError::OrgUnitForbidden {
            reason: "company_admin_required",
        })
    );
}

#[test]
fn a_department_tree_is_visible_to_its_subtree_members() {
    let team_member = actor(10, false, &[], &[3]);
    let viewer = [Uuid::from_u128(10)];
    let department_objective = objective(11, HierarchyLevel::Department, Some(2), None);
    assert!(objective_visible_in_scope(
        &team_member,
        "team",
        department_objective.owner_id,
        department_objective.department_id,
        department_objective.team_id,
        &viewer,
    ));
    let own_team = objective(11, HierarchyLevel::Team, Some(2), Some(3));
    assert!(objective_visible_in_scope(
        &team_member,
        "team",
        own_team.owner_id,
        own_team.department_id,
        own_team.team_id,
        &viewer,
    ));
    let sibling_team = objective(11, HierarchyLevel::Team, Some(2), Some(4));
    assert!(!objective_visible_in_scope(
        &team_member,
        "team",
        sibling_team.owner_id,
        sibling_team.department_id,
        sibling_team.team_id,
        &viewer,
    ));
    // Organization visibility is every member of the workspace.
    assert!(objective_visible_in_scope(
        &team_member,
        "organization",
        sibling_team.owner_id,
        sibling_team.department_id,
        sibling_team.team_id,
        &viewer,
    ));
    // A unit-less team objective keeps the pre-hierarchy branch-readable rule.
    let legacy = objective(11, HierarchyLevel::Individual, None, None);
    assert!(objective_visible_in_scope(
        &team_member,
        "team",
        legacy.owner_id,
        legacy.department_id,
        legacy.team_id,
        &viewer,
    ));
}

#[test]
fn private_is_owner_only_even_for_admins() {
    let member = actor(10, false, &[], &[3]);
    let viewer = [Uuid::from_u128(10)];
    let colleague_objective = objective(11, HierarchyLevel::Team, Some(2), Some(3));
    assert!(!objective_visible_in_scope(
        &member,
        "private",
        colleague_objective.owner_id,
        colleague_objective.department_id,
        colleague_objective.team_id,
        &viewer,
    ));
    let own_objective = objective(10, HierarchyLevel::Team, Some(2), Some(3));
    assert!(objective_visible_in_scope(
        &member,
        "private",
        own_objective.owner_id,
        own_objective.department_id,
        own_objective.team_id,
        &viewer,
    ));
    let admin = actor(12, true, &[], &[]);
    assert!(!objective_visible_in_scope(
        &admin,
        "private",
        colleague_objective.owner_id,
        colleague_objective.department_id,
        colleague_objective.team_id,
        &[Uuid::from_u128(12)],
    ));
    let admin_own = objective(12, HierarchyLevel::Team, Some(2), Some(3));
    assert!(objective_visible_in_scope(
        &admin,
        "private",
        admin_own.owner_id,
        admin_own.department_id,
        admin_own.team_id,
        &[Uuid::from_u128(12)],
    ));
    // An admin still keeps oversight of non-private rows.
    assert!(objective_visible_in_scope(
        &admin,
        "team",
        colleague_objective.owner_id,
        colleague_objective.department_id,
        colleague_objective.team_id,
        &[Uuid::from_u128(12)],
    ));
}
