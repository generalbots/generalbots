//! #4747 — HR time-off requests and onboarding tasks for the employee workflow.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::NaiveDate;
use diesel::RunQueryDsl;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::db;
use crate::handlers::resolve_branch;
use crate::storage::ensure_schema_sync;

fn parse_date(raw: Option<&str>, message: &'static str) -> Result<NaiveDate, (StatusCode, String)> {
    let text = raw.unwrap_or("").trim();
    if text.is_empty() {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, message.to_string()));
    }
    NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map_err(|_| (StatusCode::UNPROCESSABLE_ENTITY, "Dates use YYYY-MM-DD.".to_string()))
}

fn parse_employee(raw: Option<&str>) -> Result<Uuid, (StatusCode, String)> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|value| Uuid::parse_str(value).ok())
        .ok_or_else(|| (StatusCode::UNPROCESSABLE_ENTITY, "Choose an employee.".to_string()))
}

fn clean_text(raw: Option<&str>, max_chars: usize, message: &'static str) -> Result<String, (StatusCode, String)> {
    let text = raw.unwrap_or("").trim();
    if text.is_empty() || text.chars().count() > max_chars {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, message.to_string()));
    }
    Ok(text.to_string())
}

fn employee_exists(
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

#[derive(diesel::QueryableByName)]
struct TimeOffRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    employee_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    employee: String,
    #[diesel(sql_type = diesel::sql_types::Date)]
    start_date: NaiveDate,
    #[diesel(sql_type = diesel::sql_types::Date)]
    end_date: NaiveDate,
    #[diesel(sql_type = diesel::sql_types::Text)]
    request_type: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    reason: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
}

const TIME_OFF_SELECT: &str = "SELECT r.id, r.employee_id, COALESCE(e.name, '') AS employee, \
    r.start_date, r.end_date, r.request_type, r.reason, r.status \
    FROM hr_time_off_requests r \
    LEFT JOIN hr_employees e ON e.id = r.employee_id AND e.branch_id = r.branch_id";

fn time_off_json(row: TimeOffRow) -> Value {
    json!({
        "id": row.id,
        "employee_id": row.employee_id,
        "employee": row.employee,
        "start_date": row.start_date.to_string(),
        "end_date": row.end_date.to_string(),
        "type": row.request_type,
        "reason": row.reason,
        "status": row.status,
    })
}

pub async fn list_time_off(headers: HeaderMap) -> Result<Json<Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let rows = diesel::sql_query(format!(
        "{TIME_OFF_SELECT} WHERE r.branch_id = $1 ORDER BY r.created_at DESC LIMIT 200"
    ))
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load::<TimeOffRow>(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<Value> = rows.into_iter().map(time_off_json).collect();
    Ok(Json(json!({ "items": items })))
}

pub async fn create_time_off(
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let employee_id = parse_employee(body.get("employee_id").and_then(|value| value.as_str()))?;
    let start_date = parse_date(
        body.get("start_date").and_then(|value| value.as_str()),
        "Choose a start date.",
    )?;
    let end_date = parse_date(
        body.get("end_date").and_then(|value| value.as_str()),
        "Choose an end date.",
    )?;
    if end_date < start_date {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "The end date cannot precede the start date.".to_string(),
        ));
    }
    let request_type = body
        .get("type")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| matches!(*value, "vacation" | "sick" | "personal" | "parental"))
        .unwrap_or("vacation")
        .to_string();
    let reason = body
        .get("reason")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim()
        .chars()
        .take(500)
        .collect::<String>();
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    if !employee_exists(&mut conn, branch, employee_id)? {
        return Err((StatusCode::NOT_FOUND, "Employee not found in this branch.".to_string()));
    }
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO hr_time_off_requests
            (id, employee_id, branch_id, start_date, end_date, request_type, reason, status)
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'pending')",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(employee_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Date, _>(start_date)
    .bind::<diesel::sql_types::Date, _>(end_date)
    .bind::<diesel::sql_types::Text, _>(&request_type)
    .bind::<diesel::sql_types::Text, _>(&reason)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    let row = diesel::sql_query(format!(
        "{TIME_OFF_SELECT} WHERE r.id = $1 AND r.branch_id = $2 LIMIT 1"
    ))
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<TimeOffRow>(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(json!({ "item": time_off_json(row) })))
}

