pub mod agents;
pub mod attachments;
pub mod fixture;
pub mod queues;
pub mod session_actions;
pub mod sessions;
pub mod sessions_queue;

use axum::http::HeaderMap;
use diesel::prelude::*;
use diesel::sql_types::Uuid as SqlUuid;
use diesel::{OptionalExtension, QueryableByName, RunQueryDsl};
use uuid::Uuid;

use crate::schema::*;

#[derive(QueryableByName)]
struct BranchRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

/// Resolves the configured default branch, falling back to the branch flagged
/// default in `bots` and then to the first active branch.
pub(crate) fn default_branch(conn: &mut diesel::PgConnection) -> Uuid {
    let from_bots = diesel::sql_query(
        "SELECT branch_id AS id FROM bots WHERE is_default_for_branch = TRUE \
         ORDER BY created_at ASC LIMIT 1",
    )
    .get_result::<BranchRow>(conn)
    .optional()
    .ok()
    .flatten()
    .map(|row| row.id);
    if let Some(branch_id) = from_bots.filter(|id| !id.is_nil()) {
        return branch_id;
    }
    diesel::sql_query(
        "SELECT id FROM branches WHERE is_active = true ORDER BY created_at ASC LIMIT 1",
    )
    .get_result::<BranchRow>(conn)
    .optional()
    .ok()
    .flatten()
    .map(|row| row.id)
    .unwrap_or_else(Uuid::nil)
}

/// Resolves the caller's branch from verified claims, opaque suite session
/// binding, or the configured/default branch for no-security tests.
pub(crate) fn resolve_branch(
    config: &crate::AttendantConfig,
    headers: &HeaderMap,
    conn: &mut diesel::PgConnection,
) -> Uuid {
    if let Some(branch_id) =
        botsecurity_core::tenant::branch_from_request(headers, conn).filter(|id| !id.is_nil())
    {
        return branch_id;
    }
    if let Some(email) = botsecurity_core::tenant::email_from_request(headers) {
        if let Some(branch_id) =
            botsecurity_core::tenant::branch_from_user_binding(conn, &email).filter(|id| !id.is_nil())
        {
            return branch_id;
        }
    }
    let configured = (config.get_default_bot)(conn);
    if configured.is_nil() {
        default_branch(conn)
    } else {
        configured
    }
}

pub(crate) fn org_and_bot(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> (Uuid, Uuid) {
    if branch_id.is_nil() {
        return (Uuid::nil(), Uuid::nil());
    }
    botschema::bots::table
        .filter(botschema::bots::branch_id.eq(branch_id))
        .select((botschema::bots::org_id, botschema::bots::id))
        .order(botschema::bots::created_at.asc())
        .first(conn)
        .unwrap_or((Uuid::nil(), Uuid::nil()))
}

/// Seeds the deterministic sample surface lazily for the dedicated sample
/// branch so a fresh sample tenant shows usable data even before an explicit
/// fixture call. Other branches are untouched.
pub(crate) fn ensure_sample_for_branch(conn: &mut diesel::PgConnection, branch_id: Uuid) {
    if branch_id != crate::sample::SAMPLE_BRANCH_ID {
        return;
    }
    if let Err(error) = crate::sample::ensure_sample_fixture(conn) {
        log::warn!("botattendant: sample fixture ensure failed: {error}");
    }
}

pub(crate) fn generate_session_number(conn: &mut diesel::PgConnection, branch_id: Uuid) -> String {
    let count: i64 = attendant_sessions::table
        .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
        .count()
        .get_result(conn)
        .unwrap_or(0);
    crate::lifecycle::format_session_number(count)
}

macro_rules! db_conn {
    ($config:expr) => {
        $config.pool.get().map_err(|e| {
            (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
        })?
    };
}

pub(crate) use db_conn;

pub use agents::*;
pub use attachments::*;
pub use fixture::*;
pub use queues::*;
pub use session_actions::*;
pub use sessions::*;
pub use sessions_queue::*;
