//! LLM usage/allowance endpoint for the Cloud dashboard (#4647).

use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use diesel::prelude::*;
use diesel::sql_types::Uuid as SqlUuid;
use serde_json::json;
use uuid::Uuid;

use crate::SaasService;

#[derive(QueryableByName)]
struct BranchOrgRow {
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
}

/// `GET /api/cloud/llm/usage` — durable platform LLM allowance and real
/// per-bot/day/month usage for the authenticated caller's organization.
pub async fn get_llm_usage(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Result<Json<botbilling::llm_budget::LlmUsageSummary>, (StatusCode, Json<serde_json::Value>)> {
    let error = |status: StatusCode, code: &str| {
        (
            status,
            Json(json!({ "error": code })),
        )
    };
    let mut conn = service
        .pool()
        .get()
        .map_err(|_| error(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    let branch_id = crate::api::get_branch_id_from_jwt(&headers, &mut conn)
        .map_err(|_| error(StatusCode::UNAUTHORIZED, "unauthorized"))?
        .filter(|id| !id.is_nil())
        .ok_or_else(|| error(StatusCode::UNAUTHORIZED, "unauthorized"))?;
    let org_id = diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<SqlUuid, _>(branch_id)
        .get_result::<BranchOrgRow>(&mut conn)
        .map_err(|_| error(StatusCode::NOT_FOUND, "organization_not_found"))?
        .org_id;
    drop(conn);
    let summary = botbilling::llm_budget::llm_usage_summary(
        service.pool(),
        org_id,
        branch_id,
        None,
    )
    .map_err(|_| error(StatusCode::SERVICE_UNAVAILABLE, "llm_budget_unavailable"))?;
    Ok(Json(summary))
}
