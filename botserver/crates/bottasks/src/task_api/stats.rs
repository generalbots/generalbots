//! Task statistics shared by the REST route and the Tasks app stat bar.
//!
//! Both callers read the same numbers from one implementation, so the JSON
//! answer of `GET /api/tasks/stats` can never drift from the HTML fragment the
//! UI renders. The owner, priority and stage facets are shared with the list
//! fragment (#4306), so a badge is never broader than the list it sits above.

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::{IntoResponse, Json},
};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::state::TasksState;
use crate::task_api::filter_scope::{canonical_priority, canonical_stage};
use crate::task_api::viewer::{parse_assignee_filter, viewer_user_id, AssigneeFilter};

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

/// Facet scope accepted by `GET /api/tasks/stats` and its HTMX twin. It mirrors
/// the list query's owner/priority/stage filters (not the status pill itself,
/// because every pill count is computed from the same facet scope).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct StatsQuery {
    pub branch_id: Option<String>,
    pub stage: Option<String>,
    pub priority: Option<String>,
    /// `assigned_to=me` — the signed-in user's inbox (issue #3211).
    pub assigned_to: Option<String>,
    /// Explicit assignee id; wins over `assigned_to`.
    pub assignee_id: Option<String>,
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

/// Counts the caller's branch by status and computes the at-risk buckets,
/// narrowed by the same owner/priority/stage facets as the list.
///
/// A pool or query failure keeps the stat bar's historical zeroed answer
/// instead of failing the fragment; the REST route answers the same numbers.
/// An invalid/unresolvable assignee fails closed to zero rather than widening
/// the badge to the whole branch.
pub(crate) async fn load_task_stats(
    state: &Arc<TasksState>,
    headers: &HeaderMap,
    query: &StatsQuery,
) -> TaskStats {
    let pool = state.pool.clone();
    let caller_branch = botsecurity_core::scope::branch_from_jwt_pool(headers, &pool);
    let viewer_headers = headers.clone();
    let query = query.clone();
    tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| e.to_string())?;
        let branch_id = caller_branch
            .unwrap_or_else(|| crate::task_api::ui_fragments::resolve_ui_branch(&mut conn, None));

        let assignee_filter =
            parse_assignee_filter(query.assigned_to.as_deref(), query.assignee_id.as_deref());
        let assignee_id = match assignee_filter {
            AssigneeFilter::Any => None,
            AssigneeFilter::Id(id) => Some(id),
            AssigneeFilter::Me => match viewer_user_id(&mut conn, &viewer_headers) {
                Some(id) => Some(id),
                None => return Err("Assignee could not be resolved".to_string()),
            },
            AssigneeFilter::Invalid => return Err("Invalid assignee filter".to_string()),
        };

        let mut conditions = vec!["branch_id = $1".to_string()];
        if let Some(stage) = canonical_stage(query.stage.as_deref()) {
            conditions.push(format!("stage = '{stage}'"));
        }
        if let Some(priority) = canonical_priority(query.priority.as_deref()) {
            conditions.push(format!("priority = '{priority}'"));
        }
        if assignee_id.is_some() {
            conditions.push("assignee_id = $2".to_string());
        }
        let where_sql = conditions.join(" AND ");

        let counts_sql = format!(
            "SELECT status AS s, count(*) AS n FROM tasks WHERE {where_sql} GROUP BY status"
        );
        let counts: Vec<StatusCountRow> = match assignee_id {
            Some(assignee) => diesel::sql_query(&counts_sql)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .bind::<diesel::sql_types::Uuid, _>(assignee)
                .load(&mut conn),
            None => diesel::sql_query(&counts_sql)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .load(&mut conn),
        }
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

        let at_risk_sql = format!(
            "SELECT \
               count(*) FILTER (WHERE status NOT IN ({excluded}) AND {overdue_due}) AS overdue, \
               count(*) FILTER (WHERE status NOT IN ({excluded}) AND {due_soon_due}) AS due_soon \
             FROM tasks WHERE {where_sql}",
            excluded = crate::task_api::deadline_rules::RISK_EXCLUDED_STATUS_SQL,
            overdue_due = crate::task_api::deadline_rules::OVERDUE_DUE_SQL,
            due_soon_due = crate::task_api::deadline_rules::DUE_SOON_DUE_SQL,
        );
        let at_risk: AtRiskRow = match assignee_id {
            Some(assignee) => diesel::sql_query(&at_risk_sql)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .bind::<diesel::sql_types::Uuid, _>(assignee)
                .get_result(&mut conn),
            None => diesel::sql_query(&at_risk_sql)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .get_result(&mut conn),
        }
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
    Query(query): Query<StatsQuery>,
) -> impl IntoResponse {
    Json(load_task_stats(&state, &headers, &query).await).into_response()
}
