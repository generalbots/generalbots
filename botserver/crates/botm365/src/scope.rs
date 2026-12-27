//! Tenant scope helpers shared by the o365 handlers.
//!
//! Verified JWT claims keep precedence; opaque suite sessions resolve their
//! organization's active branch from the session cache. Only when neither is
//! available do we fall back to the global nil branch, matching the original
//! #734 contract.

use axum::http::HeaderMap;
use diesel::OptionalExtension;
use diesel::RunQueryDsl;
use uuid::Uuid;

use botsecurity_core::tenant::{
    branch_from_claims, branch_from_request, org_from_claims, org_from_request,
};

/// Resolve the caller's workspace branch.
pub fn branch(headers: &HeaderMap, conn: &mut diesel::PgConnection) -> Uuid {
    branch_from_claims(headers)
        .or_else(|| branch_from_request(headers, conn))
        .unwrap_or_else(Uuid::nil)
}

/// Resolve the caller's organization, falling back to the branch's owner.
pub fn organization(headers: &HeaderMap, conn: &mut diesel::PgConnection, branch: Uuid) -> Uuid {
    if let Some(org) = org_from_claims(headers).or_else(|| org_from_request(headers)) {
        return org;
    }
    if branch.is_nil() {
        return Uuid::nil();
    }
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
    }
    diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<Row>(conn)
        .optional()
        .ok()
        .flatten()
        .map(|row| row.org_id)
        .unwrap_or_else(Uuid::nil)
}

/// Pick the branch's default bot, or the nil bot for the global fallback.
pub fn bot(conn: &mut diesel::PgConnection, branch: Uuid) -> Uuid {
    if branch.is_nil() {
        return Uuid::nil();
    }
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    diesel::sql_query(
        "SELECT id FROM bots WHERE branch_id = $1 \
         ORDER BY is_default_for_branch DESC NULLS LAST, created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<Row>(conn)
    .optional()
    .ok()
    .flatten()
    .map(|row| row.id)
    .unwrap_or_else(Uuid::nil)
}
