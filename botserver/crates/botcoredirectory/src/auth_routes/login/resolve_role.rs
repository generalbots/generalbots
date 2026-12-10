//! Server-side role resolution for suite logins (#2808).
//!
//! The Zitadel session path used to mint every successfully authenticated
//! session with `roles: ["admin"]`. That handed full RBAC (`is_admin()`
//! short-circuits every permission check) to *any* directory user, so the
//! ownership of a real administrator account was only ever checked by a
//! hardcoded string.
//!
//! Roles are now derived from the database exactly like the rest of the
//! server does it: the canonical `users.is_admin` flag, or membership of an
//! explicit administrator group (`rbac_user_groups` → `rbac_groups`). A
//! database failure fails closed to `user`, never to `admin`.

use super::super::*;
use diesel::prelude::*;
use uuid::Uuid;

/// Canonical administrator group names — mirrors
/// `botsecurity::rbac_middleware::ADMIN_GROUP_NAMES` so the SQL predicate and
/// the in-process resolver cannot drift apart.
const ADMIN_GROUP_NAMES: &[&str] = &[
    "admin",
    "administrator",
    "superadmin",
    "super_admin",
    "super-admin",
    "super",
];

/// Roles minted into the session for a directory login.
///
/// Only `admin` and `user` are produced: the session cache maps unknown role
/// strings to `Role::User`, and the RBAC matrix already treats every
/// non-admin role identically for the admin-only surfaces.
pub(super) fn resolve_login_roles(
    state: &Arc<AppState>,
    user_id: &str,
    email: &str,
) -> Vec<String> {
    match db_user_is_admin(state, user_id, email) {
        Some(true) => {
            info!("Role resolved for {}: admin", email);
            vec!["admin".to_string()]
        }
        Some(false) => {
            debug!("Role resolved for {}: user", email);
            vec!["user".to_string()]
        }
        None => {
            // Unknown identity (or database unavailable) is never an admin.
            warn!(
                "Role resolution fell back to 'user' for {} — no matching active users row",
                email
            );
            vec!["user".to_string()]
        }
    }
}

#[derive(diesel::QueryableByName)]
struct AdminRow {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_admin: bool,
}

/// Whether the canonical `users` row for this identity is an administrator.
///
/// The id supplied by the directory is tried first; the row is matched by
/// email as well because Zitadel numeric ids are mapped through a stable
/// UUIDv5 by the rest of the server (`users.id` = `UUIDv5("zitadel:{id}")`).
/// `None` means "no row found or database unavailable".
fn db_user_is_admin(state: &Arc<AppState>, user_id: &str, email: &str) -> Option<bool> {
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(e) => {
            warn!("Role resolution: database pool unavailable: {e}");
            return None;
        }
    };

    let uuid = stable_user_uuid(user_id);
    let names: Vec<String> = ADMIN_GROUP_NAMES.iter().map(|n| (*n).to_string()).collect();
    // #3154 — a directory group is an administrator when the group → role map
    // (mirrored by SCIM into `rbac_group_roles`) links it to the seeded
    // administrator role. `global_admin` is what `GbRole::Admin` writes; the
    // other spellings cover existing deployments that linked the same role
    // under a different name.
    let admin_roles: Vec<String> = vec![
        "global_admin".to_string(),
        "admin".to_string(),
        "administrator".to_string(),
        "super_admin".to_string(),
        "superadmin".to_string(),
    ];

    let sql = format!(
        "SELECT (COALESCE(u.is_admin, FALSE) OR EXISTS ( \
             SELECT 1 FROM rbac_user_groups ug \
             JOIN rbac_groups g ON g.id = ug.group_id \
             WHERE ug.user_id = u.id \
               AND g.is_active = TRUE \
               AND (lower(btrim(g.name)) = ANY($3) OR EXISTS ( \
                   SELECT 1 FROM rbac_group_roles gr \
                   JOIN rbac_roles r ON r.id = gr.role_id \
                   WHERE gr.group_id = g.id AND lower(btrim(r.name)) = ANY($4) \
               )) \
         )) AS is_admin \
         FROM users u \
         WHERE u.is_active = TRUE \
           AND (u.id = $1 OR lower(u.email) = lower($2)) \
         ORDER BY (u.id = $1) DESC \
         LIMIT 1"
    );

    match diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(uuid)
        .bind::<diesel::sql_types::Text, _>(email)
        .bind::<diesel::sql_types::Array<diesel::sql_types::Text>, _>(names)
        .bind::<diesel::sql_types::Array<diesel::sql_types::Text>, _>(admin_roles)
        .get_result::<AdminRow>(&mut conn)
    {
        Ok(row) => Some(row.is_admin),
        Err(diesel::result::Error::NotFound) => None,
        Err(e) => {
            warn!("Role resolution query failed for {email}: {e}");
            None
        }
    }
}

