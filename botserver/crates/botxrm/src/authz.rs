//! #1441 C5 — record-level authorization for destructive XRM operations.
//!
//! `/api/xrm/**` is open to every authenticated tenant member, which is right
//! for reading and for capturing records but not for destroying them: any
//! signed-in user could delete another rep's deal. The rule applied here:
//!
//! * an **admin** (exact admin group name, or `users.is_admin`) may act on
//!   any record of the branch;
//! * a **plain user** may act only on records they own (`owner_id` set to
//!   their user id) or on **unowned** records (`owner_id IS NULL`) — the
//!   common case for freshly captured data, so nothing existing regresses;
//! * everything else is `403 Forbidden`.
//!
//! Ownership is resolved from the request token's actor (JWT `email` claim or
//! the suite session cache) against the `users` table, so no client input can
//! influence the decision.

use axum::http::{HeaderMap, StatusCode};
use botsecurity_auth::rbac_middleware::is_admin_group_name;
use diesel::prelude::*;
use uuid::Uuid;

use crate::scope::{email_from_jwt, email_from_session};

#[derive(Debug, QueryableByName)]
struct ActorRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_admin: bool,
}

#[derive(Debug, QueryableByName)]
struct GroupRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
}

/// The caller's `users` row, resolved by the token's email.
fn actor(conn: &mut diesel::PgConnection, headers: &HeaderMap) -> Option<ActorRow> {
    let email = email_from_jwt(headers).or_else(|| email_from_session(headers))?;
    diesel::sql_query(
        "SELECT id, is_admin FROM users WHERE lower(email) = lower($1) AND is_active = true LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(&email)
    .get_result::<ActorRow>(conn)
    .ok()
}

fn is_group_admin(conn: &mut diesel::PgConnection, user_id: Uuid) -> bool {
    crate::default_on_error(
        diesel::sql_query(
            "SELECT g.name FROM rbac_user_groups ug \
             JOIN rbac_groups g ON g.id = ug.group_id \
             WHERE ug.user_id = $1 AND g.is_active = true",
        )
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .load::<GroupRow>(conn),
        "group membership lookup",
    )
    .iter()
    .any(|g| is_admin_group_name(&g.name))
}

/// Who the caller is for record-visibility filters (#3083).
///
/// The same rule as [`ensure_can_modify`], expressed as data so a suggestion
/// query can apply it in SQL instead of post-filtering a page of rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Visibility {
    /// Admin (group membership or `users.is_admin`) sees every record of the
    /// branch.
    pub is_admin: bool,
    /// `None` when no identity resolves; only unowned records may match then.
    pub user_id: Option<Uuid>,
}

/// Visibility of the verified caller, never of client-supplied input.
pub fn caller_visibility(conn: &mut PgConnection, headers: &HeaderMap) -> Visibility {
    let Some(row) = actor(conn, headers) else {
        return Visibility {
            is_admin: false,
            user_id: None,
        };
    };
    Visibility {
        is_admin: row.is_admin || is_group_admin(conn, row.id),
        user_id: Some(row.id),
    }
}

impl Visibility {
    /// Whether this caller may modify a record with `record_owner`.
    /// Mirrors [`ensure_can_modify`] so batch paths can decide once per request
    /// from one batch-loaded visibility snapshot instead of re-querying per row.
    pub fn can_modify(&self, record_owner: Option<Uuid>) -> bool {
        if self.is_admin {
            return true;
        }
        let Some(id) = self.user_id else {
            return false;
        };
        record_owner.is_none() || record_owner == Some(id)
    }
}

pub type Principal = Option<axum::Extension<botsecurity_auth::auth::AuthenticatedUser>>;
type Denial = (StatusCode, String);

fn unauthenticated() -> Denial {
    (
        StatusCode::UNAUTHORIZED,
        "Verified XRM identity required".into(),
    )
}

// Never trust a header as proof of service identity. These extensions are
// created by the shared middleware after authentication or desktop startup.
fn trusted_local(principal: &Principal) -> bool {
    principal.as_ref().is_some_and(|axum::Extension(user)| {
        user.is_service() && user.username == "service:internal"
            || user.user_id.is_nil()
                && user.username == "local"
                && user
                    .metadata
                    .get("desktop_local")
                    .is_some_and(|v| v == "true")
    })
}

