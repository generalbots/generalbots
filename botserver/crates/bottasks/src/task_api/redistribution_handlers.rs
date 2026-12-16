//! Revision-checked redistribution preview and execute endpoints (#4311).
//!
//! Reuses the shared deadline policy/candidate model so preview, explicit
//! approval and delegated automatic handoff evaluate the same facts. Capacity,
//! dependency state and the task revision are re-read inside one branch lock
//! before a move commits.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Timestamptz, Uuid as SqlUuid};
use std::sync::Arc;
use uuid::Uuid;

use crate::deadline_delivery::{load_candidates, task_skills};
use crate::deadline_store::{
    blocked_by_incomplete_dependency, deadline_detail, load_policy_for_task, load_task,
    reconcile_task_reminders, record_event, suppress_pending_jobs,
};
use crate::state::TasksState;
use crate::task_api::assignee;
use crate::task_api::deadline_rules::is_paused_status;
use crate::task_api::handlers::{
    internal_error_response, not_found_response, resolve_branch,
};
use crate::task_api::redistribution::{preview_redistribution, TaskContext};
use crate::task_api::viewer::viewer_user_id;
use crate::types::Task;

#[derive(Debug, serde::Deserialize)]
pub struct RedistributionPreviewRequest {
    #[serde(default)]
    pub expected_updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, serde::Deserialize)]
pub struct RedistributionExecuteRequest {
    pub backup_id: Uuid,
    #[serde(default)]
    pub approval: bool,
    #[serde(default)]
    pub expected_updated_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub request_id: Option<String>,
}

#[derive(QueryableByName)]
struct StoredResultRow {
    #[diesel(sql_type = Nullable<Text>)]
    result: Option<String>,
}

enum ExecuteError {
    BadRequest(String),
    Unauthorized(String),
    NotFound,
    Conflict(serde_json::Value),
    Database(String),
}

fn error_json(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(serde_json::json!({"error": code, "message": message})),
    )
        .into_response()
}

fn execute_error_response(error: ExecuteError) -> Response {
    match error {
        ExecuteError::BadRequest(message) => {
            error_json(StatusCode::BAD_REQUEST, "bad_request", &message)
        }
        ExecuteError::Unauthorized(message) => {
            error_json(StatusCode::UNAUTHORIZED, "auth_required", &message)
        }
        ExecuteError::NotFound => {
            error_json(StatusCode::NOT_FOUND, "not_found", "Task not found")
        }
        ExecuteError::Conflict(value) => (StatusCode::CONFLICT, Json(value)).into_response(),
        ExecuteError::Database(message) => internal_error_response(message),
    }
}

fn task_context(conn: &mut PgConnection, task: &Task, blocked: bool) -> TaskContext {
    let remaining = match (task.estimated_hours, task.actual_hours) {
        (Some(estimate), actual) if estimate.is_finite() && estimate > 0.0 => {
            let spent = actual
                .filter(|value| value.is_finite())
                .unwrap_or(0.0)
                .clamp(0.0, estimate);
            Some(((estimate - spent) * 10.0).round() / 10.0)
        }
        _ => None,
    };
    TaskContext {
        task_id: task.id,
        current_assignee: task.assignee_id,
        required_skills: task_skills(task),
        remaining_hours: remaining,
        blocked_by_incomplete_dependency: blocked,
        terminal: crate::deadline_store::task_is_closed(task) || is_paused_status(&task.status),
    }
}

pub async fn handle_redistribution_preview(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
    Json(payload): Json<RedistributionPreviewRequest>,
) -> Response {
    let task_id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return error_json(StatusCode::BAD_REQUEST, "bad_request", "Invalid task ID"),
    };
    let branch_id = resolve_branch(&state, &headers);
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => return internal_error_response(format!("Pool error: {error}")),
    };
    let task = match load_task(&mut conn, task_id, branch_id) {
        Ok(Some(task)) => task,
        Ok(None) => return not_found_response("Task not found".to_string()),
        Err(error) => return internal_error_response(error),
    };
    if let Some(expected) = payload.expected_updated_at {
        if task.updated_at != Some(expected) {
            return error_json(
                StatusCode::CONFLICT,
                "conflict",
                "Task changed since the preview was requested",
            );
        }
    }
    let blocker = match blocked_by_incomplete_dependency(&mut conn, &task) {
        Ok(blocker) => blocker,
        Err(error) => return internal_error_response(error),
    };
    let policy = match load_policy_for_task(&mut conn, &task) {
        Ok(policy) => policy,
        Err(error) => return internal_error_response(error),
    };
    let requires_approval = policy
        .as_ref()
        .map(|policy| !policy.permits_transfer())
        .unwrap_or(true);
    let context = task_context(&mut conn, &task, blocker.is_some());
    let candidates = match load_candidates(&mut conn, branch_id) {
        Ok(candidates) => candidates,
        Err(error) => return internal_error_response(error),
    };
    let preview = preview_redistribution(&context, &candidates, requires_approval);
    Json(serde_json::json!({
        "task_id": task.id,
        "task_updated_at": task.updated_at,
        "blocked_by_task_id": blocker,
        "preview": preview,
        "policy_mode": policy.as_ref().map(|row| row.mode.clone()),
        "writes": 0,
        "transfers": 0,
    }))
    .into_response()
}

