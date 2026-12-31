use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
};
use std::sync::Arc;
use uuid::Uuid;

use crate::deadline::resolve_create_deadline;
use crate::deadline_store::{reconcile_task_reminders, suppress_pending_jobs};
use crate::scheduler_exec;
use crate::state::TasksState;
use crate::task_api::engine::{TaskEngine, TASK_CONFLICT, TASK_NOT_FOUND};
use crate::task_api::engine_persist::EnginePersistence;
use crate::types::{CreateTaskRequest, TaskManifest, UpdateTaskRequest};

// The list and per-task projections live in `handlers_read` (issue #3211).
pub use crate::task_api::handlers_read::{
    handle_get_cards, handle_get_log, handle_get_manifest, handle_get_task, handle_get_terminal,
    handle_list_tasks, ListQuery,
};

/// Resolves the tenant branch. A verified JWT branch wins; opaque cookie
/// sessions use their verified organization binding before the legacy
/// verified-email and configured-default fallbacks.
pub(crate) fn resolve_branch(state: &Arc<TasksState>, headers: &HeaderMap) -> Uuid {
    botsecurity_core::tenant::branch_from_claims(headers)
        .or_else(|| {
            let mut conn = state.pool.get().ok()?;
            botsecurity_core::tenant::branch_from_request(headers, &mut conn)
        })
        .or_else(|| botsecurity_core::scope::branch_from_jwt_pool(headers, &state.pool))
        .or_else(|| {
            (state.get_config)("default_branch_id")
                .ok()
                .and_then(|id| id.parse::<Uuid>().ok())
        })
        .unwrap_or_else(Uuid::nil)
}

/// Minimal assignable people for the Tasks picker. Both tenant identifiers
/// come from verified request context; the membership join and branch/org
/// check prevent global directory access or cross-tenant enumeration.
pub async fn handle_list_task_assignees(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
) -> Response {
    use diesel::prelude::*;
    use diesel::sql_types::{Text, Uuid as SqlUuid};

    #[derive(diesel::QueryableByName, serde::Serialize)]
    struct AssigneeRow {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = Text)]
        username: String,
    }

    let Some(org_id) = botsecurity_core::tenant::org_from_request(&headers)
        .filter(|id| !id.is_nil())
    else {
        return json_error_response(StatusCode::FORBIDDEN, "Organization scope required".into());
    };
    let Ok(mut conn) = state.pool.get() else {
        return internal_error_response("Assignee list unavailable".into());
    };
    let Some(branch_id) = botsecurity_core::tenant::branch_from_request(&headers, &mut conn)
        .filter(|id| !id.is_nil())
    else {
        return json_error_response(StatusCode::FORBIDDEN, "Branch scope required".into());
    };

    let rows = match diesel::sql_query(
        "SELECT u.id::text AS id, u.username \
         FROM users u \
         JOIN user_organizations membership ON membership.user_id = u.id \
         JOIN branches b ON b.id = $2 AND b.org_id = membership.org_id \
         WHERE membership.org_id = $1 AND b.is_active IS TRUE \
           AND u.is_active IS TRUE \
         ORDER BY lower(u.username), u.id \
         LIMIT 200",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .load::<AssigneeRow>(&mut conn)
    {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("Tasks assignee lookup failed for verified org {org_id}: {error}");
            return internal_error_response("Assignee list unavailable".into());
        }
    };

    Json(serde_json::json!({ "users": rows })).into_response()
}

/// Renders a JSON error with a real HTTP status. Every REST error path uses
/// this so a refused request can never masquerade as a successful 200.
fn json_error_response(status: StatusCode, message: String) -> Response {
    (status, Json(serde_json::json!({"error": message}))).into_response()
}

/// An id that does not parse is the caller's fault: 400, never a 200 whose
/// body clients deserialize as if it were a task.
pub(crate) fn invalid_task_id_response() -> Response {
    json_error_response(StatusCode::BAD_REQUEST, "Invalid task ID".to_string())
}

/// A task id that does not resolve inside the caller's verified branch is a
/// 404 — it must never fall through to a manifest read or write (issue #2822).
fn task_not_found_response() -> Response {
    json_error_response(StatusCode::NOT_FOUND, TASK_NOT_FOUND.to_string())
}