pub async fn update_time_off(
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let status = body
        .get("status")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| matches!(*value, "pending" | "approved" | "rejected"))
        .ok_or_else(|| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                "Status must be pending, approved or rejected.".to_string(),
            )
        })?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let changed = diesel::sql_query(
        "UPDATE hr_time_off_requests SET status = $1, updated_at = NOW()
         WHERE id = $2 AND branch_id = $3",
    )
    .bind::<diesel::sql_types::Text, _>(status)
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    if changed == 0 {
        return Err((StatusCode::NOT_FOUND, "Time-off request not found.".to_string()));
    }
    let row = diesel::sql_query(format!(
        "{TIME_OFF_SELECT} WHERE r.id = $1 AND r.branch_id = $2 LIMIT 1"
    ))
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<TimeOffRow>(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(json!({ "item": time_off_json(row) })))
}

#[derive(diesel::QueryableByName)]
struct OnboardingRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    employee_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    employee: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    title: String,
    #[diesel(sql_type = diesel::sql_types::Date)]
    due_date: NaiveDate,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
}

const ONBOARDING_SELECT: &str = "SELECT t.id, t.employee_id, COALESCE(e.name, '') AS employee, \
    t.title, t.due_date, t.status \
    FROM hr_onboarding_tasks t \
    LEFT JOIN hr_employees e ON e.id = t.employee_id AND e.branch_id = t.branch_id";

fn onboarding_json(row: OnboardingRow) -> Value {
    json!({
        "id": row.id,
        "employee_id": row.employee_id,
        "employee": row.employee,
        "title": row.title,
        "due_date": row.due_date.to_string(),
        "status": row.status,
    })
}

pub async fn list_onboarding(headers: HeaderMap) -> Result<Json<Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let rows = diesel::sql_query(format!(
        "{ONBOARDING_SELECT} WHERE t.branch_id = $1 ORDER BY t.due_date ASC, t.created_at ASC LIMIT 200"
    ))
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load::<OnboardingRow>(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<Value> = rows.into_iter().map(onboarding_json).collect();
    Ok(Json(json!({ "items": items })))
}

pub async fn create_onboarding(
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let employee_id = parse_employee(body.get("employee_id").and_then(|value| value.as_str()))?;
    let title = clean_text(
        body.get("title").and_then(|value| value.as_str()),
        200,
        "An onboarding task needs a title.",
    )?;
    let due_date = parse_date(
        body.get("due_date").and_then(|value| value.as_str()),
        "Choose a due date.",
    )?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    if !employee_exists(&mut conn, branch, employee_id)? {
        return Err((StatusCode::NOT_FOUND, "Employee not found in this branch.".to_string()));
    }
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO hr_onboarding_tasks (id, employee_id, branch_id, title, due_date, status)
         VALUES ($1, $2, $3, $4, $5, 'pending')",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(employee_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(&title)
    .bind::<diesel::sql_types::Date, _>(due_date)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    let row = diesel::sql_query(format!(
        "{ONBOARDING_SELECT} WHERE t.id = $1 AND t.branch_id = $2 LIMIT 1"
    ))
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<OnboardingRow>(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(json!({ "item": onboarding_json(row) })))
}

pub async fn update_onboarding(
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let status = body
        .get("status")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| matches!(*value, "pending" | "done"))
        .ok_or_else(|| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                "Status must be pending or done.".to_string(),
            )
        })?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let changed = diesel::sql_query(
        "UPDATE hr_onboarding_tasks SET status = $1, updated_at = NOW()
         WHERE id = $2 AND branch_id = $3",
    )
    .bind::<diesel::sql_types::Text, _>(status)
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    if changed == 0 {
        return Err((StatusCode::NOT_FOUND, "Onboarding task not found.".to_string()));
    }
    let row = diesel::sql_query(format!(
        "{ONBOARDING_SELECT} WHERE t.id = $1 AND t.branch_id = $2 LIMIT 1"
    ))
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<OnboardingRow>(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(json!({ "item": onboarding_json(row) })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_employee_ids_are_validated() {
        assert!(parse_date(Some("2026-12-01"), "x").is_ok());
        assert!(parse_date(Some("12/01/2026"), "x").is_err());
        assert!(parse_date(None, "x").is_err());
        assert!(parse_employee(Some("not-a-uuid")).is_err());
        assert!(parse_employee(Some("00000000-0000-0000-0000-000000000001")).is_ok());
        assert!(clean_text(Some("  "), 10, "x").is_err());
        assert_eq!(clean_text(Some(" Onboarding "), 20, "x"), Ok("Onboarding".to_string()));
    }
}
