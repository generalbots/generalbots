//! HTTP preview/execute endpoints for overdue-work redistribution (#4311).

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::OptionalExtension;
use diesel::sql_types::{Array, Float8, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use std::sync::Arc;
use uuid::Uuid;

use crate::state::TasksState;
use crate::task_api::assignee::{resolve_assignee, AssigneeRejection};
use crate::task_api::deadline_rules::is_risk_eligible;
use crate::task_api::handlers::resolve_branch;
use crate::task_api::redistribution::{
    evaluate_redistribution, remaining_hours, RedistributionCandidateInput, RedistributionPolicy,
    RedistributionTask,
};

#[derive(Debug, Clone, QueryableByName)]
struct TaskSnapshot {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    assignee_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    project_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    due_date: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Float8>)]
    estimated_hours: Option<f64>,
    #[diesel(sql_type = Nullable<Float8>)]
    actual_hours: Option<f64>,
    #[diesel(sql_type = Nullable<Array<Nullable<Text>>>)]
    tags: Option<Vec<Option<String>>>,
    #[diesel(sql_type = Nullable<Array<Nullable<SqlUuid>>>)]
    dependencies: Option<Vec<Option<Uuid>>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, QueryableByName)]
struct OwnerEventRow {
    #[diesel(sql_type = Nullable<SqlUuid>)]
    from_assignee_id: Option<Uuid>,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(Debug, QueryableByName)]
struct StoredResultRow {
    #[diesel(sql_type = Nullable<Text>)]
    result: Option<String>,
}

#[derive(Debug, QueryableByName)]
struct UpdatedAtRow {
    #[diesel(sql_type = Nullable<Timestamptz>)]
    updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, serde::Deserialize)]
pub struct RedistributionPreviewRequest {
    #[serde(default)]
    pub policy: RedistributionPolicy,
    #[serde(default)]
    pub candidates: Vec<RedistributionCandidateInput>,
}

#[derive(Debug, serde::Deserialize)]
pub struct RedistributionExecuteRequest {
    #[serde(default)]
    pub policy: RedistributionPolicy,
    #[serde(default)]
    pub candidates: Vec<RedistributionCandidateInput>,
    #[serde(default)]
    pub expected_updated_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub approved: bool,
    #[serde(default)]
    pub request_id: Option<String>,
}

enum ExecuteError {
    BadRequest(String),
    Forbidden(String),
    NotFound,
    Conflict(serde_json::Value),
    Database(String),
}

fn error_response(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(serde_json::json!({"error": code, "message": message})),
    )
        .into_response()
}

fn execute_error_response(error: ExecuteError) -> Response {
    match error {
        ExecuteError::BadRequest(message) => {
            error_response(StatusCode::BAD_REQUEST, "bad_request", &message)
        }
        ExecuteError::Forbidden(message) => {
            error_response(StatusCode::FORBIDDEN, "forbidden", &message)
        }
        ExecuteError::NotFound => {
            error_response(StatusCode::NOT_FOUND, "not_found", "Task not found")
        }
        ExecuteError::Conflict(value) => (StatusCode::CONFLICT, Json(value)).into_response(),
        ExecuteError::Database(message) => {
            log::error!("Task redistribution failed: {message}");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                "Could not update task redistribution",
            )
        }
    }
}

