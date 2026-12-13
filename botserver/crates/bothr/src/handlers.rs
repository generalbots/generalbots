use axum::extract::{Json, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::{Connection, RunQueryDsl};
use uuid::Uuid;

use crate::db;
use crate::storage::ensure_schema_sync;

/// HR records require an explicit, signed workspace. Never read or write
/// the shared nil branch when a session has no workspace claim.
pub(crate) fn resolve_branch(headers: &HeaderMap) -> Result<Uuid, (StatusCode, String)> {
    botcore::shared::tenant::branch_from_claims(headers)
        .filter(|id| !id.is_nil())
        .ok_or_else(|| (StatusCode::FORBIDDEN, "Workspace required".to_string()))
}

pub use crate::employees::{create_employee, list_employees, update_employee};

pub async fn list_recruitment(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] position: String,
        #[diesel(sql_type = diesel::sql_types::Text)] department: String,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)] candidates: i64,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] opened_at: chrono::DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, position, department, status, candidates, opened_at
         FROM hr_recruitment WHERE branch_id = $1 ORDER BY opened_at DESC LIMIT 500",
    ).bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn).map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "position": r.position, "department": r.department,
        "status": r.status, "candidates": r.candidates, "opened_at": r.opened_at,
    })).collect();
    Ok(Json(serde_json::json!({"items": items})))
}

#[derive(serde::Deserialize)]
pub struct AttendanceQuery {
    date: Option<chrono::NaiveDate>,
}

pub async fn list_attendance(headers: HeaderMap, Query(query): Query<AttendanceQuery>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)] employee_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] employee: String,
        #[diesel(sql_type = diesel::sql_types::Text)] department: String,
        #[diesel(sql_type = diesel::sql_types::Date)] date: chrono::NaiveDate,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] clock_in: chrono::DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)] clock_out: Option<chrono::DateTime<Utc>>,
        #[diesel(sql_type = diesel::sql_types::Numeric)] hours_worked: rust_decimal::Decimal,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT a.id, a.employee_id, a.date, a.clock_in, a.clock_out, a.hours_worked,
         COALESCE(e.name, '') AS employee, COALESCE(e.department, '') AS department
         FROM hr_attendance a LEFT JOIN hr_employees e ON e.id = a.employee_id AND e.branch_id = a.branch_id
         WHERE a.branch_id = $1 AND ($2 IS NULL OR a.date = $2)
         ORDER BY a.date DESC, a.clock_in DESC LIMIT 500",
    ).bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(query.date)
    .load(&mut conn).map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "employee_id": r.employee_id, "employee": r.employee, "department": r.department, "date": r.date.to_string(),
        "clock_in": r.clock_in, "clock_out": r.clock_out, "hours_worked": r.hours_worked.to_string(),
    })).collect();
    Ok(Json(serde_json::json!({"items": items})))
}

pub async fn list_performance(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Cycle {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] name: String,
        #[diesel(sql_type = diesel::sql_types::Date)] start_date: chrono::NaiveDate,
        #[diesel(sql_type = diesel::sql_types::Date)] end_date: chrono::NaiveDate,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)] completed: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)] total: i64,
    }
    #[derive(diesel::QueryableByName)]
    struct Goal {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] title: String,
        #[diesel(sql_type = diesel::sql_types::Integer)] completion: i32,
        #[diesel(sql_type = diesel::sql_types::Date)] due_date: chrono::NaiveDate,
        #[diesel(sql_type = diesel::sql_types::Text)] employee: String,
    }
    let cycles: Vec<Cycle> = diesel::sql_query(
        "SELECT id, name, start_date, end_date, status, completed, total
         FROM hr_review_cycles WHERE branch_id = $1 ORDER BY start_date DESC LIMIT 200",
    ).bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn).map_err(db::map_diesel_err)?;
    let goals: Vec<Goal> = diesel::sql_query(
        "SELECT g.id, g.title, g.completion, g.due_date, COALESCE(e.name, 'Unassigned') AS employee
         FROM hr_goals g LEFT JOIN hr_employees e ON e.id = g.employee_id AND e.branch_id = g.branch_id
         WHERE g.branch_id = $1 ORDER BY g.due_date ASC LIMIT 200",
    ).bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn).map_err(db::map_diesel_err)?;
    let cycles_json: Vec<serde_json::Value> = cycles.into_iter().map(|c| serde_json::json!({
        "id": c.id, "name": c.name,
        "start_date": c.start_date.to_string(), "end_date": c.end_date.to_string(),
        "status": c.status, "completed": c.completed, "total": c.total,
    })).collect();
    let goals_json: Vec<serde_json::Value> = goals.into_iter().map(|g| serde_json::json!({
        "id": g.id, "title": g.title, "completion": g.completion,
        "due_date": g.due_date.to_string(), "employee": g.employee,
    })).collect();
    Ok(Json(serde_json::json!({
        "review_cycles": cycles_json,
        "goals": goals_json,
    })))
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    c: i64,
}

