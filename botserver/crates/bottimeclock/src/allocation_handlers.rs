//! HTTP handlers for confirmed Timeclock allocations (#4532/#4533/#4531).

use axum::extract::{Json, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

use crate::allocation::{AllocationUpsertRequest, TimeclockAllocation};
use crate::allocation_store;
use crate::employee_identity;
use botcore::shared::tenant::user_id_from_request;

use crate::handlers::resolve_branch as authenticated_branch;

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
    use crate::workday_access::{connect, parse_user, resolve_self_employee};
    let user = parse_user(user_id_from_request(&headers).as_deref())
        .map_err(|e| (e.status, e.message))?;
    let mut conn = connect().map_err(|e| (e.status, e.message))?;
    let employee = resolve_self_employee(branch, &mut conn, user)
        .map_err(|e| (e.status, e.message))?
        .filter(|(_, access)| access.can_allocate)
        .map(|(id, _)| id)
        .ok_or_else(|| (StatusCode::FORBIDDEN, "Verified employee link required".to_string()))?;
    drop(conn);
    let rows = allocation_store::employee_allocations(branch, employee, query.workday)?;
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
