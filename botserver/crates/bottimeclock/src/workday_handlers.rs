//! HTTP handlers for the Timeclock workday allocation view and task actions (#4532).

use axum::extract::{Json, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use botcore::shared::tenant::{
    branch_from_claims, branch_from_request, org_from_request, user_id_from_request,
};

use crate::workday_service;
use crate::workday_view::{AllocationError, TaskAllocationOutcome, TaskAllocationRequest, WorkdayView};

type ApiError = (StatusCode, Json<serde_json::Value>);

fn json_error(status: StatusCode, code: &str, message_key: &str, message: &str) -> ApiError {
    (
        status,
        Json(json!({
            "error": message,
            "code": code,
            "message_key": message_key,
        })),
    )
}

fn to_api_error(error: AllocationError) -> ApiError {
    json_error(error.status, &error.code, error.message_key, &error.message)
}

fn branch_or_error(headers: &HeaderMap) -> Result<Uuid, ApiError> {
    if let Some(branch) = branch_from_claims(headers).filter(|branch| !branch.is_nil()) {
        return Ok(branch);
    }
    // Browser suite logins use an opaque cookie session. Resolve the verified
    // session organization to its active workspace branch, matching the
    // Timeclock punch handlers and the Tasks API.
    if org_from_request(headers).is_some() {
        if let Ok(pool) = crate::db::pool() {
            if let Ok(mut conn) = pool.get() {
                if let Some(branch) = branch_from_request(headers, &mut conn)
                    .filter(|branch| !branch.is_nil())
                {
                    return Ok(branch);
                }
            }
        }
    }
    Err(json_error(
        StatusCode::FORBIDDEN,
        "missing_branch",
        "timeclock-allocation-cross-branch",
        "A validated workspace branch is required for task allocations.",
    ))
}

#[derive(Debug, Default, Deserialize)]
pub struct WorkdayQuery {
    #[serde(default)]
    pub employee_id: Option<String>,
    #[serde(default)]
    pub workday: Option<String>,
}

fn parse_workday_query(query: &WorkdayQuery) -> Result<(Option<Uuid>, Option<NaiveDate>), ApiError> {
    let employee_id = match query.employee_id.as_deref().map(str::trim) {
        Some(value) if !value.is_empty() => Some(Uuid::parse_str(value).map_err(|_| {
            json_error(
                StatusCode::BAD_REQUEST,
                "invalid_employee",
                "timeclock-allocation-error",
                "Choose a valid employee.",
            )
        })?),
        _ => None,
    };
    let workday = match query.workday.as_deref().map(str::trim) {
        Some(value) if !value.is_empty() => Some(NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(|_| {
            json_error(
                StatusCode::BAD_REQUEST,
                "invalid_workday",
                "timeclock-allocation-error",
                "Use the workday format YYYY-MM-DD.",
            )
        })?),
        _ => None,
    };
    Ok((employee_id, workday))
}

/// `GET /api/timeclock/workday` — reconciled assigned/unassigned minutes, the
/// active task and today's task rows for the signed-in worker or a scoped
/// employee.
pub async fn get_workday(
    headers: HeaderMap,
    Query(query): Query<WorkdayQuery>,
) -> Result<Json<WorkdayView>, ApiError> {
    let branch = branch_or_error(&headers)?;
    let (employee_id, workday) = parse_workday_query(&query)?;
    let user = user_id_from_request(&headers);
    let view = workday_service::workday_view_for_user(
        branch,
        user.as_deref(),
        employee_id,
        workday,
    )
    .map_err(to_api_error)?;
    Ok(Json(view))
}

/// `POST /api/timeclock/workday/task` — start, switch or stop the active task.
/// A missing/null `task_id` clears the active task without ending the shift.
pub async fn set_task_allocation(
    headers: HeaderMap,
    Json(request): Json<TaskAllocationRequest>,
) -> Result<Json<TaskAllocationOutcome>, ApiError> {
    let branch = branch_or_error(&headers)?;
    let user = user_id_from_request(&headers);
    let outcome =
        workday_service::set_task_allocation(branch, user.as_deref(), &request)
            .map_err(to_api_error)?;
    Ok(Json(outcome))
}

/// `GET /api/timeclock/workday/tasks` — branch-scoped tasks available to the
/// verified worker, distinguishing same-named tasks by id/project.
pub async fn list_workday_tasks(
    headers: HeaderMap,
    Query(query): Query<WorkdayQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let branch = branch_or_error(&headers)?;
    let (employee_id, _) = parse_workday_query(&query)?;
    let user = user_id_from_request(&headers);
    let tasks = workday_service::list_available_tasks(
        branch,
        user.as_deref(),
        employee_id,
    )
    .map_err(to_api_error)?;
    Ok(Json(json!({ "tasks": tasks })))
}

/// `POST /api/timeclock/workday/reconcile` — retries a pending downstream
/// allocation sync for the verified worker.
pub async fn reconcile_workday(
    headers: HeaderMap,
    Query(query): Query<WorkdayQuery>,
) -> Result<Json<WorkdayView>, ApiError> {
    let branch = branch_or_error(&headers)?;
    let (employee_id, workday) = parse_workday_query(&query)?;
    let user = user_id_from_request(&headers);
    let view = workday_service::reconcile_workday_for_user(
        branch,
        user.as_deref(),
        employee_id,
        workday,
    )
    .map_err(to_api_error)?;
    Ok(Json(view))
}
