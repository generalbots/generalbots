//! HTMX fragment endpoints for the Tasks app.
//!
//! The Tasks UI (`tasks.html`) loads its list via
//! `GET /api/ui/tasks?filter=all` and related routes. These handlers render
//! HTML fragments directly from the live `tasks` table so the app shows the
//! current task list without requiring a chat session.

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::{Html, IntoResponse},
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::state::TasksState;
use crate::task_api::deadline_rules::{
    due_bucket, DueBucket, DUE_SOON_DUE_SQL, OVERDUE_DUE_SQL, RISK_EXCLUDED_STATUS_SQL,
};
use crate::task_api::filter_scope::{canonical_priority, canonical_stage, page_bounds};
use crate::task_api::viewer::{parse_assignee_filter, AssigneeFilter};

#[derive(Deserialize)]
pub struct UiListQuery {
    pub filter: Option<String>,
    pub stage: Option<String>,
    pub priority: Option<String>,
    /// `assigned_to=me` — the signed-in user's inbox (issue #3211).
    pub assigned_to: Option<String>,
    /// Explicit assignee id; wins over `assigned_to`.
    pub assignee_id: Option<String>,
    /// Bounded pagination for large risk lists (#4306).
    pub offset: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    n: i64,
}

/// Facet scope for the HTMX stat badges, shared with the list query.
pub type UiStatsQuery = crate::task_api::stats::StatsQuery;

#[derive(diesel::QueryableByName)]
struct TaskRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    title: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    description: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    priority: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Integer>)]
    progress: Option<i32>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    parent_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    due_date: Option<DateTime<Utc>>,
}

