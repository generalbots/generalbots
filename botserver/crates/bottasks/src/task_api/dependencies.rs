//! #4110 — replace a task's upstream prerequisites.
//!
//! Kept apart from the generic task PATCH so the graph write is atomic: the
//! branch-scoped advisory lock serializes concurrent dependency edits, the
//! latest graph is validated inside the same transaction, and only a valid
//! set is written. A client therefore cannot commit half a cycle.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
};
use chrono::Utc;
use diesel::prelude::*;
use diesel::sql_types::Text;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::schema::tasks::dsl as task_dsl;
use crate::state::TasksState;
use crate::task_api::dependency_graph::{validate_dependency_set, DependencyError};
use crate::task_api::handlers::resolve_branch;
use crate::types::Task;

#[derive(Debug, Deserialize)]
pub struct ReplaceDependenciesRequest {
    pub dependencies: Vec<Uuid>,
}

enum WriteError {
    Dependency(DependencyError),
    NotFound,
    Database(String),
}

impl From<diesel::result::Error> for WriteError {
    fn from(error: diesel::result::Error) -> Self {
        WriteError::Database(format!("database error: {error}"))
    }
}

/// `PUT /api/tasks/:id/blocked-by` — the complete upstream set, in one write.
pub async fn handle_replace_dependencies(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
    Json(payload): Json<ReplaceDependenciesRequest>,
) -> Response {
    let task_id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"error": "Invalid task ID"})),
            )
                .into_response()
        }
    };
    let branch_id = resolve_branch(&state, &headers);
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            return database_error(format!("Pool error: {error}"));
        }
    };

    let result = conn.transaction::<Task, WriteError, _>(|conn| {
        // Serialize dependency edits for this branch. The lock is released at
        // commit, so two editors are validated one after the other.
        diesel::sql_query("SELECT pg_advisory_xact_lock(hashtext($1))")
            .bind::<Text, _>(branch_id.to_string())
            .execute(conn)
            .map_err(|error| WriteError::Database(format!("lock error: {error}")))?;

        let rows = task_dsl::tasks
            .filter(task_dsl::branch_id.eq(branch_id))
            .select((task_dsl::id, task_dsl::dependencies))
            .load::<(Uuid, Option<Vec<Option<Uuid>>>)>(conn)
            .map_err(|error| WriteError::Database(format!("read error: {error}")))?;
        let graph: Vec<(Uuid, Vec<Uuid>)> = rows
            .into_iter()
            .map(|(id, dependencies)| {
                let dependencies = dependencies
                    .unwrap_or_default()
                    .into_iter()
                    .flatten()
                    .collect();
                (id, dependencies)
            })
            .collect();
        if !graph.iter().any(|(id, _)| *id == task_id) {
            return Err(WriteError::NotFound);
        }

        validate_dependency_set(task_id, &graph, &payload.dependencies)
            .map_err(WriteError::Dependency)?;

        let stored: Vec<Option<Uuid>> = payload.dependencies.iter().map(|id| Some(*id)).collect();
        let changed = diesel::update(
            task_dsl::tasks.filter(task_dsl::id.eq(task_id).and(task_dsl::branch_id.eq(branch_id))),
        )
        .set((
            task_dsl::dependencies.eq(Some(stored)),
            task_dsl::updated_at.eq(Utc::now()),
        ))
        .execute(conn)
        .map_err(|error| WriteError::Database(format!("update error: {error}")))?;
        if changed != 1 {
            return Err(WriteError::NotFound);
        }

        let updated = task_dsl::tasks
            .filter(task_dsl::id.eq(task_id).and(task_dsl::branch_id.eq(branch_id)))
            .first::<Task>(conn)
            .map_err(|error| WriteError::Database(format!("read back error: {error}")))?;
        crate::deadline_store::reconcile_task_reminders(conn, &updated)
            .map_err(WriteError::Database)?;
        Ok(updated)
    });

    match result {
        Ok(task) => Json(serde_json::json!({"task": task})).into_response(),
        Err(WriteError::Dependency(error)) => dependency_refusal(error),
        Err(WriteError::NotFound) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error": "Task not found"})),
        )
            .into_response(),
        Err(WriteError::Database(message)) => database_error(message),
    }
}

fn dependency_refusal(error: DependencyError) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({
            "error": error.code,
            "path": error.path,
        })),
    )
        .into_response()
}

fn database_error(message: String) -> Response {
    log::error!("Task dependency write failed: {message}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({"error": "Could not save dependencies"})),
    )
        .into_response()
}
