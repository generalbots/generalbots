//! #3154 — the GB-side half of a directory lifecycle write.
//!
//! Deactivating or offboarding someone has two halves: the identity provider
//! must stop authenticating them, and the local `users` row must stop being
//! treated as active (the login path checks it — see
//! `auth_routes/login/resolve_role.rs::db_user_is_active`). These helpers are
//! the second half, kept apart so the handlers stay short and so the SQL lives
//! in one place.

use botcore::shared::state::AppState;
use diesel::{OptionalExtension, RunQueryDsl};
use std::sync::Arc;
use uuid::Uuid;

/// The local account a directory id (or email) resolves to.
#[derive(diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub(super) struct GbUserRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub email: String,
}

/// Resolves the GB `users` row for a directory identity.
///
/// The id tried first is the stable `UUIDv5("zitadel:<id>")` the rest of the
/// server derives, then the email the caller supplied, then a username match on
/// the directory id itself. `None` means GB has never seen this identity — the
/// caller must not invent a row for it.
pub(super) fn resolve_gb_user(
    state: &Arc<AppState>,
    directory_id: &str,
    email: Option<&str>,
) -> Result<Option<GbUserRow>, String> {
    let mut conn = state
        .conn
        .get()
        .map_err(|e| format!("database pool unavailable: {e}"))?;
    let derived = crate::scim::group_rbac::stable_directory_uuid(directory_id);
    diesel::sql_query(
        "SELECT id, email FROM users \
         WHERE id = $1 \
            OR ($2 <> '' AND lower(email) = lower($2)) \
            OR lower(username) = lower($3) \
         LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(derived)
    .bind::<diesel::sql_types::Text, _>(email.unwrap_or(""))
    .bind::<diesel::sql_types::Text, _>(directory_id)
    .get_result::<GbUserRow>(&mut conn)
    .optional()
    .map_err(|e| format!("user lookup failed: {e}"))
}

/// Sets `users.is_active`. Returns how many rows changed (0 = unknown user).
pub(super) fn set_gb_active(
    state: &Arc<AppState>,
    gb_user_id: Uuid,
    active: bool,
) -> Result<usize, String> {
    let mut conn = state
        .conn
        .get()
        .map_err(|e| format!("database pool unavailable: {e}"))?;
    diesel::sql_query("UPDATE users SET is_active = $2, updated_at = NOW() WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(gb_user_id)
        .bind::<diesel::sql_types::Bool, _>(active)
        .execute(&mut conn)
        .map_err(|e| format!("users update failed: {e}"))
}

/// Disables the person's mail account (offboarding step).
pub(super) fn disable_mail(state: &Arc<AppState>, email: &str) -> Result<usize, String> {
    if email.trim().is_empty() {
        return Ok(0);
    }
    let mut conn = state
        .conn
        .get()
        .map_err(|e| format!("database pool unavailable: {e}"))?;
    diesel::sql_query(
        "UPDATE user_email_accounts SET is_active = FALSE WHERE lower(email) = lower($1)",
    )
    .bind::<diesel::sql_types::Text, _>(email)
    .execute(&mut conn)
    .map_err(|e| format!("mail account update failed: {e}"))
}

/// Validates the id shape used by every lifecycle route.
pub(super) fn validate_directory_id(raw: &str) -> Result<String, String> {
    crate::client::lifecycle::validate_directory_user_id(raw)
}
