//! Read-only redistribution preview endpoint (#4311).

use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
};
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::state::TasksState;
use crate::task_api::handlers::{
    internal_error_response, not_found_response, resolve_branch,
};
use crate::task_api::redistribution::{
    evaluate_redistribution, RedistributionCandidateInput, RedistributionEvaluation,
    RedistributionPolicy,
};
use crate::task_api::redistribution_candidates::{
    build_task, load_branch_tasks, load_last_owner_response, moved_in_window, recent_owners,
};
use crate::task_api::redistribution_support::{
    error_response, evaluation_response, load_candidates_for, rejection_response,
    validate_candidate_hints,
};

#[derive(Debug, serde::Deserialize)]
pub struct RedistributionPreviewRequest {
    #[serde(default)]
    pub policy: RedistributionPolicy,
    #[serde(default)]
    pub candidates: Vec<RedistributionCandidateInput>,
    #[serde(default)]
    pub expected_updated_at: Option<DateTime<Utc>>,
}

async fn preview_inner(
    state: &Arc<TasksState>,
    headers: &HeaderMap,
    task_id: Uuid,
    payload: RedistributionPreviewRequest,
) -> Result<Value, Response> {
    let branch_id = resolve_branch(state, headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|error| internal_error_response(format!("Pool error: {error}")))?;
    let branch_tasks = load_branch_tasks(&mut conn, branch_id)
        .map_err(internal_error_response)?;
    let snapshot = branch_tasks
        .iter()
        .find(|row| row.id == task_id)
        .cloned()
        .ok_or_else(|| not_found_response("Task not found".to_string()))?;
    if let Some(expected) = payload.expected_updated_at {
        if snapshot.updated_at != Some(expected) {
            return Err((
                StatusCode::CONFLICT,
                Json(json!({
                    "error": "conflict",
                    "message": "Task changed since the preview was requested",
                    "current_updated_at": snapshot.updated_at
                })),
            )
                .into_response());
        }
    }
    let last_response = load_last_owner_response(&mut conn, task_id)
        .map_err(internal_error_response)?;
    let owners = recent_owners(&mut conn, task_id).map_err(internal_error_response)?;
    let task = build_task(&snapshot, &branch_tasks, last_response);
    let now = Utc::now();
    let mut policy = payload.policy;
    policy.moves_in_window = moved_in_window(&mut conn, task_id, now, policy.cooldown_days)
        .map_err(internal_error_response)?;
    let candidates = load_candidates_for(
        &mut conn,
        branch_id,
        &snapshot,
        &task,
        &branch_tasks,
        &payload.candidates,
        now,
    )
    .map_err(internal_error_response)?;
    let evaluation = evaluate_redistribution(&task, &candidates, &policy, &owners, now);
    Ok(json!({
        "evaluation": evaluation,
        "task_updated_at": snapshot.updated_at,
        "previewed_at": now,
    }))
}

pub async fn handle_redistribution_preview(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
    payload: Result<Json<RedistributionPreviewRequest>, JsonRejection>,
) -> Response {
    let task_id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return error_response(StatusCode::BAD_REQUEST, "bad_request", "Invalid task ID"),
    };
    let payload = match payload {
        Ok(Json(payload)) => payload,
        Err(rejection) => return rejection_response(rejection),
    };
    if let Err(response) = validate_candidate_hints(&payload.candidates) {
        return response;
    }
    match preview_inner(&state, &headers, task_id, payload).await {
        Ok(value) => {
            let evaluation = value.get("evaluation").cloned().unwrap_or(Value::Null);
            match serde_json::from_value::<RedistributionEvaluation>(evaluation) {
                Ok(evaluation) => evaluation_response(
                    &evaluation,
                    value
                        .get("task_updated_at")
                        .cloned()
                        .and_then(|raw| serde_json::from_value::<Option<DateTime<Utc>>>(raw).ok())
                        .flatten(),
                    value
                        .get("previewed_at")
                        .cloned()
                        .and_then(|raw| serde_json::from_value::<Option<DateTime<Utc>>>(raw).ok())
                        .flatten(),
                ),
                Err(error) => {
                    internal_error_response(format!("Redistribution response error: {error}"))
                }
            }
        }
        Err(response) => response,
    }
}