/// Whether the canonical `users` row for this identity is **active**.
///
/// `None` means no row (a directory-only account, which is allowed) or a
/// database that cannot answer — callers must treat `None` as "no local
/// verdict" and keep the existing behaviour rather than locking everyone out.
/// `is_active` is nullable in the database, so a NULL counts as active.
pub(super) fn db_user_is_active(
    state: &Arc<AppState>,
    user_id: &str,
    email: &str,
) -> Option<bool> {
    #[derive(diesel::QueryableByName)]
    struct ActiveRow {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        is_active: bool,
    }

    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(e) => {
            warn!("Active-account lookup: database pool unavailable: {e}");
            return None;
        }
    };

    let uuid = stable_user_uuid(user_id);
    match diesel::sql_query(
        "SELECT COALESCE(u.is_active, TRUE) AS is_active \
         FROM users u \
         WHERE (u.id = $1 OR lower(u.email) = lower($2)) \
         ORDER BY (u.id = $1) DESC \
         LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(uuid)
    .bind::<diesel::sql_types::Text, _>(email)
    .get_result::<ActiveRow>(&mut conn)
    {
        Ok(row) => Some(row.is_active),
        Err(diesel::result::Error::NotFound) => None,
        Err(e) => {
            warn!("Active-account lookup failed for {email}: {e}");
            None
        }
    }
}

/// Parses the directory user id into the canonical `users.id`.
///
/// A UUID is used as-is; any other id (Zitadel's numeric subjects) is folded
/// through the one derivation the rest of the server uses —
/// [`canonical_user_id`](botsecurity::botsecurity_core::canonical_identity::canonical_user_id).
///
/// A blank id names nobody: it maps to `Uuid::nil()`, which matches no `users`
/// row, so the email predicate below is the only match left — the same outcome
/// the previous `UUIDv5("zitadel:")` seed produced, without inventing an id.
fn stable_user_uuid(user_id: &str) -> Uuid {
    botsecurity::botsecurity_core::canonical_identity::canonical_user_id(user_id)
        .unwrap_or(Uuid::nil())
}

#[cfg(test)]
mod tests {
    use super::*;
    use botsecurity::auth_api::{AuthenticatedUser, Role};

    #[test]
    fn non_admin_roles_never_grant_admin() {
        let roles = vec!["user".to_string()];
        assert!(!roles
            .iter()
            .any(|r| botsecurity::rbac_middleware::is_admin_group_name(r)));

        let user = AuthenticatedUser::new(Uuid::new_v4(), "user@example.com".to_string())
            .with_roles(vec![Role::User]);
        assert!(!user.is_admin(), "a non-admin login must not be is_admin()");
    }

    #[test]
    fn admin_group_names_match_the_shared_resolver() {
        for name in ADMIN_GROUP_NAMES {
            assert!(
                botsecurity::rbac_middleware::is_admin_group_name(name),
                "SQL predicate name '{name}' must also be an admin group for the shared resolver"
            );
        }
    }

    #[test]
    fn numeric_zitadel_ids_derive_a_stable_uuid() {
        let first = stable_user_uuid("380726576955786242");
        let second = stable_user_uuid("380726576955786242");
        assert_eq!(first, second);
        // Pinned with an independent `uuid.uuid5(NAMESPACE_DNS, …)` run: the
        // same id `botsecurity_core::canonical_identity` and `users.id` use.
        assert_eq!(first.to_string(), "7abd9115-8b4c-5fda-a77c-249563796719");
        // A UUID id is already canonical and must not be re-derived.
        let uuid = "11111111-1111-1111-1111-111111111111";
        assert_eq!(stable_user_uuid(uuid).to_string(), uuid);
    }

    #[test]
    fn a_blank_directory_id_names_no_row() {
        // `users.id = nil` matches nothing, so the email predicate decides —
        // the behaviour before this change, without deriving an id for nobody.
        assert_eq!(stable_user_uuid("   "), Uuid::nil());
    }
}
