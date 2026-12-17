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
        if self.is_admin || self.user_id.is_none() {
            return true;
        }
        match record_owner {
            None => true,
            Some(owner) => Some(owner) == self.user_id,
        }
    }
}

/// `Ok(())` only for an admin (or a service caller with no resolvable
/// identity). Used by the category/pipeline editors (#3328): the field schema
/// and the stage order are branch-wide settings, not record data.
pub fn require_admin(
    conn: &mut diesel::PgConnection,
    headers: &HeaderMap,
) -> Result<(), (StatusCode, String)> {
    let visibility = caller_visibility(conn, headers);
    if visibility.is_admin || visibility.user_id.is_none() {
        return Ok(());
    }
    Err((
        StatusCode::FORBIDDEN,
        "only an admin may edit XRM categories or pipelines".to_string(),
    ))
}

/// `Ok(())` when the caller may modify `record_owner`; `403` otherwise.
///
/// `record_owner = None` means the record is unowned: any authenticated member
/// of the branch may act on it (the pre-#1441 behaviour, preserved).
pub fn ensure_can_modify(
    conn: &mut diesel::PgConnection,
    headers: &HeaderMap,
    record_owner: Option<Uuid>,
) -> Result<(), (StatusCode, String)> {
    let Some(row) = actor(conn, headers) else {
        // No resolvable identity (service/loopback callers): keep the
        // branch-scope checks as the only gate.
        return Ok(());
    };
    if row.is_admin || is_group_admin(conn, row.id) {
        return Ok(());
    }
    match record_owner {
        None => Ok(()),
        Some(owner) if owner == row.id => Ok(()),
        Some(_) => Err((
            StatusCode::FORBIDDEN,
            "only the record owner or an admin may perform this action".to_string(),
        )),
    }
}
