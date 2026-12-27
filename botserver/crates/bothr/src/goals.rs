//! #4747 — actionable performance goals scoped to the HR branch.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::NaiveDate;
use diesel::{OptionalExtension, RunQueryDsl};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::db;
use crate::handlers::resolve_branch;
use crate::storage::ensure_schema_sync;

const MAX_TITLE_CHARS: usize = 200;

pub(crate) fn clean_title(raw: Option<&str>) -> Result<String, &'static str> {
    let text = raw.unwrap_or("").trim();
    if text.is_empty() {
        return Err("A goal title is required.");
    }
    if text.chars().count() > MAX_TITLE_CHARS {
        return Err("The goal title is too long.");
    }
    Ok(text.to_string())
}

pub(crate) fn clean_completion(raw: Option<i64>) -> Result<i32, &'static str> {
    match raw.unwrap_or(0) {
        value @ 0..=100 => Ok(value as i32),
        _ => Err("Goal completion must be between 0 and 100."),
    }
}

pub(crate) fn clean_due_date(raw: Option<&str>) -> Result<NaiveDate, &'static str> {
    let text = raw.unwrap_or("").trim();
    if text.is_empty() {
        return Err("A goal due date is required.");
    }
    NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map_err(|_| "Dates use YYYY-MM-DD.")
}

fn parse_uuid(raw: Option<&str>, message: &'static str) -> Result<Uuid, (StatusCode, String)> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|value| Uuid::parse_str(value).ok())
        .ok_or_else(|| (StatusCode::UNPROCESSABLE_ENTITY, message.to_string()))
}

#[derive(diesel::QueryableByName)]
struct GoalRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    employee_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    title: String,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    completion: i32,
    #[diesel(sql_type = diesel::sql_types::Date)]
    due_date: NaiveDate,
    #[diesel(sql_type = diesel::sql_types::Text)]
    employee: String,
}

const GOAL_SELECT: &str = "SELECT g.id, g.employee_id, g.title, g.completion, g.due_date, \
    COALESCE(e.name, 'Unassigned') AS employee \
    FROM hr_goals g LEFT JOIN hr_employees e ON e.id = g.employee_id AND e.branch_id = g.branch_id";

fn goal_json(row: GoalRow) -> Value {
    json!({
        "id": row.id,
        "employee_id": row.employee_id,
        "title": row.title,
        "completion": row.completion,
        "due_date": row.due_date.to_string(),
        "employee": row.employee,
    })
}