#[derive(diesel::QueryableByName)]
struct UuidRowNamed {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

/// Branch scope shared by the Tasks UI list and the stat bar: the verified JWT
/// branch when present, otherwise the first bot flagged `is_default_for_branch`.
pub(crate) fn resolve_ui_branch(conn: &mut diesel::PgConnection, hint: Option<String>) -> Uuid {
    if let Some(h) = hint {
        if let Ok(id) = Uuid::parse_str(&h) {
            return id;
        }
    }
    // The suite resolves scope to the default bot's branch in admin mode.
    // Mirror the contacts/tickets resolution: the first bot flagged
    // is_default_for_branch owns the branch used by suite apps.
    let bid: Option<Uuid> = diesel::sql_query(
        "SELECT branch_id AS id FROM bots WHERE is_default_for_branch = true ORDER BY created_at ASC LIMIT 1",
    )
    .get_result::<UuidRowNamed>(conn)
    .ok()
    .map(|r| r.id);
    bid.unwrap_or_else(Uuid::nil)
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Reorders a flat task list so parents come first and their subtasks
/// (rows with `parent_id`) follow immediately beneath them (issue #878).
/// Subtasks whose parent is not present in the loaded page are appended at
/// the end so they are never dropped.
fn order_tasks_with_subtasks(rows: Vec<TaskRow>) -> Vec<TaskRow> {
    use std::collections::HashMap;

    let mut children: HashMap<Uuid, Vec<TaskRow>> = HashMap::new();
    let mut roots: Vec<TaskRow> = Vec::new();
    for row in rows {
        match row.parent_id {
            Some(pid) => children.entry(pid).or_default().push(row),
            None => roots.push(row),
        }
    }

    let child_count: usize = children.values().map(Vec::len).sum();
    let mut ordered: Vec<TaskRow> = Vec::with_capacity(roots.len() + child_count);
    for root in roots {
        let root_id = root.id;
        ordered.push(root);
        if let Some(kids) = children.remove(&root_id) {
            ordered.extend(kids);
        }
    }

    // Orphaned subtasks (parent outside the loaded page).
    let mut leftover: Vec<TaskRow> = children.into_values().flatten().collect();
    ordered.append(&mut leftover);
    ordered
}

fn status_class(status: &str) -> &'static str {
    match status {
        "todo" => "todo",
        "in_progress" | "in-progress" | "active" | "running" => "in-progress",
        "done" | "complete" | "completed" | "resolved" => "complete",
        "paused" => "paused",
        "blocked" | "awaiting" => "blocked",
        _ => "todo",
    }
}

#[derive(Clone, Default)]
struct ListNavigation {
    filter: String,
    stage: Option<String>,
    priority: Option<String>,
    assigned_to: Option<String>,
    assignee_id: Option<String>,
    limit: i64,
}

impl ListNavigation {
    fn url(&self, offset: i64) -> String {
        let mut parts = vec![format!("filter={}", self.filter)];
        if let Some(stage) = self.stage.as_deref().filter(|value| !value.is_empty()) {
            parts.push(format!("stage={stage}"));
        }
        if let Some(priority) = self
            .priority
            .as_deref()
            .filter(|value| !value.is_empty())
        {
            parts.push(format!("priority={priority}"));
        }
        if let Some(assigned_to) = self
            .assigned_to
            .as_deref()
            .filter(|value| !value.is_empty())
        {
            parts.push(format!("assigned_to={assigned_to}"));
        }
        if let Some(assignee_id) = self
            .assignee_id
            .as_deref()
            .filter(|value| !value.is_empty())
        {
            parts.push(format!("assignee_id={assignee_id}"));
        }
        parts.push(format!("limit={}", self.limit));
        if offset > 0 {
            parts.push(format!("offset={offset}"));
        }
        format!("/api/ui/tasks?{}", parts.join("&"))
    }
}

pub async fn handle_ui_tasks_list(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Query(query): Query<UiListQuery>,
) -> impl IntoResponse {
    let pool = state.pool.clone();
    let caller_branch = botsecurity_core::scope::branch_from_jwt_pool(&headers, &pool);
    let viewer_headers = headers.clone();

    let filter = query.filter.clone().unwrap_or_else(|| "all".to_string());
    let stage = query.stage.clone();
    let priority = query.priority.clone();
    let assigned_to = query.assigned_to.clone();
    let assignee_id = query.assignee_id.clone();
    let (offset, limit) = page_bounds(query.offset, query.limit);
    let risk_filter = matches!(
        filter.as_str(),
        "overdue" | "due-soon" | "due_soon" | "due soon"
    );
    let navigation = ListNavigation {
        filter: filter.clone(),
        stage: stage.clone(),
        priority: priority.clone(),
        assigned_to: assigned_to.clone(),
        assignee_id: assignee_id.clone(),
        limit,
    };

    let result = tokio::task::spawn_blocking(move || -> Result<(Vec<TaskRow>, i64), String> {
        let mut conn = pool.get().map_err(|e| e.to_string())?;
        let branch_id = caller_branch.unwrap_or_else(|| resolve_ui_branch(&mut conn, None));

        let assignee_filter = parse_assignee_filter(
            assigned_to.as_deref(),
            assignee_id.as_deref(),
        );
        let assignee_id = match assignee_filter {
            AssigneeFilter::Any => None,
            AssigneeFilter::Id(id) => Some(id),
            // An unresolvable caller yields an empty inbox rather than the
            // whole branch: the filter must never widen on failure.
            AssigneeFilter::Me => crate::task_api::viewer::viewer_user_id(&mut conn, &viewer_headers),
            AssigneeFilter::Invalid => return Err("Invalid assignee filter".to_string()),
        };

        let mut conditions = vec!["branch_id = $1".to_string()];
        match filter.as_str() {
            "complete" | "completed" | "done" => {
                conditions.push(
                    "status IN ('done','complete','completed','resolved')".to_string(),
                )
            }
            "active" | "running" | "in_progress" => conditions.push(
                "status IN ('active','running','in_progress','in-progress')".to_string(),
            ),
            "awaiting" | "blocked" => conditions.push(
                "status IN ('awaiting','blocked','pending_approval')".to_string(),
            ),
            "paused" => conditions.push("status IN ('paused','on_hold')".to_string()),
            "overdue" => conditions.push(format!(
                "status NOT IN ({RISK_EXCLUDED_STATUS_SQL}) AND {OVERDUE_DUE_SQL}"
            )),
            "due-soon" | "due_soon" | "due soon" => conditions.push(format!(
                "status NOT IN ({RISK_EXCLUDED_STATUS_SQL}) AND {DUE_SOON_DUE_SQL}"
            )),
            _ => {}
        }
        if let Some(stage) = canonical_stage(stage.as_deref()) {
            conditions.push(format!("stage = '{stage}'"));
        }
        if let Some(priority) = canonical_priority(priority.as_deref()) {
            conditions.push(format!("priority = '{priority}'"));
        }
        if assignee_id.is_some() {
            conditions.push("assignee_id = $2".to_string());
        }
        let where_sql = conditions.join(" AND ");

        let count_sql = format!("SELECT count(*) AS n FROM tasks WHERE {where_sql}");
        let total = match assignee_id {
            Some(assignee) => diesel::sql_query(&count_sql)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .bind::<diesel::sql_types::Uuid, _>(assignee)
                .get_result::<CountRow>(&mut conn),
            None => diesel::sql_query(&count_sql)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .get_result::<CountRow>(&mut conn),
        }
        .map_err(|e| e.to_string())?
        .n;

        let order = if risk_filter {
            "due_date ASC NULLS LAST, id ASC"
        } else {
            "created_at DESC NULLS LAST, id DESC"
        };
        let (limit_placeholder, offset_placeholder) = match assignee_id {
            Some(_) => ("$3", "$4"),
            None => ("$2", "$3"),
        };
        let rows_sql = format!(
            "SELECT id, title, description, status, priority, progress, parent_id, due_date \
             FROM tasks WHERE {where_sql} ORDER BY {order} LIMIT {limit_placeholder} OFFSET {offset_placeholder}"
        );
        let rows = match assignee_id {
            Some(assignee) => diesel::sql_query(&rows_sql)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .bind::<diesel::sql_types::Uuid, _>(assignee)
                .bind::<diesel::sql_types::BigInt, _>(limit)
                .bind::<diesel::sql_types::BigInt, _>(offset)
                .load::<TaskRow>(&mut conn),
            None => diesel::sql_query(&rows_sql)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .bind::<diesel::sql_types::BigInt, _>(limit)
                .bind::<diesel::sql_types::BigInt, _>(offset)
                .load::<TaskRow>(&mut conn),
        }
        .map_err(|e| e.to_string())?;

        Ok((rows, total))
    })
    .await;

    let (rows, total) = match result {
        Ok(Ok(page)) => page,
        failure => {
            let status = match failure {
                Ok(Err(ref reason)) if reason == "Invalid assignee filter" => axum::http::StatusCode::BAD_REQUEST,
                _ => axum::http::StatusCode::SERVICE_UNAVAILABLE,
            };
            return (
                status,
                Html(r#"<div role="alert" data-i18n="tasks-load-error">Could not load tasks.</div>"#),
            ).into_response();
        }
    };
    if total == 0 {
        return Html(
            r#"<div class="tw-task-list-empty" data-i18n="tasks-state-empty-title">No tasks yet</div>"#
                .to_string(),
        )
        .into_response();
    }

    let result = if risk_filter {
        rows
    } else {
        order_tasks_with_subtasks(rows)
    };
    let visible_count = result.len() as i64;
    let shown_to = if visible_count == 0 {
        0
    } else {
        (offset + visible_count).min(total)
    };
    let shown_from = if visible_count == 0 { 0 } else { offset + 1 };

    let mut html = String::new();
    html.push_str(&format!(
        r#"<div class="task-list-meta" role="status" aria-live="polite">Showing {shown_from}–{shown_to} of {total}</div>"#
    ));
    if offset > 0 || offset + limit < total {
        html.push_str(r#"<div class="task-list-pager">"#);
        if offset > 0 {
            let previous = (offset - limit).max(0);
            html.push_str(&format!(
                r#"<button type="button" class="btn-secondary task-page-btn" data-gb-task-page="{}">Previous</button>"#,
                html_escape(&navigation.url(previous))
            ));
        }
        if offset + limit < total {
            let next = offset + limit;
            html.push_str(&format!(
                r#"<button type="button" class="btn-secondary task-page-btn" data-gb-task-page="{}">Next</button>"#,
                html_escape(&navigation.url(next))
            ));
        }
        html.push_str("</div>");
    }

    let now = Utc::now();
    for task in &result {
        let cls = status_class(&task.status);
        let title = html_escape(&task.title);
        let desc = task
            .description
            .as_deref()
            .map(html_escape)
            .unwrap_or_else(String::new);
        let progress = task.progress.unwrap_or(0);
        let status_text = html_escape(&task.status);
        let priority = html_escape(&task.priority);
        let done = matches!(
            task.status.as_str(),
            "done" | "complete" | "completed" | "resolved"
        );
        let bucket = due_bucket(&task.status, task.due_date, now);
        let overdue = bucket == DueBucket::Overdue;
        let due_soon = bucket == DueBucket::DueSoon;
        let is_subtask = task.parent_id.is_some();
        let mut card_class = if is_subtask {
            format!("task-card task-card-subtask {cls}")
        } else {
            format!("task-card {cls}")
        };
        if overdue {
            card_class.push_str(" overdue");
        } else if due_soon {
            card_class.push_str(" due-soon");
        }
        let due_badge = if overdue {
            "<span class=\"task-due-badge overdue\">Overdue</span>".to_string()
        } else if due_soon {
            "<span class=\"task-due-badge due-soon\">Due soon</span>".to_string()
        } else {
            String::new()
        };
        let parent_attr = task
            .parent_id
            .map(|pid| format!(" data-parent-id=\"{pid}\""))
            .unwrap_or_else(String::new);
        let complete_action = if done {
            format!(
                r#"<button class="task-action-btn" title="Reopen" onclick="event.stopPropagation(); reopenTask('{id}')">↩</button>"#,
                id = task.id
            )
        } else {
            format!(
                r#"<button class="task-action-btn" title="Complete" onclick="event.stopPropagation(); completeTask('{id}')">✓</button>"#,
                id = task.id
            )
        };
        html.push_str(&format!(
            r#"<div class="{card_class}" data-task-id="{id}"{parent_attr} onclick="selectTask('{id}')">
  <div class="task-card-header">
    <span class="task-card-icon">📋</span>
    <span class="task-card-title">{title}</span>
  </div>
  <div class="task-card-meta">
    <span class="task-card-status {cls}">{status_text}</span>
    <span class="task-card-priority">{priority}</span>
    {due_badge}
  </div>
  <div class="task-card-progress">
    <div class="task-progress-bar"><div class="task-progress-fill" style="width:{progress}%"></div></div>
    <span class="task-progress-percent">{progress}%</span>
  </div>
  <div class="task-card-actions">
    <button class="task-action-btn" title="Edit" onclick="event.stopPropagation(); editTask('{id}')">✏️</button>
    {complete_action}
    <button class="task-action-btn" title="Delete" onclick="event.stopPropagation(); deleteTask('{id}')">🗑</button>
  </div>
</div>"#,
            id = task.id,
            card_class = card_class,
            parent_attr = parent_attr,
            cls = cls,
            title = title,
            status_text = status_text,
            priority = priority,
            due_badge = due_badge,
            progress = progress,
            complete_action = complete_action,
        ));
        if !desc.is_empty() {
            html.push_str(&format!(
                r#"<div class="task-card-subtitle" style="padding:0 12px 8px;color:var(--text-secondary);font-size:12px">{}</div>"#,
                desc
            ));
        }
    }

    Html(html).into_response()
}

pub async fn handle_ui_tasks_stats(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Query(query): Query<UiStatsQuery>,
) -> impl IntoResponse {
    let stats = crate::task_api::stats::load_task_stats(&state, &headers, &query).await;
    Html(format!(
        r#"<div class="task-stats">
  <span class="stat"><b>{total}</b> all</span>
  <span class="stat"><b>{active}</b> active</span>
  <span class="stat"><b>{completed}</b> done</span>
  <span class="stat stat-overdue"><b>{overdue}</b> overdue</span>
  <span class="stat stat-due-soon"><b>{due_soon}</b> due soon</span>
</div>"#,
        total = stats.total,
        active = stats.active,
        completed = stats.completed,
        overdue = stats.overdue,
        due_soon = stats.due_soon,
    ))
    .into_response()
}
