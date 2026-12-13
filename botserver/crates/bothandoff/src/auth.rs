//! Caller identity for the handoff console.
//!
//! #3438 — the handlers used to fall back to the nil branch when the request
//! carried no verified tenant claim. That silently showed an empty console to
//! a real signed-in agent, hiding a genuine 401 behind "no data" states. Every
//! route now resolves the tenant explicitly: a verified JWT claim first, then
//! the user→org binding for opaque suite sessions, and only then a 401.

use axum::http::{HeaderMap, StatusCode};
use diesel::OptionalExtension;
use diesel::RunQueryDsl;
use uuid::Uuid;

use crate::db;

use botsecurity_core::tenant::{branch_from_claims, email_from_claims};

/// The account a handoff request acts for.
#[derive(Debug, Clone)]
pub struct Actor {
    pub branch_id: Uuid,
    /// Verified e-mail claim. The console creates an agent from it when the
    /// workspace has none yet, so there is no separate seat provisioning step.
    pub email: Option<String>,
    /// `sub` claim when it is a UUID (Zitadel ids are not always UUIDs).
    pub user_id: Option<Uuid>,
}

impl Actor {
    /// Display name derived from the address; never used as an identifier.
    pub fn display_name(&self) -> String {
        match self.email.as_deref() {
            Some(email) if !email.is_empty() => email
                .split('@')
                .next()
                .unwrap_or(email)
                .to_string(),
            _ => "Agent".to_string(),
        }
    }
}

/// Resolves the caller or answers 401 with an explicit, actionable message.
pub fn require_actor(headers: &HeaderMap) -> Result<Actor, (StatusCode, String)> {
    let email = email_from_claims(headers);
    let branch = branch_from_claims(headers).or_else(|| {
        let email = email.as_deref()?;
        let pool = db::pool().ok()?;
        let mut conn = pool.get().ok()?;
        botsecurity_core::tenant::branch_from_user_binding(&mut conn, email)
    });

    let Some(branch_id) = branch else {
        return Err((
            StatusCode::UNAUTHORIZED,
            "authentication required: sign in to the workspace to open Handoff".to_string(),
        ));
    };

    let user_id = botsecurity_core::tenant::user_id_from_claims(headers)
        .and_then(|sub| Uuid::parse_str(&sub).ok());

    Ok(Actor {
        branch_id,
        email,
        user_id,
    })
}

/// Looks the signed-in account up in `users` (display name only). A missing row
/// is normal for directory users that have not been mirrored yet.
pub fn user_display(
    conn: &mut diesel::PgConnection,
    actor: &Actor,
) -> Option<(Option<Uuid>, String)> {
    let email = actor.email.as_deref()?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        label: String,
    }
    diesel::sql_query(
        "SELECT id, COALESCE(NULLIF(username, ''), email) AS label FROM users \
         WHERE lower(email) = lower($1) LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(email)
    .get_result::<Row>(conn)
    .optional()
    .ok()
    .flatten()
    .map(|row| (Some(row.id), row.label))
}
