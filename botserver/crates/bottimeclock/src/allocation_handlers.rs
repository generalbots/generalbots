//! HTTP handlers for confirmed Timeclock allocations (#4532/#4533/#4531).

use axum::extract::{Json, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

use crate::allocation::{AllocationUpsertRequest, TimeclockAllocation};
use crate::allocation_store;
use crate::employee_identity;
use botcore::shared::tenant::{branch_from_claims, user_id_from_request};

fn authenticated_branch(headers: &HeaderMap) -> Result<Uuid, (StatusCode, String)> {
    branch_from_claims(headers)
        .filter(|branch| !branch.is_nil())
        .ok_or_else(|| {
            (
                StatusCode::FORBIDDEN,
                "A validated workspace branch is required for task allocations.".to_string(),
            )
        })
}

#[derive(Debug, Deserialize, Default)]
pub struct AllocationQuery {
    #[serde(default)]
    pub workday: Option<NaiveDate>,
}

pub async fn list_allocations(
    headers: HeaderMap,
    Query(query): Query<AllocationQuery>,
) -> Result<Json<Vec<TimeclockAllocation>>, (StatusCode, String)> {
    let branch = authenticated_branch(&headers)?;
    let rows = allocation_store::list_allocations(branch, query.workday)?;
    Ok(Json(rows))
}

pub async fn upsert_allocation(
    headers: HeaderMap,
    Json(request): Json<AllocationUpsertRequest>,
) -> Result<Json<TimeclockAllocation>, (StatusCode, String)> {
    let branch = authenticated_branch(&headers)?;
    let user_id = user_id_from_request(&headers);
    employee_identity::authorize_allocation_write(
        branch,
        user_id.as_deref(),
        request.employee_id,
        request.source_task_id,
    )?;
    let saved = allocation_store::upsert_allocation(branch, &request)?;
    Ok(Json(saved))
}
