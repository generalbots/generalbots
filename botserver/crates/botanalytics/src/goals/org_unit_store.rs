//! Diesel access for the organization-unit registry (#3251).
//!
//! Thin and branch-scoped: every read starts from `(org_id, branch_id)`, so a
//! cross-tenant id is simply absent (the handler answers the typed 404). The
//! rules live in [`super::org_unit_rules`]; this module only loads and writes.

use super::org_unit_rules::{ActorScope, OrgUnitIndex};
use super::org_unit_types::{OrgUnitKind, OrgUnitMemberRecord, OrgUnitMemberRole, OrgUnitRecord};
use super::*;

#[derive(Debug, Clone)]
pub(crate) struct NewOrgUnit {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub kind: OrgUnitKind,
    pub name: String,
    pub slug: String,
}

/// Every unit of the workspace, ordered by kind then name so the client renders
/// a stable list and the index is built from one read.
pub(crate) fn load_units(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<OrgUnitRecord>, GoalsError> {
    okr_org_units::table
        .filter(okr_org_units::org_id.eq(org_id))
        .filter(okr_org_units::branch_id.eq(branch_id))
        .order(okr_org_units::kind.asc())
        .then_order_by(okr_org_units::name.asc())
        .load::<OrgUnitRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn find_unit(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    unit_id: Uuid,
) -> Result<Option<OrgUnitRecord>, GoalsError> {
    okr_org_units::table
        .find(unit_id)
        .filter(okr_org_units::org_id.eq(org_id))
        .filter(okr_org_units::branch_id.eq(branch_id))
        .first::<OrgUnitRecord>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))
}

