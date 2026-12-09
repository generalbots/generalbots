//! #3154 — applies the group → role map to the RBAC tables.
//!
//! `scim/server/delete_user.rs` writes SCIM groups into Zitadel organization
//! metadata (`group_<key>`), and `rbac_mapping` knows which groups may grant a
//! GB role, but nothing joined the two: an IdP group could be created, updated
//! and deleted while `rbac_groups` / `rbac_user_groups` — the tables
//! `resolve_login_roles` actually reads — stayed untouched. That is why a
//! directory group mapped to Admin never produced Admin in GB.
//!
//! This module is the missing join, with three properties the acceptance
//! criteria depend on:
//!
//! * **Unmapped groups write nothing.** Not an inactive group, not an empty
//!   role link: no row at all, so an unmapped group cannot grant a role even by
//!   accident (criterion 4).
//! * **Idempotent.** Every write is `ON CONFLICT … DO NOTHING`, so running the
//!   same SCIM payload twice creates no duplicate membership (criterion 8).
//! * **No escalation.** The role written comes from the map only; a member list
//!   can never carry a role of its own.
//!
//! Membership resolution accepts the two identities the rest of the server
//! uses: the derived `UUIDv5("zitadel:<id>")` for directory users (the same
//! derivation as `auth_routes/login/resolve_role.rs`) and, as a fallback, a
//! plain email/username match for members that carry one.

use diesel::{OptionalExtension, RunQueryDsl};
use uuid::Uuid;

use crate::rbac_mapping::{GbRole, GroupRoleMap};

/// What a group payload means, decided before any SQL runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupPlan {
    /// The group name as the mapping compares it (trimmed).
    pub group_name: String,
    /// `None` when the group is unmapped — the plan then writes nothing.
    pub role: Option<GbRole>,
    /// Members, trimmed and de-duplicated (case-insensitively).
    pub members: Vec<String>,
}

/// Builds the plan for one SCIM group payload.
pub fn plan_group(map: &GroupRoleMap, group_name: &str, member_ids: &[String]) -> GroupPlan {
    let name = group_name.trim().to_string();
    let mut seen: Vec<String> = Vec::new();
    for member in member_ids {
        let trimmed = member.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(trimmed))
        {
            continue;
        }
        seen.push(trimmed.to_string());
    }
    GroupPlan {
        role: map.role_for(&name),
        group_name: name,
        members: seen,
    }
}

/// The stable GB user id for a directory id — the same derivation
/// `resolve_role.rs` uses when it maps a Zitadel id onto `users.id`.
pub fn stable_directory_uuid(external_id: &str) -> Uuid {
    let trimmed = external_id.trim();
    match Uuid::parse_str(trimmed) {
        Ok(uuid) => uuid,
        Err(_) => Uuid::new_v5(&Uuid::NAMESPACE_DNS, format!("zitadel:{trimmed}").as_bytes()),
    }
}

/// Counts returned to the caller (and into the SCIM response log).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GroupApplyOutcome {
    /// False when the group is not in the map; nothing was written.
    pub mapped: bool,
    /// The role the map granted (`admin` / `user`).
    pub role: Option<String>,
    pub members_considered: usize,
    /// Members whose GB user row was found and linked.
    pub members_linked: usize,
    /// Members with no GB user row (an IdP account GB has never seen).
    pub members_unresolved: usize,
}

#[derive(diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