fn employee_in_branch(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    employee_id: Uuid,
) -> Result<bool, (StatusCode, String)> {
    #[derive(diesel::QueryableByName)]
    struct ExistsRow {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        found: bool,
    }
    diesel::sql_query(
        "SELECT EXISTS(SELECT 1 FROM hr_employees WHERE id = $1 AND branch_id = $2) AS found",
    )
    .bind::<diesel::sql_types::Uuid, _>(employee_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<ExistsRow>(conn)
    .map(|row| row.found)
    .map_err(db::map_diesel_err)
}

pub async fn list_goals(headers: HeaderMap) -> Result<Json<Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let rows = diesel::sql_query(format!(
        "{GOAL_SELECT} WHERE g.branch_id = $1 ORDER BY g.due_date ASC LIMIT 200"
    ))
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load::<GoalRow>(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<Value> = rows.into_iter().map(goal_json).collect();
    Ok(Json(json!({ "items": items })))
}

pub async fn create_goal(
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let title = clean_title(body.get("title").and_then(|value| value.as_str()))
        .map_err(|message| (StatusCode::UNPROCESSABLE_ENTITY, message.to_string()))?;
    let employee_id = parse_uuid(
        body.get("employee_id").and_then(|value| value.as_str()),
        "Choose an employee for this goal.",
    )?;
    let completion = clean_completion(body.get("completion").and_then(|value| value.as_i64()))
        .map_err(|message| (StatusCode::UNPROCESSABLE_ENTITY, message.to_string()))?;
    let due_date = clean_due_date(body.get("due_date").and_then(|value| value.as_str()))
        .map_err(|message| (StatusCode::UNPROCESSABLE_ENTITY, message.to_string()))?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    if !employee_in_branch(&mut conn, branch, employee_id)? {
        return Err((
            StatusCode::NOT_FOUND,
            "Employee not found in this branch.".to_string(),
        ));
    }
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO hr_goals (id, employee_id, title, completion, due_date, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(employee_id)
    .bind::<diesel::sql_types::Text, _>(&title)
    .bind::<diesel::sql_types::Integer, _>(completion)
    .bind::<diesel::sql_types::Date, _>(due_date)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    let row = diesel::sql_query(format!("{GOAL_SELECT} WHERE g.id = $1 AND g.branch_id = $2 LIMIT 1"))
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<GoalRow>(&mut conn)
        .map_err(db::map_diesel_err)?;
    Ok(Json(json!({ "item": goal_json(row) })))
}

pub async fn update_goal(
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let current = diesel::sql_query(format!("{GOAL_SELECT} WHERE g.id = $1 AND g.branch_id = $2 LIMIT 1"))
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<GoalRow>(&mut conn)
        .optional()
        .map_err(db::map_diesel_err)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Goal not found.".to_string()))?;
    let title = match body.get("title") {
        Some(_) => clean_title(body.get("title").and_then(|value| value.as_str()))
            .map_err(|message| (StatusCode::UNPROCESSABLE_ENTITY, message.to_string()))?,
        None => current.title.clone(),
    };
    let completion = match body.get("completion") {
        Some(_) => clean_completion(body.get("completion").and_then(|value| value.as_i64()))
            .map_err(|message| (StatusCode::UNPROCESSABLE_ENTITY, message.to_string()))?,
        None => current.completion,
    };
    let due_date = match body.get("due_date") {
        Some(_) => clean_due_date(body.get("due_date").and_then(|value| value.as_str()))
            .map_err(|message| (StatusCode::UNPROCESSABLE_ENTITY, message.to_string()))?,
        None => current.due_date,
    };
    let employee_id = match body.get("employee_id") {
        Some(_) => parse_uuid(
            body.get("employee_id").and_then(|value| value.as_str()),
            "Choose an employee for this goal.",
        )?,
        None => current.employee_id,
    };
    if !employee_in_branch(&mut conn, branch, employee_id)? {
        return Err((
            StatusCode::NOT_FOUND,
            "Employee not found in this branch.".to_string(),
        ));
    }
    let updated = diesel::sql_query(
        "UPDATE hr_goals SET title = $1, completion = $2, due_date = $3, employee_id = $4
         WHERE id = $5 AND branch_id = $6",
    )
    .bind::<diesel::sql_types::Text, _>(&title)
    .bind::<diesel::sql_types::Integer, _>(completion)
    .bind::<diesel::sql_types::Date, _>(due_date)
    .bind::<diesel::sql_types::Uuid, _>(employee_id)
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    if updated == 0 {
        return Err((StatusCode::NOT_FOUND, "Goal not found.".to_string()));
    }
    let row = diesel::sql_query(format!("{GOAL_SELECT} WHERE g.id = $1 AND g.branch_id = $2 LIMIT 1"))
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<GoalRow>(&mut conn)
        .map_err(db::map_diesel_err)?;
    Ok(Json(json!({ "item": goal_json(row) })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goal_input_validation_is_bounded() {
        assert!(clean_title(None).is_err());
        assert!(clean_title(Some("   ")).is_err());
        assert_eq!(clean_title(Some(" Ship it ")), Ok("Ship it".to_string()));
        assert!(clean_title(Some(&"x".repeat(201))).is_err());
        assert_eq!(clean_completion(None), Ok(0));
        assert_eq!(clean_completion(Some(100)), Ok(100));
        assert!(clean_completion(Some(-1)).is_err());
        assert!(clean_completion(Some(101)).is_err());
        assert!(matches!(
            clean_due_date(Some("2026-12-31")),
            Ok(date) if date.to_string() == "2026-12-31"
        ));
        assert!(clean_due_date(None).is_err());
        assert!(clean_due_date(Some("31/12/2026")).is_err());
    }
}