fn load_branch_tasks(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> QueryResult<Vec<TaskSnapshot>> {
    diesel::sql_query(
        "SELECT id, status, assignee_id, project_id, due_date, estimated_hours, actual_hours, \
                tags, dependencies, updated_at \
           FROM tasks WHERE branch_id = $1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .load::<TaskSnapshot>(conn)
}

fn dependencies_of(task: &TaskSnapshot) -> Vec<Uuid> {
    task.dependencies
        .clone()
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .collect()
}

fn task_skills(tags: Option<&[Option<String>]>) -> Vec<String> {
    tags.unwrap_or(&[])
        .iter()
        .flatten()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect()
}

fn build_task(snapshot: &TaskSnapshot, branch_tasks: &[TaskSnapshot]) -> RedistributionTask {
    let dependency_ids = dependencies_of(snapshot);
    let mut dependency_statuses = Vec::new();
    let mut dependency_assignee_ids = Vec::new();
    for dependency in &dependency_ids {
        if let Some(row) = branch_tasks.iter().find(|row| row.id == *dependency) {
            dependency_statuses.push((*dependency, row.status.clone()));
            if let Some(assignee) = row.assignee_id {
                dependency_assignee_ids.push(assignee);
            }
        }
    }
    RedistributionTask {
        id: snapshot.id,
        status: snapshot.status.clone(),
        assignee_id: snapshot.assignee_id,
        project_id: snapshot.project_id,
        due_date: snapshot.due_date,
        estimated_hours: snapshot.estimated_hours,
        actual_hours: snapshot.actual_hours,
        required_skills: task_skills(snapshot.tags.as_deref()),
        dependency_ids,
        dependency_statuses,
        dependency_assignee_ids,
        last_owner_response_at: None,
    }
}

fn recent_owners(
    conn: &mut PgConnection,
    task_id: Uuid,
) -> Result<Vec<(Uuid, DateTime<Utc>)>, diesel::result::Error> {
    let rows = diesel::sql_query(
        "SELECT from_assignee_id, created_at FROM task_redistribution_events \
          WHERE task_id = $1 AND decision = 'moved' ORDER BY created_at DESC LIMIT 20",
    )
    .bind::<SqlUuid, _>(task_id)
    .load::<OwnerEventRow>(conn)?;
    Ok(rows
        .into_iter()
        .filter_map(|row| row.from_assignee_id.map(|id| (id, row.created_at)))
        .collect())
}

fn authoritative_candidates(
    conn: &mut PgConnection,
    branch_id: Uuid,
    moving_task_id: Uuid,
    branch_tasks: &[TaskSnapshot],
    candidates: &[RedistributionCandidateInput],
) -> Result<Vec<RedistributionCandidateInput>, diesel::result::Error> {
    let mut out = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let mut adjusted = candidate.clone();
        if let Err(rejection) = resolve_assignee(conn, branch_id, candidate.user_id) {
            match rejection {
                AssigneeRejection::Inactive => adjusted.active = false,
                AssigneeRejection::Unknown | AssigneeRejection::NotAMember => {
                    adjusted.active = false;
                    adjusted.on_leave = false;
                }
            }
        }
        let mut committed = 0.0;
        let mut unknown = false;
        for row in branch_tasks {
            if row.id == moving_task_id
                || row.assignee_id != Some(candidate.user_id)
                || !is_risk_eligible(&row.status)
            {
                continue;
            }
            match remaining_hours(row.estimated_hours, row.actual_hours) {
                Some(hours) => committed += hours,
                None => unknown = true,
            }
        }
        adjusted.committed_hours = if unknown { None } else { Some((committed * 10.0).round() / 10.0) };
        adjusted.active_work_unknown = unknown;
        out.push(adjusted);
    }
    Ok(out)
}

pub async fn handle_redistribution_preview(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
    Json(payload): Json<RedistributionPreviewRequest>,
) -> Response {
    let task_id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return error_response(StatusCode::BAD_REQUEST, "bad_request", "Invalid task ID"),
    };
    let branch_id = resolve_branch(&state, &headers);
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => return execute_error_response(ExecuteError::Database(error.to_string())),
    };
    let branch_tasks = match load_branch_tasks(&mut conn, branch_id) {
        Ok(rows) => rows,
        Err(error) => return execute_error_response(ExecuteError::Database(error.to_string())),
    };
    let Some(snapshot) = branch_tasks.iter().find(|row| row.id == task_id) else {
        return execute_error_response(ExecuteError::NotFound);
    };
    let task = build_task(snapshot, &branch_tasks);
    let owners = match recent_owners(&mut conn, task_id) {
        Ok(rows) => rows,
        Err(error) => return execute_error_response(ExecuteError::Database(error.to_string())),
    };
    let candidates = match authoritative_candidates(
        &mut conn,
        branch_id,
        task_id,
        &branch_tasks,
        &payload.candidates,
    ) {
        Ok(rows) => rows,
        Err(error) => return execute_error_response(ExecuteError::Database(error.to_string())),
    };
    let preview = evaluate_redistribution(&task, &candidates, &payload.policy, &owners, Utc::now());
    Json(preview).into_response()
}