pub async fn handle_redistribution_execute(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
    Json(payload): Json<RedistributionExecuteRequest>,
) -> Response {
    let task_id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return error_json(StatusCode::BAD_REQUEST, "bad_request", "Invalid task ID"),
    };
    let branch_id = resolve_branch(&state, &headers);
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => return internal_error_response(format!("Pool error: {error}")),
    };
    let Some(caller) = viewer_user_id(&mut conn, &headers) else {
        return execute_error_response(ExecuteError::Unauthorized(
            "Sign in to approve a transfer".to_string(),
        ));
    };
    let expected = match payload.expected_updated_at {
        Some(expected) => expected,
        None => {
            return execute_error_response(ExecuteError::BadRequest(
                "expected_updated_at is required".to_string(),
            ))
        }
    };
    let request_id = payload
        .request_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(String::from);

    let result = conn.transaction::<serde_json::Value, ExecuteError, _>(|conn| {
        diesel::sql_query("SELECT pg_advisory_xact_lock(hashtext($1))")
            .bind::<Text, _>(branch_id.to_string())
            .execute(conn)
            .map_err(|error| ExecuteError::Database(format!("lock error: {error}")))?;

        if let Some(request_id) = request_id.as_deref() {
            let stored = diesel::sql_query(
                "SELECT result::text AS result FROM task_redistribution_events \
                  WHERE branch_id = $1 AND request_id = $2",
            )
            .bind::<SqlUuid, _>(branch_id)
            .bind::<Text, _>(request_id)
            .get_result::<StoredResultRow>(conn)
            .optional()
            .map_err(|error| ExecuteError::Database(format!("idempotency lookup: {error}")))?;
            if let Some(stored) = stored {
                if let Some(text) = stored.result {
                    if let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&text) {
                        if let Some(object) = value.as_object_mut() {
                            object.insert("deduped".to_string(), serde_json::json!(true));
                        }
                        return Ok(value);
                    }
                }
                return Err(ExecuteError::Conflict(serde_json::json!({
                    "error": "conflict",
                    "message": "This transfer request was already processed"
                })));
            }
        }

        let task = match load_task(conn, task_id, branch_id) {
            Ok(Some(task)) => task,
            Ok(None) => return Err(ExecuteError::NotFound),
            Err(error) => return Err(ExecuteError::Database(error)),
        };
        if task.updated_at != Some(expected) {
            return Err(ExecuteError::Conflict(serde_json::json!({
                "error": "conflict",
                "message": "Task changed since the transfer preview",
                "current_updated_at": task.updated_at
            })));
        }
        if crate::deadline_store::task_is_closed(&task) || is_paused_status(&task.status) {
            return Err(ExecuteError::Conflict(serde_json::json!({
                "error": "task_closed",
                "message": "Closed or paused work cannot be transferred"
            })));
        }
        if let Some(blocker) = blocked_by_incomplete_dependency(conn, &task)
            .map_err(ExecuteError::Database)?
        {
            return Err(ExecuteError::Conflict(serde_json::json!({
                "error": "blocked_dependency",
                "message": format!("Task still waits for {blocker}"),
                "blocked_by_task_id": blocker
            })));
        }
        if task.assignee_id == Some(payload.backup_id) {
            return Err(ExecuteError::BadRequest(
                "That person already owns this task".to_string(),
            ));
        }
        if let Err(rejection) = assignee::resolve_assignee(conn, branch_id, payload.backup_id) {
            return Err(ExecuteError::BadRequest(rejection.message().to_string()));
        }

        let now = Utc::now();
        let policy = load_policy_for_task(conn, &task).map_err(ExecuteError::Database)?;
        let automatic = policy
            .as_ref()
            .is_some_and(|rule| rule.permits_transfer() && rule.is_active_at(now) && rule.approved_by.is_some());
        if !automatic && !payload.approval {
            return Err(ExecuteError::Conflict(serde_json::json!({
                "error": "approval_required",
                "message": "Approve this transfer explicitly before executing it"
            })));
        }
        let context = task_context(conn, &task, false);
        let candidates = load_candidates(conn, branch_id).map_err(ExecuteError::Database)?;
        let preview = preview_redistribution(&context, &candidates, !automatic);
        if automatic && preview.proposed_assignee != Some(payload.backup_id) {
            return Err(ExecuteError::BadRequest(
                "Only the proposed backup can be selected for automatic handoff".to_string(),
            ));
        }
        if !preview
            .eligible
            .iter()
            .any(|candidate| candidate.user_id == payload.backup_id)
        {
            let reason = preview
                .excluded
                .iter()
                .find(|candidate| candidate.user_id == payload.backup_id)
                .map(|candidate| format!("{:?}", candidate.reason))
                .unwrap_or_else(|| "Overloaded".to_string());
            return Err(ExecuteError::BadRequest(format!(
                "Selected backup is not eligible: {reason}"
            )));
        }

        let old_owner = task.assignee_id;
        let changed = diesel::sql_query(
            "UPDATE tasks SET assignee_id = $1, updated_at = $2 \
              WHERE id = $3 AND branch_id = $4 AND updated_at = $5 \
                AND assignee_id IS NOT DISTINCT FROM $6",
        )
        .bind::<SqlUuid, _>(payload.backup_id)
        .bind::<Timestamptz, _>(now)
        .bind::<SqlUuid, _>(task_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<Timestamptz, _>(expected)
        .bind::<Nullable<SqlUuid>, _>(old_owner)
        .execute(conn)
        .map_err(|error| ExecuteError::Database(format!("update error: {error}")))?;
        if changed == 0 {
            return Err(ExecuteError::Conflict(serde_json::json!({
                "error": "conflict",
                "message": "Task changed before the transfer executed"
            })));
        }
        let _ = suppress_pending_jobs(conn, branch_id, task_id, "owner_changed", Some(caller));
        let _ = record_event(
            conn,
            branch_id,
            task_id,
            Some(caller),
            "transfer_executed",
            serde_json::json!({
                "from": old_owner,
                "to": payload.backup_id,
                "approved_by": caller,
                "automatic": automatic,
                "preview": preview,
            }),
        );
        let updated = match load_task(conn, task_id, branch_id) {
            Ok(Some(task)) => task,
            Ok(None) => return Err(ExecuteError::NotFound),
            Err(error) => return Err(ExecuteError::Database(error)),
        };
        if let Err(error) = reconcile_task_reminders(conn, &updated) {
            return Err(ExecuteError::Database(error));
        }
        let detail = deadline_detail(conn, &updated).unwrap_or(serde_json::Value::Null);
        let event_id = Uuid::new_v4();
        let request_key = request_id.unwrap_or_else(|| format!("auto-{event_id}"));
        let response = serde_json::json!({
            "success": true,
            "deduped": false,
            "event_id": event_id,
            "request_id": request_key,
            "task_id": task_id,
            "from": old_owner,
            "to": payload.backup_id,
            "approved_by": caller,
            "automatic": automatic,
            "updated_at": updated.updated_at,
            "preview": preview,
            "task": updated,
            "deadline": detail,
        });
        let result_json = serde_json::to_string(&response)
            .map_err(|error| ExecuteError::Database(format!("result serialize: {error}")))?;
        diesel::sql_query(
            "INSERT INTO task_redistribution_events \
              (id, branch_id, task_id, request_id, actor_id, from_assignee_id, \
               to_assignee_id, decision, reason, policy, result, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'moved', $8, '{}'::jsonb, $9::jsonb, NOW())",
        )
        .bind::<SqlUuid, _>(event_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<SqlUuid, _>(task_id)
        .bind::<Text, _>(request_key)
        .bind::<Nullable<SqlUuid>, _>(Some(caller))
        .bind::<Nullable<SqlUuid>, _>(old_owner)
        .bind::<Nullable<SqlUuid>, _>(Some(payload.backup_id))
        .bind::<Text, _>(if automatic { "automatic_delegation" } else { "approved_transfer" })
        .bind::<Text, _>(result_json)
        .execute(conn)
        .map_err(|error| ExecuteError::Database(format!("event insert: {error}")))?;
        Ok(response)
    });

    match result {
        Ok(value) => Json(value).into_response(),
        Err(error) => execute_error_response(error),
    }
}
