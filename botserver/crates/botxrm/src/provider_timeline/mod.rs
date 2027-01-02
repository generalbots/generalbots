//! Selling-organization customer timeline for the XRM app (#4238).
//!
//! `GET /api/xrm/provider-timeline` returns the authorized seller workspaces,
//! exact deduplicated event counts, timestamps, owners, server-resolved deep
//! links, open review items and retry capability for the signed-in staff
//! member. `POST /api/xrm/provider-timeline/retry` queues an audited safe
//! projection retry without touching payment or provisioning tables.

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use diesel::prelude::*;
use diesel::sql_types::{Jsonb, Nullable, Text, Uuid as DieselUuid};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;

use crate::CrateState;

pub mod auth;
pub mod query;
pub mod summary;

#[cfg(test)]
mod tests;

use auth::{Grant, Scope};

#[derive(Debug)]
pub struct ProviderTimelineError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

impl ProviderTimelineError {
    #[must_use]
    pub fn unauthenticated() -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            code: "unauthenticated",
            message: "Authentication is required.".to_string(),
        }
    }

    #[must_use]
    pub fn forbidden() -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            code: "forbidden",
            message: "You do not have access to this selling-organization workspace.".to_string(),
        }
    }

    #[must_use]
    pub fn scope_denied(scope: &str) -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            code: "scope_denied",
            message: format!("This action requires the {scope} grant."),
        }
    }

    #[must_use]
    pub fn invalid_input(message: &str) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code: "invalid_input",
            message: message.to_string(),
        }
    }

    #[must_use]
    pub fn not_found(message: &str) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            code: "not_found",
            message: message.to_string(),
        }
    }

    #[must_use]
    pub fn database() -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "internal_error",
            message: "The customer timeline could not be loaded.".to_string(),
        }
    }
}

impl IntoResponse for ProviderTimelineError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(json!({ "error": self.code, "message": self.message })),
        )
            .into_response()
    }
}

