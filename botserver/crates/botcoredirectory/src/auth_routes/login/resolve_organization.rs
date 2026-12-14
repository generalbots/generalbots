//! Organization scope for a suite login.
//!
//! `/api/auth` minted every directory login with `organization_id: None`, so
//! the opaque `gb_*` suite token it returns carried no tenant. The session
//! cache is the only place an opaque token keeps scope (signed cloud JWTs
//! carry an `org_id` claim), so `tenant::org_from_request` resolved `None` and
//! every org-scoped handler — Vault, Vibe, domains, metering — fell back to
//! the nil org and returned an empty result set for a user who does belong to
//! an organization.
//!
//! Only an **unambiguous** membership is adopted: a user with exactly one
//! `user_organizations` row gets that org. Zero or several memberships leave
//! the session unscoped so the UI can ask the user to pick — guessing a tenant
//! would be a data-isolation bug, not a convenience.
//!
//! `user_organizations` has no active/disabled flag (membership rows are
//! deleted to revoke access), so every row is an active membership.

use super::super::*;
use diesel::prelude::*;
use std::collections::BTreeSet;
use uuid::Uuid;

/// The organization id to mint into a session, from the user's memberships.
///
/// Nil ids are the global scope, never a real tenant, and are ignored.
/// Exactly one distinct organization resolves; zero or more than one yields
/// `None`.
pub(super) fn single_membership_org(memberships: &[Uuid]) -> Option<Uuid> {
    let distinct: BTreeSet<Uuid> = memberships
        .iter()
        .copied()
        .filter(|org| !org.is_nil())
        .collect();
    if distinct.len() == 1 {
        distinct.iter().next().copied()
    } else {
        None
    }
}

/// Resolves the organization to store in a login session, or `None` when the
/// identity has no single unambiguous membership (or the database cannot
/// answer). Failing to `None` keeps the previous behaviour; it never widens
/// scope and never fails the login.
pub(super) fn resolve_login_organization(
    state: &Arc<AppState>,
    user_id: &str,
    email: &str,
) -> Option<String> {
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(e) => {
            warn!("Organization resolution: database pool unavailable: {e}");
            return None;
        }
    };

    // Pick the canonical `users` row exactly like the role resolver does: the
    // directory id first, then the verified email. A CTE keeps both reads in
    // one statement so the memberships can only come from that one user.
    #[derive(diesel::QueryableByName)]
    struct OrgRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
    }

    let org_ids: Vec<Uuid> = match diesel::sql_query(
        "WITH target AS ( \
             SELECT u.id FROM users u \
             WHERE (u.id = $1 OR lower(u.email) = lower($2)) \
             ORDER BY (u.id = $1) DESC \
             LIMIT 1 \
         ) \
         SELECT uo.org_id FROM user_organizations uo \
         JOIN target t ON t.id = uo.user_id",
    )
    .bind::<diesel::sql_types::Uuid, _>(stable_user_uuid(user_id))
    .bind::<diesel::sql_types::Text, _>(email)
    .load::<OrgRow>(&mut conn)
    {
        Ok(rows) => rows.into_iter().map(|row| row.org_id).collect(),
        Err(e) => {
            warn!("Organization resolution query failed for {email}: {e}");
            return None;
        }
    };

    match single_membership_org(&org_ids) {
        Some(org) => {
            info!("Organization resolved for {email}: {org}");
            Some(org.to_string())
        }
        None => {
            debug!(
                "Organization not resolved for {email}: {} membership(s) — session stays unscoped",
                org_ids.len()
            );
            None
        }
    }
}

/// Maps a directory id to the canonical `users.id` used by the rest of the
/// server (a UUID is used as-is, a Zitadel numeric subject through the shared
/// `canonical_identity` derivation). A blank id names nobody.
fn stable_user_uuid(user_id: &str) -> Uuid {
    botsecurity::botsecurity_core::canonical_identity::canonical_user_id(user_id)
        .unwrap_or(Uuid::nil())
}

#[cfg(test)]
mod tests {
    use super::single_membership_org;
    use uuid::Uuid;

    fn org(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn no_membership_stays_unscoped() {
        assert_eq!(single_membership_org(&[]), None);
    }

    #[test]
    fn one_membership_is_adopted() {
        let only = org(1);
        assert_eq!(single_membership_org(&[only]), Some(only));
    }

    #[test]
    fn duplicate_rows_for_the_same_org_are_one_membership() {
        let only = org(1);
        assert_eq!(single_membership_org(&[only, only]), Some(only));
    }

    #[test]
    fn several_memberships_are_never_guessed() {
        assert_eq!(single_membership_org(&[org(1), org(2)]), None);
    }

    #[test]
    fn the_nil_org_is_not_a_tenant() {
        assert_eq!(single_membership_org(&[Uuid::nil()]), None);
        assert_eq!(single_membership_org(&[Uuid::nil(), Uuid::nil()]), None);
    }

    #[test]
    fn a_nil_row_does_not_hide_a_real_membership() {
        let only = org(1);
        assert_eq!(single_membership_org(&[Uuid::nil(), only]), Some(only));
    }
}