pub async fn list_payroll(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] period_label: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)] employee_count: i64,
        #[diesel(sql_type = diesel::sql_types::Numeric)] gross: rust_decimal::Decimal,
        #[diesel(sql_type = diesel::sql_types::Numeric)] net: rust_decimal::Decimal,
        #[diesel(sql_type = diesel::sql_types::Numeric)] taxes: rust_decimal::Decimal,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] run_at: chrono::DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, period_label, employee_count, gross, net, taxes, status, run_at
         FROM hr_payroll_runs WHERE branch_id = $1 ORDER BY run_at DESC LIMIT 200",
    ).bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn).map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "period_label": r.period_label, "employee_count": r.employee_count,
        "gross": r.gross.to_string(), "net": r.net.to_string(), "taxes": r.taxes.to_string(),
        "status": r.status, "run_at": r.run_at,
    })).collect();
    Ok(Json(serde_json::json!({"items": items})))
}

pub async fn run_payroll(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let now = Utc::now();
    let id = Uuid::new_v4();
    let period = now.format("%Y-%m").to_string();
    let label = format!("Payroll {period}");
    let count: i64 = diesel::sql_query(
        "SELECT COUNT(*) AS c FROM hr_employees WHERE branch_id = $1 AND status = 'active'",
    ).bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<CountRow>(&mut conn).map_err(db::map_diesel_err)?.c;
    // Only headcount is available here. Never mark an uncalculated draft as paid.
    let written = conn.transaction::<usize, diesel::result::Error, _>(|db| {
        // Serialize draft creation for this branch and month before checking existence.
        diesel::sql_query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind::<diesel::sql_types::Text, _>(format!("hr-payroll:{branch}:{period}"))
            .execute(db)?;
        diesel::sql_query(
            "INSERT INTO hr_payroll_runs (id, period_label, employee_count, gross, net, taxes, status, run_at, branch_id)
             SELECT $1, $2, $3, 0, 0, 0, 'draft', $4, $5
             WHERE NOT EXISTS (SELECT 1 FROM hr_payroll_runs WHERE branch_id = $5 AND period_label = $2)",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Text, _>(&label)
        .bind::<diesel::sql_types::BigInt, _>(count)
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(db)
    }).map_err(db::map_diesel_err)?;
    if written == 0 {
        return Err((StatusCode::CONFLICT, "Payroll period already exists".into()));
    }
    Ok(Json(serde_json::json!({"item": {"id": id, "period_label": label, "employee_count": count, "status": "draft", "run_at": now}})))
}

pub async fn list_benefits(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] plan: String,
        #[diesel(sql_type = diesel::sql_types::Text)] provider: String,
        #[diesel(sql_type = diesel::sql_types::Text)] type_: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)] enrolled: i64,
        #[diesel(sql_type = diesel::sql_types::Numeric)] monthly_cost: rust_decimal::Decimal,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, plan, provider, type AS type_, enrolled, monthly_cost, status
         FROM hr_benefits WHERE branch_id = $1 ORDER BY plan ASC LIMIT 500",
    ).bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn).map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "plan": r.plan, "provider": r.provider, "type": r.type_,
        "enrolled": r.enrolled, "monthly_cost": r.monthly_cost.to_string(), "status": r.status,
    })).collect();
    Ok(Json(serde_json::json!({"items": items})))
}

pub async fn list_training(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] course: String,
        #[diesel(sql_type = diesel::sql_types::Text)] provider: String,
        #[diesel(sql_type = diesel::sql_types::Text)] duration: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)] assigned: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)] completed: i64,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, course, provider, duration, assigned, completed, status
         FROM hr_training_courses WHERE branch_id = $1 ORDER BY course ASC LIMIT 500",
    ).bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn).map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "course": r.course, "provider": r.provider, "duration": r.duration,
        "assigned": r.assigned, "completed": r.completed, "status": r.status,
    })).collect();
    Ok(Json(serde_json::json!({"items": items})))
}

pub async fn add_course(headers: HeaderMap, Json(item): Json<serde_json::Value>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let id = Uuid::new_v4();
    let course = item.get("course").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let provider = item.get("provider").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let duration = item.get("duration").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let assigned = item.get("assigned").and_then(|v| v.as_i64()).unwrap_or(0);
    let completed = item.get("completed").and_then(|v| v.as_i64()).unwrap_or(0);
    let status = item.get("status").and_then(|v| v.as_str()).unwrap_or("open").to_string();
    diesel::sql_query(
        "INSERT INTO hr_training_courses (id, course, provider, duration, assigned, completed, status, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&course)
    .bind::<diesel::sql_types::Text, _>(&provider)
    .bind::<diesel::sql_types::Text, _>(&duration)
    .bind::<diesel::sql_types::BigInt, _>(assigned)
    .bind::<diesel::sql_types::BigInt, _>(completed)
    .bind::<diesel::sql_types::Text, _>(&status)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn).map_err(db::map_diesel_err)?;
    Ok(Json(serde_json::json!({"item": {"id": id, "course": course, "provider": provider, "duration": duration, "assigned": assigned, "completed": completed, "status": status}})))
}

