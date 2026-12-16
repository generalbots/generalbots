//! Task statistics shared by the REST route and the Tasks app stat bar.
//!
//! Both callers read the same numbers from one implementation, so the JSON
//! answer of `GET /api/tasks/stats` can never drift from the HTML fragment the
//! UI renders.

use axum::{
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Json},
};
use diesel::prelude::*;
use serde::Serialize;
use std::sync::Arc;

use crate::state::TasksState;

/// Status buckets the Tasks app shows in its stat bar.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct TaskStats {
    pub total: i64,
    pub completed: i64,
    pub active: i64,
    pub overdue: i64,
    pub due_soon: i64,
}

impl TaskStats {
    const EMPTY: Self = Self {
        total: 0,
        completed: 0,
        active: 0,
        overdue: 0,
        due_soon: 0,
    };
}

#[derive(diesel::QueryableByName)]
struct StatusCountRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    s: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    n: i64,
}

#[derive(diesel::QueryableByName)]
struct AtRiskRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    overdue: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    due_soon: i64,
}

/// Counts the caller's branch by status and computes the at-risk buckets.
///
/// A pool or query failure keeps the stat bar's historical zeroed answer
/// instead of failing the fragment; the REST route answers the same numbers.
pub(crate) async fn load_task_stats(state: &Arc<TasksState>, headers: &HeaderMap) -> TaskStats {
    let pool = state.pool.clone();
    let caller_branch = botsecurity_core::scope::branch_from_jwt_pool(headers, &pool);
    tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| e.to_string())?;
        let branch_id = caller_branch
            .unwrap_or_else(|| crate::task_api::ui_fragments::resolve_ui_branch(&mut conn, None));

        let counts: Vec<StatusCountRow> = diesel::sql_query(
            "SELECT status AS s, count(*) AS n FROM tasks WHERE branch_id = $1 GROUP BY status",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .load(&mut conn)
        .map_err(|e| e.to_string())?;

        let total: i64 = counts.iter().map(|r| r.n).sum();
        let completed: i64 = counts
            .iter()
            .filter(|r| matches!(r.s.as_str(), "done" | "complete" | "completed" | "resolved"))
            .map(|r| r.n)
            .sum();
        let active: i64 = counts
            .iter()
            .filter(|r| matches!(r.s.as_str(), "active" | "running" | "in_progress" | "in-progress"))
            .map(|r| r.n)
            .sum();

        let at_risk = diesel::sql_query(format!(
            "SELECT \
               count(*) FILTER (WHERE status NOT IN ({excluded}) AND due_date IS NOT NULL AND due_date < NOW()) AS overdue, \
               count(*) FILTER (WHERE status NOT IN ({excluded}) AND due_date IS NOT NULL AND due_date >= NOW() AND due_date <= NOW() + INTERVAL '24 hours') AS due_soon \
             FROM tasks WHERE branch_id = $1",
            excluded = crate::task_api::deadline_rules::RISK_EXCLUDED_STATUS_SQL,
        ))
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<AtRiskRow>(&mut conn)
        .map_err(|e| e.to_string())?;

        Ok::<TaskStats, String>(TaskStats {
            total,
            completed,
            active,
            overdue: at_risk.overdue,
            due_soon: at_risk.due_soon,
        })
    })
    .await
    .ok()
    .and_then(Result::ok)
    .unwrap_or(TaskStats::EMPTY)
}

/// `GET /api/tasks/stats` — the numbers behind the Tasks app stat bar, as JSON.
pub async fn handle_tasks_stats(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    Json(load_task_stats(&state, &headers).await).into_response()
}