/// A generic JSON 404 for a resource that exists conceptually but not for this
/// caller (e.g. a missing manifest).
pub(crate) fn not_found_response(message: String) -> Response {
    json_error_response(StatusCode::NOT_FOUND, message)
}

/// A pool, store or query failure is the server's fault: 500.
pub(crate) fn internal_error_response(message: String) -> Response {
    json_error_response(StatusCode::INTERNAL_SERVER_ERROR, message)
}

/// Maps the branch-scoped engine's not-found sentinel to 404, leaving every
/// other failure on the 500 JSON error path.
pub(crate) fn engine_error_response(error: String) -> Response {
    if error == TASK_NOT_FOUND {
        task_not_found_response()
    } else if error == TASK_CONFLICT {
        (
            StatusCode::CONFLICT,
            Json(serde_json::json!({"error": "conflict", "message": "conflict"})),
        )
            .into_response()
    } else {
        internal_error_response(error)
    }
}

/// A rejected assignee (unknown, inactive or foreign user) is the caller's
/// fault: 400 with the refusal message, never a silent unassigned task.
pub(crate) fn bad_request_response(message: String) -> Response {
    json_error_response(StatusCode::BAD_REQUEST, message)
}

fn field_error_response(field: &str, message: String) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({"error": message, "field": field})),
    )
        .into_response()
}

fn validate_task_title(title: &str) -> Result<(), &'static str> {
    if title.trim().is_empty() {
        Err("Task title is required")
    } else {
        Ok(())
    }
}