pub async fn handle_redistribution_execute(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
    Json(payload): Json<RedistributionExecuteRequest>,
) -> Response {
    let task_id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return error_response(StatusCode::BAD_REQUEST, "bad_request", "Invalid task ID"),
    };
    let branch_id = resolve_branch(&state, &headers);
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => return execute_error_response(ExecuteError::Database(error.to_string())),
    };
    let actor = crate::task_api::utils::session_user_id(&mut conn, &headers);
    if payload.policy.mode.eq_ignore_ascii_case("automatic") {
        if let (Some(authorized), Some(actor)) =
            (payload.policy.authorized_by, actor)
        {
            if authorized != actor {
                return execute_error_response(ExecuteError::Forbidden(
                    "Only the authorized lead can run this policy".to_string(),
                ));
            }
        }
    }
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
                    "message": "This redistribution request was already processed"
                })));
            }
        }

        let branch_tasks = load_branch_tasks(conn, branch_id)
            .map_err(|error| ExecuteError::Database(format!("read error: {error}")))?;
        let snapshot = branch_tasks
            .iter()
            .find(|row| row.id == task_id)
            .cloned()
            .ok_or(ExecuteError::NotFound)?;
        if snapshot.updated_at != Some(expected) {
            return Err(ExecuteError::Conflict(serde_json::json!({
                "error": "conflict",
                "message": "Task changed since preview; refresh before moving it",
                "current_updated_at": snapshot.updated_at
            })));
        }
        let task = build_task(&snapshot, &branch_tasks);
        let owners = recent_owners(conn, task_id)
            .map_err(|error| ExecuteError::Database(format!("history error: {error}")))?;
        let candidates = authoritative_candidates(
            conn,
            branch_id,
            task_id,
            &branch_tasks,
            &payload.candidates,
        )
        .map_err(|error| ExecuteError::Database(format!("capacity error: {error}")))?;
        let preview = evaluate_redistribution(
            &task,
            &candidates,
            &payload.policy,
            &owners,
            Utc::now(),
        );
        let allowed = preview.action == "automatic"
            || (preview.action == "propose" && payload.approved);
        if !allowed {
            return Err(ExecuteError::Conflict(serde_json::json!({
                "error": "stale_or_blocked",
                "message": "Move requires review or is blocked",
                "preview": preview,
            })));
        }
        let Some(to_assignee) = preview.proposed_assignee_id else {
            return Err(ExecuteError::Conflict(serde_json::json!({
                "error": "stale_or_blocked",
                "message": "No feasible backup owner",
                "preview": preview,
            })));
        };
        let changed = diesel::sql_query(
            "UPDATE tasks SET assignee_id = $1, updated_at = NOW() \
              WHERE id = $2 AND branch_id = $3 AND updated_at = $4",
        )
        .bind::<SqlUuid, _>(to_assignee)
        .bind::<SqlUuid, _>(task_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<Timestamptz, _>(expected)
        .execute(conn)
        .map_err(|error| ExecuteError::Database(format!("update error: {error}")))?;
        if changed != 1 {
            return Err(ExecuteError::Conflict(serde_json::json!({
                "error": "conflict",
                "message": "Task changed while saving the transfer"
            })));
        }
        let updated_at = diesel::sql_query("SELECT updated_at FROM tasks WHERE id = $1")
            .bind::<SqlUuid, _>(task_id)
            .get_result::<UpdatedAtRow>(conn)
            .map_err(|error| ExecuteError::Database(format!("read back error: {error}")))?
            .updated_at;
        let event_id = Uuid::new_v4();
        let request_key = request_id
            .clone()
            .unwrap_or_else(|| format!("auto-{event_id}"));
        let response = serde_json::json!({
            "success": true,
            "deduped": false,
            "event_id": event_id,
            "request_id": request_key,
            "task_id": task_id,
            "from_assignee_id": snapshot.assignee_id,
            "to_assignee_id": to_assignee,
            "decision": "moved",
            "reason": preview.reason,
            "updated_at": updated_at,
            "remaining_hours": preview.remaining_hours,
            "capacity_before": preview.capacity_before,
            "capacity_after": preview.capacity_after,
            "preview": preview,
        });
        let policy_json = serde_json::to_string(&payload.policy)
            .map_err(|error| ExecuteError::Database(format!("policy serialize: {error}")))?;
        let result_json = serde_json::to_string(&response)
            .map_err(|error| ExecuteError::Database(format!("result serialize: {error}")))?;
        diesel::sql_query(
            "INSERT INTO task_redistribution_events \
              (id, branch_id, task_id, request_id, actor_id, from_assignee_id, \
               to_assignee_id, decision, reason, policy, result, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'moved', $8, $9::jsonb, $10::jsonb, NOW())",
        )
        .bind::<SqlUuid, _>(event_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<SqlUuid, _>(task_id)
        .bind::<Text, _>(request_key)
        .bind::<Nullable<SqlUuid>, _>(actor)
        .bind::<Nullable<SqlUuid>, _>(snapshot.assignee_id)
        .bind::<Nullable<SqlUuid>, _>(Some(to_assignee))
        .bind::<Text, _>(preview.reason.clone())
        .bind::<Text, _>(policy_json)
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