pub async fn create_recruitment(headers: HeaderMap, Json(item): Json<serde_json::Value>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let id = Uuid::new_v4();
    let now = Utc::now();
    let position = item.get("position").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let department = item.get("department").and_then(|v| v.as_str()).unwrap_or("").to_string();
    diesel::sql_query(
        "INSERT INTO hr_recruitment (id, position, department, status, candidates, opened_at, branch_id)
         VALUES ($1, $2, $3, 'open', 0, $4, $5)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&position)
    .bind::<diesel::sql_types::Text, _>(&department)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn).map_err(db::map_diesel_err)?;
    Ok(Json(serde_json::json!({"item": {"id": id, "position": position, "department": department, "status": "open", "candidates": 0, "opened_at": now}})))
}

pub async fn start_review_cycle(headers: HeaderMap, Json(item): Json<serde_json::Value>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let id = Uuid::new_v4();
    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("Review Cycle").to_string();
    let start = item.get("start_date").and_then(|v| v.as_str()).and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
    let end = item.get("end_date").and_then(|v| v.as_str()).and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
    if matches!((start, end), (Some(from), Some(to)) if to < from) {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "Invalid review period".into()));
    }
    let total: i64 = diesel::sql_query(
        "SELECT COUNT(*) AS c FROM hr_employees WHERE branch_id = $1 AND status = 'active'",
    ).bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<CountRow>(&mut conn).map_err(db::map_diesel_err)?.c;
    diesel::sql_query(
        "INSERT INTO hr_review_cycles (id, name, start_date, end_date, status, completed, total, branch_id)
         VALUES ($1, $2, $3, $4, 'active', 0, $5, $6)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&name)
    .bind::<diesel::sql_types::Date, _>(start.unwrap_or_else(|| Utc::now().date_naive()))
    .bind::<diesel::sql_types::Date, _>(end.unwrap_or_else(|| Utc::now().date_naive()))
    .bind::<diesel::sql_types::BigInt, _>(total)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn).map_err(db::map_diesel_err)?;
    Ok(Json(serde_json::json!({"item": {"id": id, "name": name, "status": "active", "completed": 0, "total": total}})))
}

pub async fn list_reports(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct DeptRow {
        #[diesel(sql_type = diesel::sql_types::Text)] department: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)] cnt: i64,
    }
    let departments: Vec<DeptRow> = diesel::sql_query(
        "SELECT COALESCE(department, 'unassigned') AS department, COUNT(*) AS cnt
         FROM hr_employees WHERE branch_id = $1 GROUP BY department ORDER BY cnt DESC",
    ).bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn).map_err(db::map_diesel_err)?;
    let total: i64 = diesel::sql_query("SELECT COUNT(*) AS c FROM hr_employees WHERE branch_id = $1")
        .bind::<diesel::sql_types::Uuid, _>(branch).get_result::<CountRow>(&mut conn).map_err(db::map_diesel_err)?.c;
    let terminated: i64 = diesel::sql_query("SELECT COUNT(*) AS c FROM hr_employees WHERE branch_id = $1 AND status = 'terminated'")
        .bind::<diesel::sql_types::Uuid, _>(branch).get_result::<CountRow>(&mut conn).map_err(db::map_diesel_err)?.c;
    let active: i64 = diesel::sql_query("SELECT COUNT(*) AS c FROM hr_employees WHERE branch_id = $1 AND status = 'active'")
        .bind::<diesel::sql_types::Uuid, _>(branch).get_result::<CountRow>(&mut conn).map_err(db::map_diesel_err)?.c;
    #[derive(diesel::QueryableByName)]
    struct Pipeline {
        #[diesel(sql_type = diesel::sql_types::BigInt)] on_leave: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)] vacancies: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)] reviews: i64,
        #[diesel(sql_type = diesel::sql_types::Double)] avg_age: f64,
    }
    let pipeline = diesel::sql_query(
        "SELECT (SELECT COUNT(*) FROM hr_employees WHERE branch_id = $1 AND status = 'on_leave') AS on_leave,
         (SELECT COALESCE(SUM(GREATEST(total - completed, 0)), 0)::bigint FROM hr_review_cycles
          WHERE branch_id = $1 AND status = 'active') AS reviews,
         COUNT(*) AS vacancies, COALESCE(AVG(EXTRACT(EPOCH FROM (NOW() - opened_at)) / 86400.0), 0)::float8 AS avg_age
         FROM hr_recruitment WHERE branch_id = $1 AND status = 'open'",
    ).bind::<diesel::sql_types::Uuid, _>(branch).get_result::<Pipeline>(&mut conn).map_err(db::map_diesel_err)?;
    let attrition_rate = if total > 0 { (terminated as f64 / total as f64) * 100.0 } else { 0.0 };
    Ok(Json(serde_json::json!({
        "total": total,
        "active": active,
        "terminated": terminated,
        "attrition_rate": format!("{:.1}", attrition_rate),
        "avg_open_days": pipeline.avg_age,
        "on_leave": pipeline.on_leave,
        "vacancies": pipeline.vacancies,
        "pending_reviews": pipeline.reviews,
        "departments": departments.into_iter().map(|d| serde_json::json!({"department": d.department, "count": d.cnt})).collect::<Vec<_>>(),
    })))
}