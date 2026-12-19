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
use crate::task_api::deadline_rules::{
    DUE_SOON_DUE_SQL, OVERDUE_DUE_SQL, RISK_EXCLUDED_STATUS_SQL,
};
use crate::task_api::filter_scope::page_bounds;
use crate::task_api::handlers::{internal_error_response, resolve_branch};
use crate::task_api::viewer::viewer_user_id;

#[derive(Debug, Deserialize)]
pub struct DeadlineListQuery {
    pub task_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub assignee_id: Option<Uuid>,
    pub mine: Option<bool>,
    /// Bounded pagination for large risk lists (#4306).
    pub offset: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    n: i64,
}

struct DeadlinePage {
    tasks: Vec<serde_json::Value>,
    total: i64,
    offset: i64,
    limit: i64,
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
) -> Result<DeadlinePage, Response> {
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
    let (offset, limit) = page_bounds(query.offset, query.limit);
    let mut conditions = vec![
        "branch_id = $1".to_string(),
        format!("status NOT IN ({RISK_EXCLUDED_STATUS_SQL})"),
        "($2::uuid IS NULL OR id = $2)".to_string(),
        "($3::uuid IS NULL OR project_id = $3)".to_string(),
        "($4::uuid IS NULL OR assignee_id = $4)".to_string(),
    ];
    match bucket {
        "overdue" => conditions.push(OVERDUE_DUE_SQL.to_string()),
        "due-soon" => conditions.push(DUE_SOON_DUE_SQL.to_string()),
        _ => conditions.push("due_date IS NOT NULL".to_string()),
    }
    let where_sql = conditions.join(" AND ");
    let total = diesel::sql_query(format!(
        "SELECT count(*) AS n FROM tasks WHERE {where_sql}"
    ))
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlNullable<SqlUuid>, _>(query.task_id)
    .bind::<SqlNullable<SqlUuid>, _>(query.project_id)
    .bind::<SqlNullable<SqlUuid>, _>(assignee_filter)
    .get_result::<CountRow>(&mut conn)
    .map_err(|error| internal_error_response(format!("Deadline count error: {error}")))?
    .n;
    let sql = format!(
        "SELECT id, title, status, assignee_id, project_id, due_date, due_all_day, \
                due_timezone, due_date_only FROM tasks WHERE {where_sql} \
         ORDER BY due_date ASC, id ASC LIMIT $5 OFFSET $6"
    );
    let rows = diesel::sql_query(&sql)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<SqlNullable<SqlUuid>, _>(query.task_id)
        .bind::<SqlNullable<SqlUuid>, _>(query.project_id)
        .bind::<SqlNullable<SqlUuid>, _>(assignee_filter)
        .bind::<diesel::sql_types::BigInt, _>(limit)
        .bind::<diesel::sql_types::BigInt, _>(offset)
        .load::<DeadlineRow>(&mut conn)
        .map_err(|response| {
            internal_error_response(format!("Deadline query error: {response}"))
        })?;
    let tasks = rows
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
        .collect();
    Ok(DeadlinePage {
        tasks,
        total,
        offset,
        limit,
    })
}

fn deadline_page_response(page: DeadlinePage) -> Response {
    let visible = page.tasks.len() as i64;
    Json(json!({
        "tasks": page.tasks,
        "count": visible,
        "total": page.total,
        "visible": visible,
        "offset": page.offset,
        "limit": page.limit,
        "has_more": page.offset + visible < page.total,
        "read_only": true,
    }))
    .into_response()
}

pub async fn handle_deadline_overdue(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Query(query): Query<DeadlineListQuery>,
) -> Response {
    match load_deadline_list(&state, &headers, &query, "overdue").await {
        Ok(page) => deadline_page_response(page),
        Err(response) => response,
    }
}

pub async fn handle_deadline_due_soon(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Query(query): Query<DeadlineListQuery>,
) -> Response {
    match load_deadline_list(&state, &headers, &query, "due-soon").await {
        Ok(page) => deadline_page_response(page),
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
