use axum::extract::{Json, Path, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::{NaiveDate, Utc};
use diesel::RunQueryDsl;
use uuid::Uuid;

use crate::{db, handlers::resolve_branch, storage::ensure_schema_sync};

#[derive(serde::Deserialize)]
pub struct Page {
    offset: Option<i64>,
}

fn hire_date(
    item: &serde_json::Value,
) -> Result<Option<chrono::DateTime<Utc>>, (StatusCode, String)> {
    let Some(raw) = item.get("hired_at") else {
        return Ok(None);
    };
    raw.as_str()
        .and_then(|text| NaiveDate::parse_from_str(text, "%Y-%m-%d").ok())
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .map(|date| Some(date.and_utc()))
        .ok_or_else(|| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                "Invalid hire date".to_string(),
            )
        })
}

pub async fn list_employees(
    headers: HeaderMap,
    Query(page): Query<Page>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {e}"),
        )
    })?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        email: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        department: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        role: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        hired_at: chrono::DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        created_at: chrono::DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, name, email, department, role, status, hired_at, created_at
         FROM hr_employees WHERE branch_id = $1 ORDER BY name ASC, id LIMIT 500 OFFSET $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::BigInt, _>(page.offset.unwrap_or_default().max(0))
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "name": r.name, "email": r.email, "department": r.department,
        "role": r.role, "status": r.status, "hired_at": r.hired_at, "created_at": r.created_at,
    })).collect();
    Ok(Json(serde_json::json!({"items": items})))
}

pub async fn create_employee(
    headers: HeaderMap,
    Json(item): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {e}"),
        )
    })?;
    let id = Uuid::new_v4();
    let now = Utc::now();
    let hired_at = hire_date(&item)?.unwrap_or(now);
    let name = item
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if name.trim().is_empty() {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Employee name required".into(),
        ));
    }
    let email = item
        .get("email")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let department = item
        .get("department")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let role = item
        .get("role")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    diesel::sql_query(
        "INSERT INTO hr_employees (id, name, email, department, role, status, hired_at, created_at, branch_id)
         VALUES ($1, $2, $3, $4, $5, 'active', $6, $7, $8)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&name)
    .bind::<diesel::sql_types::Text, _>(&email)
    .bind::<diesel::sql_types::Text, _>(&department)
    .bind::<diesel::sql_types::Text, _>(&role)
    .bind::<diesel::sql_types::Timestamptz, _>(hired_at)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn).map_err(db::map_diesel_err)?;
    Ok(Json(
        serde_json::json!({"item": {"id": id, "name": name, "email": email, "department": department, "role": role, "status": "active", "hired_at": hired_at}}),
    ))
}

pub async fn update_employee(
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(item): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let parsed =
        Uuid::parse_str(&id).map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id: {e}")))?;
    let branch = resolve_branch(&headers)?;
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {e}"),
        )
    })?;
    let name = item
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if name.trim().is_empty() {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Employee name required".into(),
        ));
    }
    let email = item
        .get("email")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let department = item
        .get("department")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let role = item
        .get("role")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let status = item.get("status").and_then(|v| v.as_str());
    if let Some(value) = status {
        if !matches!(value, "active" | "on_leave" | "terminated") {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                "Invalid employee status".into(),
            ));
        }
    }
    let hired_at = hire_date(&item)?;
    let n = diesel::sql_query(
        "UPDATE hr_employees SET name = $1, email = $2, department = $3, role = $4, status = COALESCE($5, status), hired_at = COALESCE($8, hired_at) WHERE id = $6 AND branch_id = $7",
    )
    .bind::<diesel::sql_types::Text, _>(&name)
    .bind::<diesel::sql_types::Text, _>(&email)
    .bind::<diesel::sql_types::Text, _>(&department)
    .bind::<diesel::sql_types::Text, _>(&role)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(status)
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(hired_at)
    .execute(&mut conn).map_err(db::map_diesel_err)?;
    if n == 0 {
        return Err((StatusCode::NOT_FOUND, "Employee not found".to_string()));
    }
    Ok(Json(
        serde_json::json!({"item": {"id": parsed, "name": name, "email": email, "department": department, "role": role, "status": status}}),
    ))
}

#[cfg(test)]
mod tests {
    use super::hire_date;
    use serde_json::json;

    #[test]
    fn hire_date_allows_omission_and_rejects_invalid_dates() {
        assert_eq!(hire_date(&json!({})), Ok(None));
        assert!(hire_date(&json!({"hired_at":"2025-02-29"})).is_err());
        let day = hire_date(&json!({"hired_at":"2024-02-29"}))
            .ok()
            .flatten()
            .map(|date| date.date_naive().to_string());
        assert_eq!(day.as_deref(), Some("2024-02-29"));
    }
}
