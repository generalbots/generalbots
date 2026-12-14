//! Caller authorization for AutoTask source operations (GHSA-79mq-3mpf-q8p6).
//!
//! `PUT /api/autotask/source` used to accept a caller-selected `bot_id` with no
//! membership check, so any authenticated user could commit a `start.bas` into
//! another tenant's bot and have it executed on the next chat connection. Every
//! read, edit and rephrase now resolves the bot's organization server-side and
//! requires the caller to be a member of it; writes additionally require an
//! owner or admin role. A platform admin (explicit superadmin, root-org
//! membership or the dev admin email — see `botsecurity_auth::platform_admin`)
//! may still operate across tenants; a plain global admin role does not, it
//! only satisfies the write role inside an organization the caller belongs to.

use super::*;
use botsecurity_auth::platform_admin::is_platform_admin_for_email;

/// Returns `Ok(())` only when `user` may read (`write == false`) or edit the
/// sources of `bot_id`.
pub(super) async fn authorize_bot(
    api: &AutoTaskApi,
    user: &AuthenticatedUser,
    bot_id: Uuid,
    write: bool,
) -> Result<(), String> {
    if user.is_super_admin() {
        return Ok(());
    }
    let pool = api.state().db_pool().clone();
    let user_id = user.user_id;
    let email = user.email.clone();
    // The global admin role only widens the *write* role inside an org the
    // caller already belongs to; it never widens the tenant boundary itself.
    let is_global_admin = user.is_admin();
    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| format!("DB connection error: {e}"))?;
        // Platform admin is root-org membership (or the dev admin email), not
        // the plain `admin` group a tenant admin also holds (#1387).
        if let Some(email) = email.as_deref() {
            if is_platform_admin_for_email(&mut conn, email)? {
                return Ok(());
            }
        }
        #[derive(diesel::QueryableByName)]
        struct RoleRow {
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
            role: Option<String>,
        }
        let roles: Vec<RoleRow> = diesel::sql_query(
            "SELECT uo.role AS role FROM bots b \
             JOIN user_organizations uo ON uo.org_id = b.org_id \
             WHERE b.id = $1 AND uo.user_id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .load(&mut conn)
        .map_err(|e| format!("membership lookup failed: {e}"))?;
        if roles.is_empty() {
            return Err("caller is not a member of the bot's organization".to_string());
        }
        if write {
            let org_admin = roles.iter().any(|row| {
                row.role.as_deref().is_some_and(|role| {
                    role.eq_ignore_ascii_case("owner") || role.eq_ignore_ascii_case("admin")
                })
            });
            if !org_admin && !is_global_admin {
                return Err("editing bot sources requires an owner or admin role".to_string());
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("authorization task failed: {e}"))?
}