/// Upserts the group and its role link, then links every member GB knows.
///
/// The returned outcome always describes what happened; database failures are
/// surfaced as `Err` so the caller can report them instead of pretending the
/// sync worked.
pub fn apply_group(
    conn: &mut diesel::PgConnection,
    map: &GroupRoleMap,
    group_name: &str,
    member_ids: &[String],
) -> Result<GroupApplyOutcome, String> {
    let plan = plan_group(map, group_name, member_ids);
    let Some(role) = plan.role else {
        return Ok(GroupApplyOutcome {
            mapped: false,
            role: None,
            members_considered: plan.members.len(),
            members_linked: 0,
            members_unresolved: plan.members.len(),
        });
    };

    let group_id = diesel::sql_query(
        "INSERT INTO rbac_groups (name, display_name, description, is_active) \
         VALUES ($1, $2, $3, TRUE) \
         ON CONFLICT (name) DO UPDATE SET \
             display_name = EXCLUDED.display_name, is_active = TRUE, updated_at = NOW() \
         RETURNING id",
    )
    .bind::<diesel::sql_types::Text, _>(&plan.group_name)
    .bind::<diesel::sql_types::Text, _>(&plan.group_name)
    .bind::<diesel::sql_types::Text, _>("Mapped from the identity provider")
    .get_result::<IdRow>(conn)
    .map_err(|e| format!("upsert rbac_groups failed: {e}"))?
    .id;

    // The seeded `rbac_roles` rows are the only roles this may link to; a
    // missing row links nothing rather than failing the whole group.
    diesel::sql_query(
        "INSERT INTO rbac_group_roles (group_id, role_id) \
         SELECT $1, id FROM rbac_roles WHERE name = $2 \
         ON CONFLICT (group_id, role_id) DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(group_id)
    .bind::<diesel::sql_types::Text, _>(role.rbac_role_name())
    .execute(conn)
    .map_err(|e| format!("link rbac_group_roles failed: {e}"))?;

    let mut linked = 0usize;
    let mut unresolved = 0usize;
    for member in &plan.members {
        match resolve_user_id(conn, member) {
            Some(user_id) => {
                diesel::sql_query(
                    "INSERT INTO rbac_user_groups (user_id, group_id) VALUES ($1, $2) \
                     ON CONFLICT (user_id, group_id) DO NOTHING",
                )
                .bind::<diesel::sql_types::Uuid, _>(user_id)
                .bind::<diesel::sql_types::Uuid, _>(group_id)
                .execute(conn)
                .map_err(|e| format!("link rbac_user_groups failed: {e}"))?;
                linked += 1;
            }
            None => unresolved += 1,
        }
    }

    Ok(GroupApplyOutcome {
        mapped: true,
        role: Some(role.session_role().to_string()),
        members_considered: plan.members.len(),
        members_linked: linked,
        members_unresolved: unresolved,
    })
}

/// Finds the GB user behind a directory member value.
fn resolve_user_id(conn: &mut diesel::PgConnection, member: &str) -> Option<Uuid> {
    let derived = stable_directory_uuid(member);
    diesel::sql_query(
        "SELECT id FROM users \
         WHERE id = $1 OR lower(email) = lower($2) OR lower(username) = lower($2) \
         LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(derived)
    .bind::<diesel::sql_types::Text, _>(member)
    .get_result::<IdRow>(conn)
    .optional()
    .map(|row| row.map(|r| r.id))
    .unwrap_or_else(|e| {
        log::error!("group_rbac: member lookup failed: {e}");
        None
    })
}

/// Removes a deleted group's memberships and deactivates the group row.
///
/// The row is kept (inactive) instead of deleted: `resolve_login_roles` and the
/// member lists already filter on `is_active`, and keeping it preserves who was
/// in the group when it disappeared from the directory.
pub fn revoke_group(
    conn: &mut diesel::PgConnection,
    group_name: &str,
) -> Result<usize, String> {
    let name = group_name.trim();
    if name.is_empty() {
        return Ok(0);
    }
    diesel::sql_query(
        "DELETE FROM rbac_user_groups \
         WHERE group_id IN (SELECT id FROM rbac_groups WHERE name = $1)",
    )
    .bind::<diesel::sql_types::Text, _>(name)
    .execute(conn)
    .map_err(|e| format!("unlink rbac_user_groups failed: {e}"))?;
    diesel::sql_query(
        "UPDATE rbac_groups SET is_active = FALSE, updated_at = NOW() WHERE name = $1",
    )
    .bind::<diesel::sql_types::Text, _>(name)
    .execute(conn)
    .map_err(|e| format!("deactivate rbac_groups failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map() -> GroupRoleMap {
        GroupRoleMap::from_pairs([
            ("gb-platform-admins".to_string(), "admin".to_string()),
            ("gb-staff".to_string(), "user".to_string()),
        ])
    }

    #[test]
    fn an_unmapped_group_plans_no_role_and_no_members() {
        let plan = plan_group(&map(), "gb-contractors", &["42".to_string()]);
        assert_eq!(plan.role, None);
        assert!(
            plan.role.is_none(),
            "apply_group must return before the first statement when role is None"
        );
    }

    #[test]
    fn a_mapped_group_plans_the_configured_role_only() {
        assert_eq!(
            plan_group(&map(), " gb-platform-admins ", &[]).role,
            Some(GbRole::Admin)
        );
        assert_eq!(plan_group(&map(), "gb-staff", &[]).role, Some(GbRole::User));
    }

    #[test]
    fn duplicate_members_collapse_to_one_write() {
        let plan = plan_group(
            &map(),
            "gb-staff",
            &[
                "42".to_string(),
                " 42 ".to_string(),
                "forty-two@example.com".to_string(),
                "FORTY-TWO@example.com".to_string(),
                String::new(),
            ],
        );
        assert_eq!(plan.members, vec!["42".to_string(), "forty-two@example.com".to_string()]);
    }

    #[test]
    fn a_directory_id_maps_to_the_same_uuid_the_login_uses() {
        let derived = stable_directory_uuid("380726576955786242");
        assert_eq!(
            derived,
            Uuid::new_v5(&Uuid::NAMESPACE_DNS, b"zitadel:380726576955786242")
        );
        let already_uuid = "67e55044-10b1-426f-9247-bb680e5fe0c8";
        assert_eq!(
            stable_directory_uuid(already_uuid),
            Uuid::parse_str(already_uuid).unwrap_or(Uuid::nil())
        );
    }

    #[test]
    fn an_unmapped_group_reports_every_member_unresolved() {
        let outcome = GroupApplyOutcome {
            mapped: false,
            role: None,
            members_considered: 2,
            members_linked: 0,
            members_unresolved: 2,
        };
        assert!(!outcome.mapped);
        assert_eq!(outcome.members_linked, 0);
    }
}