#[derive(Debug, Deserialize, Default)]
pub struct TimelineQuery {
    pub provider: Option<Uuid>,
    pub customer: Option<Uuid>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct RetryBody {
    pub provider_org_id: Uuid,
    pub customer_org_id: Option<Uuid>,
    pub reason: String,
}

fn pool_error<E: std::fmt::Display>(error: E) -> ProviderTimelineError {
    log::error!("XRM provider timeline DB pool failed: {error}");
    ProviderTimelineError::database()
}

/// `GET /api/xrm/provider-timeline`
pub async fn get_provider_timeline(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<TimelineQuery>,
) -> Result<Json<serde_json::Value>, ProviderTimelineError> {
    let mut conn = state.db_pool.get().map_err(pool_error)?;
    let (user_id, email) = auth::resolve_actor(&mut conn, &headers)?;
    let grants = auth::load_grants(&mut conn, user_id, &email)?;
    let data = query::build_response(
        &mut conn,
        &grants,
        query.provider,
        query.customer,
        query.limit,
        None,
    )?;
    Ok(Json(data))
}

/// `GET /api/xrm/accounts/:id/saas-activity` — account-scoped seller timeline
/// for provider-owned accounts (same JSON contract as provider-timeline).
pub async fn get_account_saas_activity(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Path(account_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, ProviderTimelineError> {
    let mut conn = state.db_pool.get().map_err(pool_error)?;
    let workspace = crate::authz::workspace(&state, &mut conn, &headers, &principal).map_err(
        |(status, message)| ProviderTimelineError {
            status,
            code: "workspace_denied",
            message,
        },
    )?;
    let (provider_org_id, customer_org_id) =
        query::account_provider_context(&mut conn, workspace.branch_id, account_id)?
            .ok_or_else(|| ProviderTimelineError::not_found("Provider account not found."))?;
    let (user_id, email) = auth::resolve_actor(&mut conn, &headers)?;
    let grants = auth::load_grants(&mut conn, user_id, &email)?;
    let data = query::build_response(
        &mut conn,
        &grants,
        Some(provider_org_id),
        Some(customer_org_id),
        Some(200),
        Some(account_id),
    )?;
    Ok(Json(data))
}

fn ensure_customer_link(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
    customer_org_id: Uuid,
) -> Result<(), ProviderTimelineError> {
    #[derive(QueryableByName)]
    struct ExistsRow {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        present: bool,
    }
    let present = diesel::sql_query(
        "SELECT EXISTS( \
           SELECT 1 FROM provider_commercial_links \
            WHERE provider_org_id = $1 AND customer_org_id = $2 AND link_kind = 'account') \
         AS present",
    )
    .bind::<DieselUuid, _>(provider_org_id)
    .bind::<DieselUuid, _>(customer_org_id)
    .get_result::<ExistsRow>(conn)
    .map_err(|_| ProviderTimelineError::database())?
    .present;
    if present {
        Ok(())
    } else {
        Err(ProviderTimelineError::not_found(
            "Customer not found in this selling organization.",
        ))
    }
}

fn record_retry_audit(
    conn: &mut PgConnection,
    grant: &Grant,
    user_id: Option<Uuid>,
    email: &str,
    customer_org_id: Option<Uuid>,
    reason: &str,
) -> Result<(), ProviderTimelineError> {
    let entity_id = customer_org_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| grant.provider_org_id.to_string());
    diesel::sql_query(
        "INSERT INTO provider_audit_log \
         (id, provider_org_id, actor_user_id, actor_email, action, entity, entity_id, \
          reason, details, created_at) \
         VALUES ($1, $2, $3, $4, 'sync_retry', 'provider_customer', $5, $6, $7, NOW())",
    )
    .bind::<DieselUuid, _>(Uuid::new_v4())
    .bind::<DieselUuid, _>(grant.provider_org_id)
    .bind::<Nullable<DieselUuid>, _>(user_id)
    .bind::<Text, _>(email)
    .bind::<Text, _>(&entity_id)
    .bind::<Text, _>(reason)
    .bind::<Jsonb, _>(json!({
        "safe_retry": true,
        "payment_rerun": false,
        "source": "xrm_provider_timeline",
    }))
    .execute(conn)
    .map_err(|error| {
        log::warn!("XRM provider timeline retry audit failed: {error}");
        ProviderTimelineError::database()
    })?;
    Ok(())
}

/// `POST /api/xrm/provider-timeline/retry` — authorized operators only.
pub async fn retry_provider_timeline(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(body): Json<RetryBody>,
) -> Result<Json<serde_json::Value>, ProviderTimelineError> {
    let mut conn = state.db_pool.get().map_err(pool_error)?;
    let (user_id, email) = auth::resolve_actor(&mut conn, &headers)?;
    let grants = auth::load_grants(&mut conn, user_id, &email)?;
    let grant = grants
        .iter()
        .find(|grant| grant.provider_org_id == body.provider_org_id)
        .ok_or_else(ProviderTimelineError::forbidden)?;
    if !grant.can_retry() {
        return Err(ProviderTimelineError::scope_denied("support_retry"));
    }
    let reason = body.reason.trim();
    if reason.chars().count() < 4 {
        return Err(ProviderTimelineError::invalid_input(
            "A retry reason of at least 4 characters is required.",
        ));
    }
    if let Some(customer_org_id) = body.customer_org_id {
        ensure_customer_link(&mut conn, grant.provider_org_id, customer_org_id)?;
    }
    record_retry_audit(
        &mut conn,
        grant,
        user_id,
        &email,
        body.customer_org_id,
        reason,
    )?;
    let provider_org_id = grant.provider_org_id;
    let customer_org_id = body.customer_org_id;
    let branch_id = grant.operating_branch_id;
    drop(conn);
    let summary = botcloud::integration::retry_provider_events(
        &state.db_pool,
        provider_org_id,
        customer_org_id,
        branch_id,
    )
    .map_err(|error| {
        log::warn!("XRM provider timeline retry failed: {error}");
        ProviderTimelineError::database()
    })?;
    let mut conn = state.db_pool.get().map_err(pool_error)?;
    diesel::sql_query(
        "UPDATE provider_review_items r \
            SET status = 'resolved', resolved_at = NOW(), updated_at = NOW() \
          WHERE r.provider_org_id = $1 AND r.status = 'open' \
            AND ($2::uuid IS NULL OR r.customer_org_id = $2) \
            AND (r.event_id IS NULL OR EXISTS ( \
                SELECT 1 FROM provider_commercial_events e \
                 WHERE e.id = r.event_id AND e.status = 'processed'))",
    )
    .bind::<DieselUuid, _>(provider_org_id)
    .bind::<Nullable<DieselUuid>, _>(customer_org_id)
    .execute(&mut conn)
    .map_err(|error| {
        log::warn!("XRM provider timeline review resolution failed: {error}");
        ProviderTimelineError::database()
    })?;
    Ok(Json(json!({
        "status": "retried",
        "provider_org_id": provider_org_id,
        "customer_org_id": customer_org_id,
        "summary": {
            "processed": summary.processed,
            "review": summary.review,
            "failed": summary.failed,
        },
    })))
}
