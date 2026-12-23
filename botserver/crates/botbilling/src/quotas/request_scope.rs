//! Resolve the authenticated request's organization and branch for quota
//! enforcement (#4645). Only verified credentials / DB bindings are consulted;
//! client-supplied org headers are never trusted.

use super::plan_resolution::quota_db_error;
use super::*;

use axum::http::HeaderMap;
use diesel::prelude::*;
use diesel::sql_types::Uuid as SqlUuid;

#[derive(diesel::QueryableByName)]
struct BranchOrgRow {
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct BranchRow {
    #[diesel(sql_type = SqlUuid)]
    branch_id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct BranchIdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

/// Resolve `(org_id, branch_id)` for an authenticated request.
///
/// Precedence: verified branch claim / session tenant binding, then the
/// caller's current bot branch, then the user's organization's first branch.
pub fn resolve_request_org_branch(
    pool: &DbPool,
    user_org: Option<Uuid>,
    current_bot_id: Option<Uuid>,
    headers: &HeaderMap,
) -> Result<(Uuid, Option<Uuid>), BillingError> {
    let mut conn = pool
        .get()
        .map_err(|error| quota_db_error("connection", error))?;

    let mut branch = botsecurity_core::tenant::branch_from_request(headers, &mut conn)
        .or_else(|| botsecurity_core::scope::branch_from_jwt(headers, &mut conn));
    if branch.is_none() {
        if let Some(bot_id) = current_bot_id {
            branch = diesel::sql_query("SELECT branch_id FROM bots WHERE id = $1 LIMIT 1")
                .bind::<SqlUuid, _>(bot_id)
                .get_result::<BranchRow>(&mut conn)
                .optional()
                .map_err(|error| quota_db_error("resolve bot branch", error))?
                .map(|row| row.branch_id);
        }
    }

    let mut org = user_org
        .filter(|id| !id.is_nil())
        .or_else(|| botsecurity_core::tenant::org_from_request(headers));

    if let Some(branch_id) = branch.filter(|id| !id.is_nil()) {
        let branch_org = diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
            .bind::<SqlUuid, _>(branch_id)
            .get_result::<BranchOrgRow>(&mut conn)
            .optional()
            .map_err(|error| quota_db_error("resolve branch org", error))?
            .map(|row| row.org_id);
        match branch_org {
            Some(branch_org) => org = Some(branch_org),
            None => branch = None,
        }
    }

    if branch.is_none() {
        if let Some(org_id) = org {
            branch = diesel::sql_query(
                "SELECT id FROM branches WHERE org_id = $1 \
                 ORDER BY is_active DESC, created_at ASC LIMIT 1",
            )
            .bind::<SqlUuid, _>(org_id)
            .get_result::<BranchIdRow>(&mut conn)
            .optional()
            .map_err(|error| quota_db_error("resolve org branch", error))?
            .map(|row| row.id);
        }
    }

    let org_id = org.ok_or(BillingError::SubscriptionNotFound)?;
    Ok((org_id, branch))
}

/// Resolve the effective plan and limits for a branch/org pair using the
/// database contract + overrides. Exposed for UI/API reporting endpoints.
pub fn resolve_scope_for_branch(
    pool: &DbPool,
    branch_id: Option<Uuid>,
    org_id: Option<Uuid>,
) -> Result<ResolvedQuotaScope, BillingError> {
    resolve_organization_scope_with_pool(pool, org_id, branch_id)
}
