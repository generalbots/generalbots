//! Live organizational membership checks for growth-plan publication (#4297).
//!
//! Only Goals organization-unit tables are authoritative here. The draft's
//! copied unit and assignment data is checked against current rows at publish
//! time; no user or organization tables are consulted.

use super::types::GrowthPlanDraft;
use crate::goals_types::GoalsError;
use diesel::prelude::*;
use diesel::sql_types::{Text, Uuid as SqlUuid};
use diesel::PgConnection;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, QueryableByName)]
struct LiveUnit {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, QueryableByName)]
struct LiveMembership {
    #[diesel(sql_type = SqlUuid)]
    unit_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    user_id: Uuid,
    #[diesel(sql_type = Text)]
    role: String,
}

/// Return whether every included unit, copied lead, and assigned user in the
/// draft still has the required live Goals unit membership.
pub(super) fn valid(
    conn: &mut PgConnection,
    draft: &GrowthPlanDraft,
) -> Result<bool, GoalsError> {
    let units = diesel::sql_query(
        "SELECT id FROM okr_org_units WHERE org_id = $1 AND branch_id = $2",
    )
    .bind::<SqlUuid, _>(draft.org_id)
    .bind::<SqlUuid, _>(draft.branch_id)
    .load::<LiveUnit>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))?;

    let memberships = diesel::sql_query(
        "SELECT unit_id, user_id, role FROM okr_org_unit_members \
         WHERE org_id = $1 AND branch_id = $2",
    )
    .bind::<SqlUuid, _>(draft.org_id)
    .bind::<SqlUuid, _>(draft.branch_id)
    .load::<LiveMembership>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))?;

    Ok(validate_rows(draft, &units, &memberships))
}

fn validate_rows(
    draft: &GrowthPlanDraft,
    units: &[LiveUnit],
    memberships: &[LiveMembership],
) -> bool {
    let live_units: HashSet<Uuid> = units.iter().map(|unit| unit.id).collect();
    let mut roles: HashMap<(Uuid, Uuid), HashSet<&str>> = HashMap::new();
    for membership in memberships {
        roles.entry((membership.unit_id, membership.user_id))
            .or_default()
            .insert(membership.role.trim());
    }

    let has_member = |unit_id: Uuid, user_id: Uuid| {
        roles.get(&(unit_id, user_id)).is_some_and(|roles| {
            roles.contains("member") || roles.contains("lead")
        })
    };
    let has_lead = |unit_id: Uuid, user_id: Uuid| {
        roles.get(&(unit_id, user_id))
            .is_some_and(|roles| roles.contains("lead"))
    };

    if draft.org_units.iter().filter(|unit| unit.included).any(|unit| {
        !live_units.contains(&unit.id)
            || unit.lead_user_id.is_some_and(|lead| !has_lead(unit.id, lead))
    }) {
        return false;
    }

    // Objectives and their key-result owners must still belong to the unit
    // that will own the published record.
    for objective in &draft.objectives {
        if let (Some(unit_id), Some(owner_id)) = (objective.unit_id, objective.owner_id) {
            if !live_units.contains(&unit_id) || !has_member(unit_id, owner_id) {
                return false;
            }
        }
        if let Some(unit_id) = objective.unit_id {
            for owner_id in objective.key_results.iter().filter_map(|kr| kr.owner_id) {
                if !live_units.contains(&unit_id) || !has_member(unit_id, owner_id) {
                    return false;
                }
            }
        }
    }

    // Initiative sponsors are scoped to their listed teams. A sponsor must
    // remain a member of at least one team in the initiative.
    for initiative in draft.initiatives.iter().filter(|item| item.included) {
        if let Some(sponsor_id) = initiative.accountable_sponsor_id {
            let team_sponsor = initiative.team_ids.iter().any(|id| {
                live_units.contains(id) && has_member(*id, sponsor_id)
            });
            // Proposal generation falls back to the company lead when
            // all participating departments lack a lead.
            let company_fallback = !initiative.team_ids.is_empty()
                && initiative.team_ids.iter().all(|id| {
                    draft.org_units.iter().any(|u| u.id == *id && u.included && !u.restricted
                        && u.lead_user_id.is_none() && live_units.contains(id))
                        && !memberships.iter().any(|m| m.unit_id == *id && m.role == "lead")
                })
                && draft.org_units.iter().any(|u| u.kind == "company" && u.included
                    && u.lead_user_id == Some(sponsor_id) && has_lead(u.id, sponsor_id));
            if !team_sponsor && !company_fallback {
                return false;
            }
        }
    }

    for item in &draft.work_items {
        let Some(unit_id) = item.unit_id else { continue };
        if !live_units.contains(&unit_id) {
            return false;
        }
        // A shared initiative's sponsor is accountable across departments.
        // Their membership was verified above. Actual assignees still need
        // membership in the department performing this particular work.
        let sponsor = draft.initiatives.iter()
            .find(|i| i.included && Some(&i.item_key) == item.initiative_key.as_ref()
                && i.team_ids.contains(&unit_id))
            .and_then(|i| i.accountable_sponsor_id);
        if item.accountable_owner_id.is_some_and(|id| Some(id) != sponsor && !has_member(unit_id, id))
            || item.contributor_ids.iter().any(|user_id| !has_member(unit_id, *user_id))
            || item.assignment.as_ref().is_some_and(|a| !has_member(unit_id, a.user_id))
            || draft.assignment_preview.assignments.iter()
                .filter(|a| a.work_item_key == item.item_key)
                .any(|a| !has_member(unit_id, a.user_id))
        {
            return false;
        }
    }

    true
}

#[test]
fn stale_lead_or_unregistered_assignee_blocks_publication() {
    let mut draft = super::cascade_tests::sample_with_request(7, None, None).expect("sample");
    let units: Vec<_> = draft.org_units.iter().map(|unit| LiveUnit { id: unit.id }).collect();
    let mut members: Vec<_> = draft.org_units.iter().filter_map(|unit| {
        Some(LiveMembership {
            unit_id: unit.id,
            user_id: unit.lead_user_id?,
            role: "lead".into(),
        })
    }).collect();
    assert!(validate_rows(&draft, &units, &members));
    members[0].role = "member".into();
    assert!(!validate_rows(&draft, &units, &members));
    members[0].role = "lead".into();
    let work_item = draft.work_items.iter_mut().find(|item| item.unit_id.is_some()).expect("scoped work item");
    work_item.contributor_ids.push(Uuid::new_v4());
    assert!(!validate_rows(&draft, &units, &members));
}
