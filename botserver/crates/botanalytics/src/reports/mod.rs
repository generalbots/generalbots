//! Business reports: XRM, billing and support report cards rendered as HTML
//! fragments for the analytics app. Each handler resolves the caller's
//! workspace branch from verified request credentials so reports stay
//! tenant-scoped and sample/tenant data appears instead of a nil default.

pub(crate) use std::sync::Arc;
pub(crate) use axum::extract::State;
pub(crate) use axum::http::HeaderMap;
pub(crate) use axum::response::Html;
pub(crate) use axum::Extension;
pub(crate) use chrono::Utc;
pub(crate) use diesel::RunQueryDsl;
pub(crate) use serde::Deserialize;
pub(crate) use uuid::Uuid;
pub(crate) use crate::{AuthenticatedUser, DbPool, GetDefaultBotFn};

pub struct ReportsState {
    pub pool: Arc<DbPool>,
    pub default_bot: Arc<GetDefaultBotFn>,
}

#[derive(diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct BranchIdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

fn branch_for_org(conn: &mut diesel::PgConnection, org_id: Uuid) -> Option<Uuid> {
    use diesel::OptionalExtension;
    let row = diesel::sql_query(
        "SELECT id FROM branches WHERE org_id = $1 AND is_active = true \
         ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .get_result::<BranchIdRow>(conn)
    .optional()
    .ok()
    .flatten()?;
    Some(row.id)
}

fn first_active_branch(conn: &mut diesel::PgConnection) -> Option<Uuid> {
    use diesel::OptionalExtension;
    let row = diesel::sql_query(
        "SELECT id FROM branches WHERE is_active = true ORDER BY created_at ASC LIMIT 1",
    )
    .get_result::<BranchIdRow>(conn)
    .optional()
    .ok()
    .flatten()?;
    Some(row.id)
}

/// Resolves the workspace branch for a report fragment from verified
/// credentials instead of the legacy nil default, so sample and tenant data
/// actually appear and never leak across branches.
pub(crate) fn resolve_report_branch(
    state: &ReportsState,
    headers: &HeaderMap,
    user: &AuthenticatedUser,
    conn: &mut diesel::PgConnection,
) -> Uuid {
    if let Some(branch) = botsecurity_core::tenant::branch_from_request(headers, conn) {
        if !branch.is_nil() {
            return branch;
        }
    }
    if let Some(org_id) = user.organization_id.filter(|org| !org.is_nil()) {
        if let Some(branch) = branch_for_org(conn, org_id) {
            return branch;
        }
    }
    let local = user
        .metadata
        .get("desktop_local")
        .map(|value| value == "true")
        .unwrap_or(false);
    if local || user.is_super_admin() {
        if let Some(branch) = first_active_branch(conn) {
            return branch;
        }
    }
    (state.default_bot)(conn)
}

#[derive(Debug, diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    label: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    count: i64,
}

#[derive(Debug, diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct ValueRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
    value: Option<bigdecimal::BigDecimal>,
}

#[derive(Debug, diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct AvgRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Double>)]
    avg: Option<f64>,
}

#[derive(Deserialize)]
pub struct ReportQuery {
    pub q: Option<String>,
}

mod count_rows;
mod billing_payments;
mod support;
pub mod receipt_core;

pub use count_rows::*;
pub use billing_payments::*;
pub use support::*;
