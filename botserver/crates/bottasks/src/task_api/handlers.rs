use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
};
use std::sync::Arc;
use uuid::Uuid;

use crate::state::TasksState;
use crate::task_api::engine::{TaskEngine, TASK_NOT_FOUND};
use crate::task_api::engine_persist::EnginePersistence;
use crate::types::{CreateTaskRequest, TaskManifest, UpdateTaskRequest};
use crate::scheduler_exec;

// The list and per-task projections live in `handlers_read` (issue #3211).
pub use crate::task_api::handlers_read::{
    handle_get_cards, handle_get_log, handle_get_manifest, handle_get_task, handle_get_terminal,
    handle_list_tasks, ListQuery,
};

/// Resolves the tenant branch. The server-minted `branch_id` JWT claim wins
/// (issue #734); unknown/unauthenticated callers fall back to the configured
/// default branch so legacy calls still work — every mutation is additionally
/// constrained by the branch, so a tenant can never touch another tenant's
/// task.
pub(crate) fn resolve_branch(state: &Arc<TasksState>, headers: &HeaderMap) -> Uuid {
    botsecurity_core::tenant::branch_from_claims(headers)
        .or_else(|| botsecurity_core::scope::branch_from_jwt_pool(headers, &state.pool))
        .or_else(|| {
            (state.get_config)("default_branch_id")
                .ok()
                .and_then(|id| id.parse::<Uuid>().ok())
        })
        .unwrap_or_else(Uuid::nil)
}

/// A task id that does not resolve inside the caller's verified branch is a
/// 404 — it must never fall through to a manifest read or write (issue #2822).
fn task_not_found_response() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({"error": TASK_NOT_FOUND})),
    )
        .into_response()
}

/// Maps the branch-scoped engine's not-found sentinel to 404, leaving every
/// other failure on the established JSON error path.
fn engine_error_response(error: String) -> Response {
    if error == TASK_NOT_FOUND {
        task_not_found_response()
    } else {
        Json(serde_json::json!({"error": error})).into_response()
    }
}

/// A rejected assignee (unknown, inactive or foreign user) is the caller's
/// fault: 400 with the refusal message, never a silent unassigned task.
pub(crate) fn bad_request_response(message: String) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({"error": message})),
    )
        .into_response()
}

pub async fn handle_create_task(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Json(payload): Json<CreateTaskRequest>,
) -> impl IntoResponse {
    let branch_id = resolve_branch(&state, &headers);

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
            Err(reason) => return bad_request_response(reason),
        },
    };

    match engine.create_task(
        branch_id,
        &payload.title,
        payload.description.as_deref(),
        assignee_id,
    ) {
        Ok(task) => {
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
        Err(e) => Json(serde_json::json!({"error": e})).into_response(),
    }
}

pub async fn handle_execute_task(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
) -> impl IntoResponse {
    let id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return Json(serde_json::json!({"error": "Invalid task ID"})).into_response(),
    };
    let branch_id = resolve_branch(&state, &headers);

    let engine = TaskEngine::new(state.clone());
    // Defense in depth: prove the task belongs to the caller's verified branch
    // before touching the shared manifest cache. `resolve_branch` ignores
    // client-supplied org/branch, so a foreign id is refused here (#2822).
    if engine.get_task(id, branch_id).is_err() {
        return task_not_found_response();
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
            Json(serde_json::json!({"error": e})).into_response()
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
        Err(_) => return Json(serde_json::json!({"error": "Invalid task ID"})).into_response(),
    };
    let branch_id = resolve_branch(&state, &headers);

    let engine = TaskEngine::new(state.clone());
    // Defense in depth: same ownership check as execute — never load, mutate
    // or save a manifest for a task outside the caller's branch (#2822).
    if engine.get_task(id, branch_id).is_err() {
        return task_not_found_response();
    }
    if let Err(e) = engine.update_task_status(id, branch_id, "cancelled") {
        return engine_error_response(e);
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
        Err(_) => return Json(serde_json::json!({"error": "Invalid task ID"})).into_response(),
    };

    let branch_id = resolve_branch(&state, &headers);
    let engine = TaskEngine::new(state.clone());

    // #3211 — the edit modal can reassign a task, so a new assignee must clear
    // the same membership gate as create. `Some(None)` still means "unassign".
    if let Some(Some(candidate)) = payload.assignee_id {
        if let Err(reason) = engine.resolve_assignee(branch_id, candidate) {
            return bad_request_response(reason);
        }
    }

    match engine.update_task(id, branch_id, &payload) {
        Ok(task) => Json(serde_json::json!({"task": task})).into_response(),
        Err(e) => Json(serde_json::json!({"error": e})).into_response(),
    }
}

pub async fn handle_complete_task(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
) -> impl IntoResponse {
    let id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return Json(serde_json::json!({"error": "Invalid task ID"})).into_response(),
    };

    let branch_id = resolve_branch(&state, &headers);
    let engine = TaskEngine::new(state.clone());

    match engine.complete_task(id, branch_id) {
        Ok(task) => Json(serde_json::json!({"task": task})).into_response(),
        Err(e) => Json(serde_json::json!({"error": e})).into_response(),
    }
}

pub async fn handle_reopen_task(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
) -> impl IntoResponse {
    let id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return Json(serde_json::json!({"error": "Invalid task ID"})).into_response(),
    };

    let branch_id = resolve_branch(&state, &headers);
    let engine = TaskEngine::new(state.clone());

    match engine.reopen_task(id, branch_id) {
        Ok(task) => Json(serde_json::json!({"task": task})).into_response(),
        Err(e) => Json(serde_json::json!({"error": e})).into_response(),
    }
}

pub async fn handle_delete_task(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
) -> impl IntoResponse {
    let id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return Json(serde_json::json!({"error": "Invalid task ID"})).into_response(),
    };

    let branch_id = resolve_branch(&state, &headers);
    let engine = TaskEngine::new(state.clone());

    match engine.delete_task(id, branch_id) {
        Ok(()) => Json(serde_json::json!({"status": "deleted"})).into_response(),
        Err(e) => Json(serde_json::json!({"error": e})).into_response(),
    }
}