/// The caller's memberships plus the tree, in two reads. `viewer_ids` carries
/// the verified e-mail alias too, so a directory account finds its memberships
/// under either id.
pub(crate) fn load_scope(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    user_id: Uuid,
    viewer_ids: &[Uuid],
    is_admin: bool,
) -> Result<ActorScope, GoalsError> {
    let units = load_units(conn, org_id, branch_id)?;
    let index = OrgUnitIndex::from_units(&units)?;
    let mut ids: Vec<Uuid> = viewer_ids.to_vec();
    ids.push(user_id);
    ids.sort_unstable();
    ids.dedup();
    let memberships = if ids.is_empty() {
        Vec::new()
    } else {
        okr_org_unit_members::table
            .filter(okr_org_unit_members::org_id.eq(org_id))
            .filter(okr_org_unit_members::branch_id.eq(branch_id))
            .filter(okr_org_unit_members::user_id.eq_any(&ids))
            .load::<OrgUnitMemberRecord>(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?
    };
    let mut lead_units = Vec::new();
    let mut member_units: Vec<Uuid> = Vec::new();
    for membership in memberships {
        member_units.push(membership.unit_id);
        if membership.role == OrgUnitMemberRole::Lead.as_str() {
            lead_units.push(membership.unit_id);
        }
    }
    lead_units.sort_unstable();
    lead_units.dedup();
    member_units.sort_unstable();
    member_units.dedup();
    Ok(ActorScope::new(
        user_id,
        is_admin,
        index,
        lead_units,
        member_units,
    ))
}

pub(crate) fn insert_unit(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    new_unit: &NewOrgUnit,
) -> Result<OrgUnitRecord, GoalsError> {
    let now = Utc::now();
    let record = OrgUnitRecord {
        id: new_unit.id,
        org_id,
        branch_id,
        parent_id: new_unit.parent_id,
        kind: new_unit.kind.as_str().to_string(),
        name: new_unit.name.clone(),
        slug: new_unit.slug.clone(),
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(okr_org_units::table)
        .values(&record)
        .execute(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(record)
}

pub(crate) fn update_unit(
    conn: &mut PgConnection,
    unit_id: Uuid,
    kind: OrgUnitKind,
    name: &str,
    slug: &str,
    parent_id: Option<Uuid>,
) -> Result<OrgUnitRecord, GoalsError> {
    let now = Utc::now();
    diesel::update(okr_org_units::table.find(unit_id))
        .set((
            okr_org_units::kind.eq(kind.as_str()),
            okr_org_units::name.eq(name),
            okr_org_units::slug.eq(slug),
            okr_org_units::parent_id.eq(parent_id),
            okr_org_units::updated_at.eq(now),
        ))
        .execute(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    okr_org_units::table
        .find(unit_id)
        .first::<OrgUnitRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn delete_unit(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    unit_id: Uuid,
) -> Result<usize, GoalsError> {
    diesel::delete(
        okr_org_units::table
            .find(unit_id)
            .filter(okr_org_units::org_id.eq(org_id))
            .filter(okr_org_units::branch_id.eq(branch_id)),
    )
    .execute(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

/// Direct children of a unit (any kind), used by the delete refusal.
pub(crate) fn child_ids(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    unit_id: Uuid,
) -> Result<Vec<Uuid>, GoalsError> {
    okr_org_units::table
        .filter(okr_org_units::org_id.eq(org_id))
        .filter(okr_org_units::branch_id.eq(branch_id))
        .filter(okr_org_units::parent_id.eq(unit_id))
        .select(okr_org_units::id)
        .order(okr_org_units::id.asc())
        .load::<Uuid>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

/// Objectives (live or archived) that still name the unit, so deleting the unit
/// would leave a dangling department/team reference.
pub(crate) fn objective_ids_referencing(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    unit_id: Uuid,
) -> Result<Vec<Uuid>, GoalsError> {
    okr_objectives::table
        .filter(okr_objectives::org_id.eq(org_id))
        .filter(okr_objectives::branch_id.eq(branch_id))
        .filter(
            okr_objectives::department_id
                .eq(unit_id)
                .or(okr_objectives::team_id.eq(unit_id)),
        )
        .select(okr_objectives::id)
        .order(okr_objectives::id.asc())
        .load::<Uuid>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn list_members(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    unit_id: Uuid,
) -> Result<Vec<OrgUnitMemberRecord>, GoalsError> {
    okr_org_unit_members::table
        .filter(okr_org_unit_members::org_id.eq(org_id))
        .filter(okr_org_unit_members::branch_id.eq(branch_id))
        .filter(okr_org_unit_members::unit_id.eq(unit_id))
        .order(okr_org_unit_members::role.asc())
        .then_order_by(okr_org_unit_members::user_id.asc())
        .load::<OrgUnitMemberRecord>(conn)
        .map_err(|error| GoalsError::Database(error.to_string()))
}

/// Set one user's role on a unit. A repeat is an update, never a duplicate row.
pub(crate) fn upsert_member(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    unit_id: Uuid,
    user_id: Uuid,
    role: OrgUnitMemberRole,
) -> Result<OrgUnitMemberRecord, GoalsError> {
    let now = Utc::now();
    let existing = okr_org_unit_members::table
        .filter(okr_org_unit_members::unit_id.eq(unit_id))
        .filter(okr_org_unit_members::user_id.eq(user_id))
        .select(okr_org_unit_members::id)
        .first::<Uuid>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    match existing {
        Some(id) => {
            diesel::update(okr_org_unit_members::table.find(id))
                .set((
                    okr_org_unit_members::role.eq(role.as_str()),
                    okr_org_unit_members::updated_at.eq(now),
                ))
                .execute(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?;
            okr_org_unit_members::table
                .find(id)
                .first::<OrgUnitMemberRecord>(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))
        }
        None => {
            let record = OrgUnitMemberRecord {
                id: Uuid::new_v4(),
                org_id,
                branch_id,
                unit_id,
                user_id,
                role: role.as_str().to_string(),
                created_at: now,
                updated_at: now,
            };
            diesel::insert_into(okr_org_unit_members::table)
                .values(&record)
                .execute(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?;
            Ok(record)
        }
    }
}

pub(crate) fn delete_member(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    unit_id: Uuid,
    user_id: Uuid,
) -> Result<usize, GoalsError> {
    diesel::delete(
        okr_org_unit_members::table
            .filter(okr_org_unit_members::org_id.eq(org_id))
            .filter(okr_org_unit_members::branch_id.eq(branch_id))
            .filter(okr_org_unit_members::unit_id.eq(unit_id))
            .filter(okr_org_unit_members::user_id.eq(user_id)),
    )
    .execute(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))
}
