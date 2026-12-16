//! Group membership/ownership for pooled budgets (#3634).
//!
//! `/api/groups/:group/*` is gated to the Admin role, but the RBAC role does
//! not say *which* group: a tenant admin could read and rewrite another
//! tenant's budget, caps and usage. The path group is now authorized against
//! the caller's RBAC membership, the existing budget owner, or platform admin
//! (root-organization owner/admin). A denial answers the same `404` as a group
//! that has no budget, so neither existence nor tenant leaks.

use diesel::prelude::*;
use uuid::Uuid;

/// Pure decision table, testable without a database.
#[must_use]
pub(super) fn may_manage(
    owner: Uuid,
    caller: Uuid,
    is_member: bool,
    is_platform_admin: bool,
) -> bool {
    if is_platform_admin || is_member {
        return true;
    }
    !owner.is_nil() && owner == caller
}

#[derive(Debug, diesel::QueryableByName)]
struct AccessRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    owner: Uuid,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_member: bool,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_platform_admin: bool,
}

/// Resolves all three facts in one round trip and applies [`may_manage`].
pub(super) fn may_manage_group(
    conn: &mut PgConnection,
    group: &str,
    caller: Uuid,
) -> Result<bool, diesel::result::Error> {
    let row = diesel::sql_query(
        "SELECT \
             COALESCE((SELECT owner_id FROM group_budgets WHERE group_name = $1), \
                      '00000000-0000-0000-0000-000000000000'::uuid) AS owner, \
             EXISTS ( \
                 SELECT 1 FROM rbac_groups g \
                   JOIN rbac_user_groups ug ON ug.group_id = g.id \
                  WHERE g.name = $1 AND g.is_active = TRUE AND ug.user_id = $2 \
             ) AS is_member, \
             EXISTS ( \
                 SELECT 1 FROM organizations o \
                   JOIN user_organizations uo ON uo.org_id = o.id \
                  WHERE o.slug = 'default' AND uo.user_id = $2 \
                    AND lower(uo.role) IN ('owner', 'admin') \
             ) AS is_platform_admin",
    )
    .bind::<diesel::sql_types::Text, _>(group)
    .bind::<diesel::sql_types::Uuid, _>(caller)
    .get_result::<AccessRow>(conn)?;
    Ok(may_manage(
        row.owner,
        caller,
        row.is_member,
        row.is_platform_admin,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_member_of_the_group_may_manage_its_budget() {
        assert!(may_manage(Uuid::new_v4(), Uuid::new_v4(), true, false));
    }

    #[test]
    fn the_existing_budget_owner_keeps_access() {
        let owner = Uuid::new_v4();
        assert!(may_manage(owner, owner, false, false));
    }

    #[test]
    fn a_platform_admin_may_manage_any_group() {
        assert!(may_manage(Uuid::new_v4(), Uuid::new_v4(), false, true));
    }

    #[test]
    fn another_tenants_admin_is_denied() {
        assert!(!may_manage(Uuid::new_v4(), Uuid::new_v4(), false, false));
    }

    #[test]
    fn a_group_without_a_budget_is_denied_to_non_members() {
        assert!(!may_manage(Uuid::nil(), Uuid::new_v4(), false, false));
    }
}
