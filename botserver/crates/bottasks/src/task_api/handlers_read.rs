//! Read-only task handlers: the REST list and the per-task projections.
//!
//! Split out of `handlers.rs` (issue #3211) to keep both files well under the
//! 450-line limit after the assignee filter grew the list handler.

use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    response::{Html, IntoResponse, Json},
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::state::TasksState;
use crate::task_api::engine::TaskEngine;
use crate::task_api::engine_persist::EnginePersistence;
use crate::task_api::handlers::{bad_request_response, resolve_branch};
use crate::task_api::html_renderers_cards::render_cards;
use crate::task_api::html_renderers_terminal::render_terminal;
use crate::task_api::utils::{get_user_id_from_headers, html_escape};
use crate::task_api::viewer::{parse_assignee_filter, AssigneeFilter};

#[derive(Deserialize)]
pub struct ListQuery {
    pub branch_id: Option<String>,
    /// `assigned_to=me` (or a user id) — the caller's inbox (issue #3211).
    pub assigned_to: Option<String>,
    /// Explicit assignee id; wins over `assigned_to`.
    pub assignee_id: Option<String>,
}

pub async fn handle_list_tasks(
    State(state): State<Arc<TasksState>>,
    query: Query<ListQuery>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let session_user = match get_user_id_from_headers(&state, &headers) {
        Ok(id) => id,
        // A failed identity lookup is an auth failure, not a successful list
        // of zero tasks with an error body.
        Err(_) => {
            return (
                axum::http::StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({"error": "authentication required"})),
            )
                .into_response()
        }
    };

    let engine = TaskEngine::new(state.clone());
    // Tenant scope comes from the authenticated token; the client-supplied
    // branch_id query param is ignored (issue #734) so a tenant can never
    // list another tenant's tasks by spoofing it.
    let branch_id = resolve_branch(&state, &headers);

    // `assigned_to=me` resolves to the session's own user id, and the assignee
    // predicate is ANDed with the branch scope inside the engine (#3211).
    let assignee_filter =
        match parse_assignee_filter(query.assigned_to.as_deref(), query.assignee_id.as_deref()) {
            AssigneeFilter::Any => None,
            AssigneeFilter::Me => Some(session_user),
            AssigneeFilter::Id(id) => Some(id),
            AssigneeFilter::Invalid => {
                return bad_request_response("Invalid assignee filter".to_string())
            }
        };

    match engine.list_tasks(Some(branch_id), assignee_filter) {
        Ok(tasks) => Json(serde_json::json!({"tasks": tasks})).into_response(),
        Err(e) => Json(serde_json::json!({"error": e})).into_response(),
    }
}

pub async fn handle_get_task(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
) -> impl IntoResponse {
    let engine = TaskEngine::new(state.clone());
    let branch_id = resolve_branch(&state, &headers);
    let id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => return Json(serde_json::json!({"error": "Invalid task ID"})).into_response(),
    };

    match engine.get_task(id, branch_id) {
        Ok(task) => Json(serde_json::json!({"task": task})).into_response(),
        Err(e) => Json(serde_json::json!({"error": e})).into_response(),
    }
}

pub async fn handle_get_manifest(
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
    if engine.get_task(id, branch_id).is_err() {
        return Json(serde_json::json!({"error": "Task not found"})).into_response();
    }

    let persistence = EnginePersistence::new(state.clone());
    match persistence.load_manifest(id).await {
        Ok(Some(manifest)) => Json(serde_json::json!({"manifest": manifest})).into_response(),
        Ok(None) => Json(serde_json::json!({"error": "Manifest not found"})).into_response(),
        Err(e) => Json(serde_json::json!({"error": e})).into_response(),
    }
}

pub async fn handle_get_cards(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
) -> impl IntoResponse {
    let id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => {
            return Html("<div class='error'>Invalid task ID</div>".to_string()).into_response()
        }
    };

    let branch_id = resolve_branch(&state, &headers);
    let engine = TaskEngine::new(state.clone());
    if engine.get_task(id, branch_id).is_err() {
        return Html("<div class='error'>Task not found</div>".to_string()).into_response();
    }

    let persistence = EnginePersistence::new(state.clone());
    match persistence.load_manifest(id).await {
        Ok(Some(manifest)) => Html(render_cards(&manifest)).into_response(),
        Ok(None) => Html("<div class='error'>Manifest not found</div>".to_string()).into_response(),
        Err(e) => Html(format!("<div class='error'>{}</div>", html_escape(&e))).into_response(),
    }
}

pub async fn handle_get_terminal(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
) -> impl IntoResponse {
    let id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => {
            return Html("<div class='error'>Invalid task ID</div>".to_string()).into_response()
        }
    };

    let branch_id = resolve_branch(&state, &headers);
    let engine = TaskEngine::new(state.clone());
    if engine.get_task(id, branch_id).is_err() {
        return Html("<div class='error'>Task not found</div>".to_string()).into_response();
    }

    let persistence = EnginePersistence::new(state.clone());
    match persistence.load_manifest(id).await {
        Ok(Some(manifest)) => Html(render_terminal(&manifest)).into_response(),
        Ok(None) => Html("<div class='error'>Manifest not found</div>".to_string()).into_response(),
        Err(e) => Html(format!("<div class='error'>{}</div>", html_escape(&e))).into_response(),
    }
}

pub async fn handle_get_log(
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
    if engine.get_task(id, branch_id).is_err() {
        return Json(serde_json::json!({"error": "Task not found"})).into_response();
    }

    let persistence = EnginePersistence::new(state.clone());
    match persistence.load_manifest(id).await {
        Ok(Some(manifest)) => {
            let log_entries: Vec<serde_json::Value> = manifest
                .terminal_output
                .iter()
                .map(|line| {
                    serde_json::json!({
                        "text": line.text,
                        "type": line.line_type
                    })
                })
                .collect();
            Json(serde_json::json!({"log": log_entries})).into_response()
        }
        Ok(None) => Json(serde_json::json!({"error": "Manifest not found"})).into_response(),
        Err(e) => Json(serde_json::json!({"error": e})).into_response(),
    }
}
