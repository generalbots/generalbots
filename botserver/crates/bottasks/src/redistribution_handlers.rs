//! Read-only deadline monitoring lists and overview (#4302/#4305).

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Date, Nullable as SqlNullable, Text, Timestamptz, Uuid as SqlUuid};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;

use crate::state::TasksState;
use crate::task_api::handlers::{internal_error_response, resolve_branch};
use crate::task_api::viewer::viewer_user_id;

#[derive(Debug, Deserialize)]
pub struct DeadlineListQuery {
    pub task_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub assignee_id: Option<Uuid>,
    pub mine: Option<bool>,
}

#[derive(QueryableByName)]
struct DeadlineRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    title: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = SqlNullable<SqlUuid>)]
    assignee_id: Option<Uuid>,
    #[diesel(sql_type = SqlNullable<SqlUuid>)]
    project_id: Option<Uuid>,
    #[diesel(sql_type = SqlNullable<Timestamptz>)]
    due_date: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    due_all_day: bool,
    #[diesel(sql_type = SqlNullable<Text>)]
    due_timezone: Option<String>,
    #[diesel(sql_type = SqlNullable<Date>)]
    due_date_only: Option<chrono::NaiveDate>,
}

fn error(status: StatusCode, code: &str, message: &str) -> Response {
    (status, Json(json!({"error": code, "message": message}))).into_response()
}

async fn load_deadline_list(
    state: &Arc<TasksState>,
    headers: &HeaderMap,
    query: &DeadlineListQuery,
    bucket: &str,
) -> Result<Vec<serde_json::Value>, Response> {
    let branch_id = resolve_branch(state, headers);
    let mut conn = state
        .pool
        .get()
        .map_err(|error| internal_error_response(format!("Pool error: {error}")))?;
    let assignee_filter = if query.mine == Some(true) {
        match viewer_user_id(&mut conn, headers) {
            Some(id) => Some(id),
            None => {
                return Err(error(
                    StatusCode::UNAUTHORIZED,
                    "auth_required",
                    "Sign in to list your tasks",
                ))
            }
        }
    } else {
        query.assignee_id
    };
    if query.task_id.is_none() && query.project_id.is_none() && assignee_filter.is_none() {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "scope_required",
            "Select a task, project or owner before listing deadlines",
        ));
    }
    let mut conditions = vec![
        "branch_id = $1".to_string(),
        "status NOT IN ('done','complete','completed','resolved','canceled','cancelled','paused','on_hold')".to_string(),
    ];
    let mut index = 1usize;
    let mut bind_task = false;
    if query.task_id.is_some() {
        index += 1;
        conditions.push(format!("id = ${index}"));
        bind_task = true;
    }
    let mut bind_project = false;
    if query.project_id.is_some() {
        index += 1;
        conditions.push(format!("project_id = ${index}"));
        bind_project = true;
    }
    let mut bind_assignee = false;
    if assignee_filter.is_some() {
        index += 1;
        conditions.push(format!("assignee_id = ${index}"));
        bind_assignee = true;
    }
    match bucket {
        "overdue" => conditions.push("due_date IS NOT NULL AND due_date < NOW()".to_string()),
        "due-soon" => conditions.push(
            "due_date IS NOT NULL AND due_date >= NOW() AND due_date <= NOW() + INTERVAL '24 hours'".to_string(),
        ),
        _ => conditions.push("due_date IS NOT NULL".to_string()),
    }
    let sql = format!(
        "SELECT id, title, status, assignee_id, project_id, due_date, due_all_day, \
                due_timezone, due_date_only FROM tasks WHERE {} \
         ORDER BY due_date ASC, id ASC LIMIT 200",
        conditions.join(" AND ")
    );
    let mut builder = diesel::sql_query(&sql).bind::<SqlUuid, _>(branch_id);
    if bind_task {
        builder = builder.bind::<SqlUuid, _>(query.task_id.unwrap_or(Uuid::nil()));
    }
    if bind_project {
        builder = builder.bind::<SqlUuid, _>(query.project_id.unwrap_or(Uuid::nil()));
    }
    if bind_assignee {
        builder = builder.bind::<SqlUuid, _>(assignee_filter.unwrap_or(Uuid::nil()));
    }
    let rows = builder
        .load::<DeadlineRow>(&mut conn)
        .map_err(|error| internal_error_response(format!("Deadline query error: {error}")))?;
    Ok(rows
        .into_iter()
        .map(|row| {
            json!({
                "id": row.id,
                "title": row.title,
                "status": row.status,
                "assignee_id": row.assignee_id,
                "project_id": row.project_id,
                "due_date": row.due_date,
                "due_all_day": row.due_all_day,
                "due_timezone": row.due_timezone,
                "due_date_only": row.due_date_only,
            })
        })
        .collect())
}

pub async fn handle_deadline_overdue(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Query(query): Query<DeadlineListQuery>,
) -> Response {
    match load_deadline_list(&state, &headers, &query, "overdue").await {
        Ok(tasks) => Json(json!({"tasks": tasks, "count": tasks.len(), "read_only": true})).into_response(),
        Err(response) => response,
    }
}

pub async fn handle_deadline_due_soon(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Query(query): Query<DeadlineListQuery>,
) -> Response {
    match load_deadline_list(&state, &headers, &query, "due-soon").await {
        Ok(tasks) => Json(json!({"tasks": tasks, "count": tasks.len(), "read_only": true})).into_response(),
        Err(response) => response,
    }
}

pub async fn handle_deadline_overview(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
) -> Response {
    let branch_id = resolve_branch(&state, &headers);
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => return internal_error_response(format!("Pool error: {error}")),
    };
    match crate::deadline_delivery::monitoring_summary(&mut conn, branch_id) {
        Ok(summary) => Json(summary).into_response(),
        Err(error) => internal_error_response(error),
    }
}