pub(crate) struct Workspace {
    pub branch_id: Uuid,
    pub org_id: Uuid,
    visibility: Visibility,
}

impl Workspace {
    pub fn require_admin(&self) -> Result<(), Denial> {
        if self.visibility.is_admin {
            return Ok(());
        }
        Err((
            StatusCode::FORBIDDEN,
            "Only an admin may edit categories or pipelines".into(),
        ))
    }

    pub fn modify(&self, owner: Option<Uuid>) -> Result<(), Denial> {
        can_modify(self.visibility, owner)
    }
}

#[derive(QueryableByName)]
struct WorkspaceRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
}

/// Imported contacts are address-book entries, not evidence of membership.
/// Prefer the signed branch claim. Opaque suite sessions use the verified
/// directory binding. Never grant a missing identity the first bot's branch.
pub(crate) fn workspace(
    state: &crate::CrateState,
    conn: &mut PgConnection,
    headers: &HeaderMap,
    principal: &Principal,
) -> Result<Workspace, Denial> {
    let local = trusted_local(principal);
    let visibility = if local {
        Visibility {
            is_admin: true,
            user_id: None,
        }
    } else {
        caller_visibility(conn, headers)
    };
    if !local && visibility.user_id.is_none() {
        return Err(unauthenticated());
    }
    let branch = if local {
        Some(state.get_bot_context())
    } else {
        crate::scope::branch_from_claim(headers).or_else(|| {
            let email = email_from_jwt(headers).or_else(|| email_from_session(headers))?;
            botsecurity_core::tenant::branch_from_user_binding(conn, &email)
        })
    };
    let denied = || (StatusCode::FORBIDDEN, "No active XRM workspace".to_string());
    let branch_id = branch.filter(|id| !id.is_nil()).ok_or_else(denied)?;
    let row = diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 AND is_active = true")
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<WorkspaceRow>(conn)
        .map_err(|_| denied())?;
    if principal
        .as_ref()
        .and_then(|p| p.organization_id)
        .is_some_and(|org| !org.is_nil() && org != row.org_id)
    {
        return Err(denied());
    }
    Ok(Workspace {
        org_id: row.org_id,
        branch_id,
        visibility,
    })
}

fn can_modify(actor: Visibility, owner: Option<Uuid>) -> Result<(), Denial> {
    if actor.is_admin {
        return Ok(());
    }
    let id = actor.user_id.ok_or_else(unauthenticated)?;
    if owner.is_none() || owner == Some(id) {
        return Ok(());
    }
    Err((
        StatusCode::FORBIDDEN,
        "Only the owner or an admin may modify this record".into(),
    ))
}

/// Legacy destructive handlers still use this narrower owner check.
pub fn ensure_can_modify(
    conn: &mut diesel::PgConnection,
    headers: &HeaderMap,
    record_owner: Option<Uuid>,
) -> Result<(), Denial> {
    can_modify(caller_visibility(conn, headers), record_owner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use botsecurity_auth::auth::AuthenticatedUser;

    #[test]
    fn only_trusted_middleware_principals_get_the_local_context() {
        let trusted = |user| trusted_local(&Some(axum::Extension(user)));
        assert!(!trusted_local(&None));
        assert!(!trusted(AuthenticatedUser::anonymous()));
        assert!(!trusted(AuthenticatedUser::service("unrelated")));
        assert!(trusted(AuthenticatedUser::service("internal")));
        assert!(trusted(AuthenticatedUser::desktop_local()));
    }

    #[test]
    fn unresolved_callers_cannot_edit_or_administer() {
        let mut scope = Workspace {
            branch_id: Uuid::new_v4(),
            org_id: Uuid::new_v4(),
            visibility: Visibility {
                is_admin: false,
                user_id: None,
            },
        };
        let id = Uuid::new_v4();
        assert!(scope.require_admin().is_err());
        assert!(scope.modify(None).is_err());
        assert!(scope.modify(Some(id)).is_err());
        scope.visibility.user_id = Some(id);
        assert!(scope.modify(None).is_ok());
        assert!(scope.modify(Some(id)).is_ok());
        assert!(scope.modify(Some(Uuid::new_v4())).is_err());
        assert!(scope.require_admin().is_err());
        scope.visibility.is_admin = true;
        assert!(scope.require_admin().is_ok());
    }
}