/// Resolve the task creator only from verified request identity and tenant
/// scope. A reporter is never accepted from the task JSON payload.
fn verified_creator_scope(
    state: &Arc<TasksState>,
    headers: &HeaderMap,
) -> Result<(Uuid, Uuid, Uuid), Response> {
    use diesel::prelude::*;
    use diesel::sql_types::Uuid as SqlUuid;

    #[derive(diesel::QueryableByName)]
    struct ActiveMember {
        #[diesel(sql_type = SqlUuid)]
        id: Uuid,
    }

    let Some(org_id) = botsecurity_core::tenant::org_from_request(headers)
        .filter(|id| !id.is_nil())
    else {
        return Err(json_error_response(
            StatusCode::FORBIDDEN,
            "Verified organization scope required".into(),
        ));
    };
    let Some(user_id) = botsecurity_core::tenant::user_id_from_request(headers)
        .and_then(|subject| botsecurity_core::canonical_identity::canonical_user_id(&subject))
        .filter(|id| !id.is_nil())
    else {
        return Err(json_error_response(
            StatusCode::FORBIDDEN,
            "Verified user identity required".into(),
        ));
    };
    let Ok(mut conn) = state.pool.get() else {
        return Err(internal_error_response("Task creator scope unavailable".into()));
    };
    let Some(branch_id) = botsecurity_core::tenant::branch_from_request(headers, &mut conn)
        .filter(|id| !id.is_nil())
    else {
        return Err(json_error_response(
            StatusCode::FORBIDDEN,
            "Verified branch scope required".into(),
        ));
    };

    let member = diesel::sql_query(
        "SELECT u.id \
         FROM users u \
         JOIN user_organizations membership ON membership.user_id = u.id \
         JOIN branches b ON b.id = $2 AND b.org_id = membership.org_id \
         WHERE membership.org_id = $1 AND u.id = $3 \
           AND u.is_active IS TRUE AND b.is_active IS TRUE",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(user_id)
    .get_result::<ActiveMember>(&mut conn)
    .optional();

    match member {
        Ok(Some(member)) => Ok((org_id, branch_id, member.id)),
        Ok(None) => Err(json_error_response(
            StatusCode::FORBIDDEN,
            "Task reporter must be an active member of this branch".into(),
        )),
        Err(error) => {
            log::warn!("Task creator membership lookup failed for org {org_id}: {error}");
            Err(internal_error_response("Task creator scope unavailable".into()))
        }
    }
}

fn deadline_error(error: String) -> Option<Response> {
    if matches!(
        error.as_str(),
        "Invalid due date" | "Unknown time zone" | "Invalid holiday date"
    ) {
        Some(field_error_response("due_date", error))
    } else {
        None
    }
}

fn reconcile_after_change(state: &Arc<TasksState>, task: &crate::types::Task) {
    match state.pool.get() {
        Ok(mut conn) => {
            if let Err(error) = reconcile_task_reminders(&mut conn, task) {
                log::warn!("Failed to reconcile reminders for task {}: {error}", task.id);
            }
        }
        Err(error) => log::warn!("Failed to get connection for reminder reconcile: {error}"),
    }
}

pub async fn handle_create_task(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Json(payload): Json<CreateTaskRequest>,
) -> impl IntoResponse {
    if let Err(error) = validate_task_title(&payload.title) {
        return field_error_response("title", error.to_string());
    }
    let (_org_id, branch_id, reporter_id) = match verified_creator_scope(&state, &headers) {
        Ok(scope) => scope,
        Err(response) => return response,
    };

    let bot_id = match (state.get_config)("default_bot_id") {
        Ok(id) => id.parse::<Uuid>().unwrap_or_else(|_| Uuid::nil()),
        Err(_) => Uuid::nil(),
    };

    let engine = TaskEngine::new(state.clone());

    // #3211 — an assignee is accepted only after it proves to be an active
    // user of this branch; a refused id must not create an unassigned task
    // behind the caller's back.
    let assignee_id = match payload.assignee_id {
        None => None,
        Some(candidate) => match engine.resolve_assignee(branch_id, candidate) {
            Ok(id) => Some(id),
            Err(reason) => return field_error_response("assignee_id", reason),
        },
    };
    let deadline = match resolve_create_deadline(
        payload.due_date.as_ref(),
        payload.due_all_day,
        payload.due_timezone.as_deref(),
    ) {
        Ok(deadline) => deadline,
        Err(error) => return field_error_response("due_date", error),
    };

    match engine.create_task(
        branch_id,
        reporter_id,
        &payload.title,
        payload.description.as_deref(),
        assignee_id,
        payload.estimated_hours,
        payload.project_id,
        &deadline,
    ) {
        Ok(task) => {
            reconcile_after_change(&state, &task);
            let manifest = TaskManifest::new(&payload.title);
            let persistence = EnginePersistence::new(state.clone());
            if let Err(e) = persistence.save_manifest(task.id, &manifest).await {
                log::error!("Failed to save manifest: {}", e);
            }

            if let Some(ref schedule) = payload.schedule {
                if let Err(e) = crate::scheduler::create_auto_task(
                    &state,
                    branch_id,
                    bot_id,
                    &payload.title,
                    Some(schedule),
                ) {
                    log::error!("Failed to create auto task: {}", e);
                }
            }

            Json(serde_json::json!({"task": task})).into_response()
        }
        Err(e) => engine_error_response(e),
    }
}

#[cfg(test)]
mod title_validation_tests {
    use super::validate_task_title;

    #[test]
    fn create_task_requires_non_whitespace_title() {
        assert_eq!(validate_task_title(""), Err("Task title is required"));
        assert_eq!(validate_task_title(" \t\n "), Err("Task title is required"));
        assert_eq!(validate_task_title(" Prepare release notes "), Ok(()));
    }
}

pub async fn handle_execute_task(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
) -> impl IntoResponse {
    let id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return invalid_task_id_response(),
    };
    let branch_id = resolve_branch(&state, &headers);

    let engine = TaskEngine::new(state.clone());
    // Defense in depth: prove the task belongs to the caller's verified branch
    // before touching the shared manifest cache. `resolve_branch` ignores
    // client-supplied org/branch, so a foreign id is refused here (#2822).
    if let Err(e) = engine.get_task(id, branch_id) {
        return engine_error_response(e);
    }
    if let Err(e) = engine.update_task_status(id, branch_id, "running") {
        return engine_error_response(e);
    }

    let persistence = EnginePersistence::new(state.clone());
    let mut manifest = persistence
        .load_manifest(id)
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| TaskManifest::new("Auto-generated task"));

    match scheduler_exec::execute_task(&state, id, &mut manifest).await {
        Ok(()) => {
            if let Err(e) = engine.update_task_status(id, branch_id, &manifest.status) {
                log::warn!("Failed to update task status after execution: {e}");
            }
            if let Err(e) = persistence.save_manifest(id, &manifest).await {
                log::warn!("Failed to save task manifest after execution: {e}");
            }
            Json(serde_json::json!({"status": "completed", "manifest": manifest})).into_response()
        }
        Err(e) => {
            if let Err(e) = engine.update_task_status(id, branch_id, "failed") {
                log::warn!("Failed to mark task as failed: {e}");
            }
            if let Err(e) = persistence.save_manifest(id, &manifest).await {
                log::warn!("Failed to save failed-task manifest: {e}");
            }
            internal_error_response(e)
        }
    }
}

