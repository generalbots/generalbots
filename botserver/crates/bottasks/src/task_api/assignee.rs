//! Assignee resolution for tasks (issue #3211).
//!
//! `tasks.assignee_id` references `users(id)` (migration 6.1.9-01-tasks), but
//! `users` carries no branch column: tenancy lives in `user_organizations`
//! (users → orgs) and `branches` (orgs → branch). A task may therefore only be
//! assigned to an active user whose org binding covers the task's branch — or
//! whose email is a XRM contact inside that branch, which is how the suite
//! resolves a signed-in person to a workspace.
//!
//! The decision itself is pure ([`classify`]) so the acceptance rule is
//! unit-testable without a database; the lookups below only feed it.

use diesel::prelude::*;
use uuid::Uuid;

/// A `users` row reduced to the fields assignee validation needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UserCandidate {
    pub id: Uuid,
    pub is_active: bool,
}

/// Why a candidate id cannot be the assignee of a task in this branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AssigneeRejection {
    /// No `users` row with that id.
    Unknown,
    /// The user exists but is deactivated.
    Inactive,
    /// The user exists and is active, but belongs to another organization.
    NotAMember,
}

impl AssigneeRejection {
    /// Caller-facing message. Static text only: no ids, emails or SQL leak.
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::Unknown => "Assignee is not a known user",
            Self::Inactive => "Assignee is not an active user",
            Self::NotAMember => "Assignee does not belong to this branch",
        }
    }
}

/// May `user` be assigned a task owned by `task_org`?
///
/// * `task_org` — the org that owns the task's branch (`None` when the branch
///   row is absent, e.g. the desktop edition's nil branch).
/// * `user_orgs` — the user's `user_organizations.org_id` bindings.
/// * `contact_in_branch` — the user's email is a XRM contact in the task's
///   branch (the suite's own person → workspace binding).
pub(crate) fn classify(
    user: Option<&UserCandidate>,
    task_org: Option<Uuid>,
    user_orgs: &[Uuid],
    contact_in_branch: bool,
) -> Result<Uuid, AssigneeRejection> {
    let user = match user {
        Some(user) => user,
        None => return Err(AssigneeRejection::Unknown),
    };
    if !user.is_active {
        return Err(AssigneeRejection::Inactive);
    }
    if contact_in_branch {
        return Ok(user.id);
    }
    match task_org {
        // A branch without an org row cannot narrow membership: the active
        // user check above is the whole gate.
        None => Ok(user.id),
        // Deployments that never wrote org bindings (desktop / no-security)
        // keep every active user assignable.
        Some(org) if user_orgs.is_empty() || user_orgs.contains(&org) => Ok(user.id),
        Some(_) => Err(AssigneeRejection::NotAMember),
    }
}

/// Resolves a candidate id against the task branch, refusing anything that is
/// not an active user of that branch.
pub(crate) fn resolve_assignee(
    conn: &mut PgConnection,
    task_branch_id: Uuid,
    candidate: Uuid,
) -> Result<Uuid, AssigneeRejection> {
    let user = user_candidate(conn, candidate);
    if user.is_none() {
        return Err(AssigneeRejection::Unknown);
    }
    let user_orgs = org_ids_for_user(conn, candidate);
    let task_org = org_for_branch(conn, task_branch_id);
    let in_branch = contact_in_branch(conn, candidate, task_branch_id);
    classify(user.as_ref(), task_org, &user_orgs, in_branch)
}

fn user_candidate(conn: &mut PgConnection, user_id: Uuid) -> Option<UserCandidate> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Bool)]
        is_active: bool,
    }

    diesel::sql_query("SELECT id, is_active FROM users WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result::<Row>(conn)
        .optional()
        .ok()
        .flatten()
        .map(|row| UserCandidate {
            id: row.id,
            is_active: row.is_active,
        })
}

fn org_ids_for_user(conn: &mut PgConnection, user_id: Uuid) -> Vec<Uuid> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
    }

    diesel::sql_query("SELECT org_id FROM user_organizations WHERE user_id = $1")
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .load::<Row>(conn)
        .map(|rows| rows.into_iter().map(|row| row.org_id).collect())
        .unwrap_or_default()
}

/// The org that owns `branch_id`. `None` when the branch row does not exist.
pub(crate) fn org_for_branch(conn: &mut PgConnection, branch_id: Uuid) -> Option<Uuid> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
    }

    diesel::sql_query("SELECT org_id FROM branches WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<Row>(conn)
        .optional()
        .ok()
        .flatten()
        .map(|row| row.org_id)
}

fn contact_in_branch(conn: &mut PgConnection, user_id: Uuid, branch_id: Uuid) -> bool {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        found: bool,
    }

    diesel::sql_query(
        "SELECT EXISTS ( \
           SELECT 1 FROM xrm_contacts c \
           JOIN users u ON u.email = c.email \
           WHERE u.id = $1 AND c.branch_id = $2 \
         ) AS found",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .get_result::<Row>(conn)
    .map(|row| row.found)
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::{classify, AssigneeRejection, UserCandidate};
    use uuid::Uuid;

    fn active(id: Uuid) -> UserCandidate {
        UserCandidate {
            id,
            is_active: true,
        }
    }

    #[test]
    fn an_active_member_of_the_owning_org_is_assignable() {
        let user = Uuid::new_v4();
        let org = Uuid::new_v4();
        assert_eq!(
            classify(Some(&active(user)), Some(org), &[org], false),
            Ok(user)
        );
    }

    #[test]
    fn an_unknown_id_is_refused() {
        assert_eq!(
            classify(None, Some(Uuid::new_v4()), &[], false),
            Err(AssigneeRejection::Unknown)
        );
    }

    #[test]
    fn an_inactive_user_is_refused_even_inside_its_own_org() {
        let org = Uuid::new_v4();
        let user = UserCandidate {
            id: Uuid::new_v4(),
            is_active: false,
        };
        assert_eq!(
            classify(Some(&user), Some(org), &[org], true),
            Err(AssigneeRejection::Inactive)
        );
    }

    #[test]
    fn a_user_from_another_org_is_not_assignable() {
        let task_org = Uuid::new_v4();
        let foreign_org = Uuid::new_v4();
        let user = Uuid::new_v4();
        assert_eq!(
            classify(Some(&active(user)), Some(task_org), &[foreign_org], false),
            Err(AssigneeRejection::NotAMember)
        );
    }

    #[test]
    fn a_branch_contact_is_assignable_inside_its_branch() {
        // Suite users are bound to a workspace through their XRM contact row,
        // even when they carry no `user_organizations` entry at all.
        let user = Uuid::new_v4();
        assert_eq!(
            classify(Some(&active(user)), Some(Uuid::new_v4()), &[], true),
            Ok(user)
        );
    }

    #[test]
    fn deployments_without_org_bindings_keep_active_users_assignable() {
        let user = Uuid::new_v4();
        assert_eq!(
            classify(Some(&active(user)), Some(Uuid::new_v4()), &[], false),
            Ok(user)
        );
        assert_eq!(classify(Some(&active(user)), None, &[], false), Ok(user));
    }

    #[test]
    fn rejection_messages_are_stable_and_identifier_free() {
        for rejection in [
            AssigneeRejection::Unknown,
            AssigneeRejection::Inactive,
            AssigneeRejection::NotAMember,
        ] {
            let message = rejection.message();
            assert!(!message.is_empty());
            assert!(!message.contains('-'));
        }
    }
}
