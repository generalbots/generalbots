//! HTTP handlers for confirmed Timeclock allocations (#4532/#4533).

use axum::extract::{Json, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

use crate::allocation::{AllocationUpsertRequest, TimeclockAllocation};
use crate::allocation_store;
use botcore::shared::tenant::branch_from_claims;

fn resolve_branch(headers: &HeaderMap) -> Uuid {
    branch_from_claims(headers).unwrap_or_else(Uuid::nil)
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
    let branch = resolve_branch(&headers);
    let rows = allocation_store::list_allocations(branch, query.workday)?;
    Ok(Json(rows))
}

pub async fn upsert_allocation(
    headers: HeaderMap,
    Json(request): Json<AllocationUpsertRequest>,
) -> Result<Json<TimeclockAllocation>, (StatusCode, String)> {
    let branch = resolve_branch(&headers);
    let saved = allocation_store::upsert_allocation(branch, &request)?;
    Ok(Json(saved))
}