pub async fn handle_cancel_task(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
) -> impl IntoResponse {
    let id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return invalid_task_id_response(),
    };
    let branch_id = resolve_branch(&state, &headers);

    let engine = TaskEngine::new(state.clone());
    // Defense in depth: same ownership check as execute — never load, mutate
    // or save a manifest for a task outside the caller's branch (#2822).
    if let Err(e) = engine.get_task(id, branch_id) {
        return engine_error_response(e);
    }
    if let Err(e) = engine.update_task_status(id, branch_id, "cancelled") {
        return engine_error_response(e);
    }
    if let Ok(mut conn) = state.pool.get() {
        let _ = suppress_pending_jobs(&mut conn, branch_id, id, "task_cancelled", None);
    }

    let persistence = EnginePersistence::new(state.clone());
    if let Ok(Some(mut manifest)) = persistence.load_manifest(id).await {
        if let Err(e) = scheduler_exec::cancel_task(&state, id, &mut manifest).await {
            log::warn!("Failed to cancel running task {id}: {e}");
        }
        if let Err(e) = persistence.save_manifest(id, &manifest).await {
            log::warn!("Failed to save manifest for cancelled task {id}: {e}");
        }
    }

    Json(serde_json::json!({"status": "cancelled"})).into_response()
}

pub async fn handle_update_task(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
    Json(payload): Json<UpdateTaskRequest>,
) -> impl IntoResponse {
    let id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return invalid_task_id_response(),
    };

    let branch_id = resolve_branch(&state, &headers);
    let engine = TaskEngine::new(state.clone());

    // #3211 — the edit modal can reassign a task, so a new assignee must clear
    // the same membership gate as create. `Some(None)` still means "unassign".
    if let Some(Some(candidate)) = payload.assignee_id {
        if let Err(reason) = engine.resolve_assignee(branch_id, candidate) {
            return field_error_response("assignee_id", reason);
        }
    }
    if payload.actual_hours.is_some_and(|hours| {
        hours.is_some_and(|value| !value.is_finite() || !(0.0..=100_000.0).contains(&value))
    }) {
        return field_error_response(
            "actual_hours",
            "Actual hours must be a finite value between 0 and 100000".to_string(),
        );
    }

    match engine.update_task(id, branch_id, &payload) {
        Ok(task) => {
            reconcile_after_change(&state, &task);
            Json(serde_json::json!({"task": task})).into_response()
        }
        Err(e) => match deadline_error(e.clone()) {
            Some(response) => response,
            None => engine_error_response(e),
        },
    }
}

pub async fn handle_complete_task(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
) -> impl IntoResponse {
    let id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return invalid_task_id_response(),
    };

    let branch_id = resolve_branch(&state, &headers);
    let engine = TaskEngine::new(state.clone());

    match engine.complete_task(id, branch_id) {
        Ok(task) => {
            reconcile_after_change(&state, &task);
            Json(serde_json::json!({"task": task})).into_response()
        }
        Err(e) => engine_error_response(e),
    }
}

pub async fn handle_reopen_task(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
) -> impl IntoResponse {
    let id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return invalid_task_id_response(),
    };

    let branch_id = resolve_branch(&state, &headers);
    let engine = TaskEngine::new(state.clone());

    match engine.reopen_task(id, branch_id) {
        Ok(task) => {
            reconcile_after_change(&state, &task);
            Json(serde_json::json!({"task": task})).into_response()
        }
        Err(e) => engine_error_response(e),
    }
}

pub async fn handle_delete_task(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
) -> impl IntoResponse {
    let id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return invalid_task_id_response(),
    };

    let branch_id = resolve_branch(&state, &headers);
    let engine = TaskEngine::new(state.clone());

    if let Ok(mut conn) = state.pool.get() {
        let _ = suppress_pending_jobs(&mut conn, branch_id, id, "task_deleted", None);
    }
    match engine.delete_task(id, branch_id) {
        Ok(()) => Json(serde_json::json!({"status": "deleted"})).into_response(),
        Err(e) => engine_error_response(e),
    }
}
