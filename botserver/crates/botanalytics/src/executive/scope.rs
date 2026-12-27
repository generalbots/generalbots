use axum::http::HeaderMap;
use diesel::sql_types::Uuid as SqlUuid;
use diesel::{OptionalExtension, QueryableByName, RunQueryDsl};
use uuid::Uuid;

use super::super::AuthenticatedUser;
use super::{db_error, ExecError};

#[derive(Debug, Clone, Copy)]
pub struct CallerScope {
    pub user_id: Uuid,
    pub branch_id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
}

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

#[derive(QueryableByName)]
struct OrgRow {
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
}

fn branch_org_id(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> Result<Option<Uuid>, diesel::result::Error> {
    let row = diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<SqlUuid, _>(branch_id)
        .get_result::<OrgRow>(conn)
        .optional()?;
    Ok(row.map(|row| row.org_id))
}

fn branch_for_org(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
) -> Result<Option<Uuid>, diesel::result::Error> {
    let row = diesel::sql_query(
        "SELECT id FROM branches WHERE org_id = $1 AND is_active = true \
         ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(org_id)
    .get_result::<IdRow>(conn)
    .optional()?;
    Ok(row.map(|row| row.id))
}

fn first_branch(conn: &mut diesel::PgConnection) -> Result<Option<Uuid>, diesel::result::Error> {
    let row = diesel::sql_query(
        "SELECT id FROM branches WHERE is_active = true ORDER BY created_at ASC LIMIT 1",
    )
    .get_result::<IdRow>(conn)
    .optional()?;
    Ok(row.map(|row| row.id))
}

fn bot_for_branch(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
) -> Result<Option<Uuid>, diesel::result::Error> {
    let row = diesel::sql_query(
        "SELECT id FROM bots WHERE branch_id = $1 \
         ORDER BY is_default_for_branch DESC, created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<IdRow>(conn)
    .optional()?;
    Ok(row.map(|row| row.id))
}

/// Resolves the caller's workspace from verified credentials, then the user's
/// organization binding. Desktop-local and super-admin callers without a
/// tenant claim fall back to the first active workspace; everyone else fails
/// closed.
pub fn resolve_caller(
    conn: &mut diesel::PgConnection,
    headers: &HeaderMap,
    user: &AuthenticatedUser,
) -> Result<CallerScope, ExecError> {
    let local = user
        .metadata
        .get("desktop_local")
        .map(|value| value == "true")
        .unwrap_or(false);

    let mut branch = botsecurity_core::tenant::branch_from_request(headers, conn)
        .filter(|branch_id| !branch_id.is_nil());
    if branch.is_none() {
        if let Some(org_id) = user.organization_id.filter(|org| !org.is_nil()) {
            branch = branch_for_org(conn, org_id).map_err(db_error)?;
        }
    }
    if branch.is_none() && (local || user.is_super_admin()) {
        branch = first_branch(conn).map_err(db_error)?;
    }

    let Some(branch_id) = branch.filter(|branch_id| !branch_id.is_nil()) else {
        return Err(ExecError::Unauthorized(
            "Sign in to a workspace to open the analytics dashboard".to_string(),
        ));
    };
    let org_id = branch_org_id(conn, branch_id)
        .map_err(db_error)?
        .ok_or_else(|| ExecError::NotFound("Workspace branch was not found".to_string()))?;
    let bot_id = bot_for_branch(conn, branch_id)
        .map_err(db_error)?
        .unwrap_or_else(Uuid::nil);

    Ok(CallerScope {
        user_id: user.user_id,
        branch_id,
        org_id,
        bot_id,
    })
}
