use axum::{
    extract::{Path, Query},
    http::{header, HeaderMap, StatusCode},
    Extension, Json,
};
use botcore::shared::tenant::{branch_from_request, org_from_request};
use botsecurity_auth::AuthenticatedUser;
use chrono::{DateTime, NaiveDate, Utc};
use diesel::{
    r2d2::{ConnectionManager, PooledConnection},
    sql_types::{BigInt, Bool, Nullable, Numeric, Text, Timestamptz, Uuid as SqlUuid},
    PgConnection, QueryableByName, RunQueryDsl,
};
use rust_decimal::Decimal;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{access::can_view_directory, db, storage::ensure_schema_sync};

type Error = (StatusCode, String);
type Connection = PooledConnection<ConnectionManager<PgConnection>>;
type Response = ([(header::HeaderName, &'static str); 1], Json<Value>);

fn response(body: Value) -> Response {
    ([(header::CACHE_CONTROL, "private, no-store")], Json(body))
}

#[derive(serde::Deserialize)]
pub struct Page {
    offset: Option<i64>,
}

// Match the dashboard's tenant resolution for signed tokens and suite cookies.
// Never fall back to a shared nil branch for personnel data.
fn connection(headers: &HeaderMap) -> Result<(Connection, Uuid), Error> {
    let denied = || (StatusCode::FORBIDDEN, "Authorized HR branch required".to_string());
    let org = org_from_request(headers).filter(|id| !id.is_nil()).ok_or_else(denied)?;
    ensure_schema_sync()?;
    let mut conn = db::pool()?.get().map_err(|_| {
        (StatusCode::INTERNAL_SERVER_ERROR, "Employee records unavailable".to_string())
    })?;
    let branch = branch_from_request(headers, &mut conn)
        .filter(|id| !id.is_nil())
        .ok_or_else(denied)?;
    #[derive(diesel::QueryableByName)]
    struct Scope {
        #[diesel(sql_type = Bool)]
        allowed: bool,
    }
    let scope = diesel::sql_query(
        "SELECT EXISTS(SELECT 1 FROM branches WHERE id = $1 AND org_id = $2 AND is_active) AS allowed",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(org)
    .get_result::<Scope>(&mut conn)
    .map_err(db::map_diesel_err)?;
    if !scope.allowed {
        return Err(denied());
    }
    Ok((conn, branch))
}

fn can_manage(user: &AuthenticatedUser) -> bool {
    user.is_authenticated() && user.is_admin()
}

fn authorize(user: &AuthenticatedUser) -> Result<(), Error> {
    if can_manage(user) {
        Ok(())
    } else {
        Err((StatusCode::FORBIDDEN, "HR administrator required".into()))
    }
}

fn authorize_directory(user: &AuthenticatedUser) -> Result<(), Error> {
    if can_view_directory(user) {
        Ok(())
    } else {
        Err((StatusCode::FORBIDDEN, "HR directory access required".into()))
    }
}

fn invalid(field: &str) -> Error {
    (StatusCode::UNPROCESSABLE_ENTITY, format!("Invalid employee {field}"))
}

fn hire_date(item: &Value) -> Result<Option<DateTime<Utc>>, Error> {
    let Some(raw) = item.get("hired_at") else {
        return Ok(None);
    };
    raw.as_str()
        .and_then(|text| NaiveDate::parse_from_str(text, "%Y-%m-%d").ok())
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .map(|date| Some(date.and_utc()))
        .ok_or_else(|| invalid("hire date"))
}

fn salary(item: &Value) -> Result<Option<Decimal>, Error> {
    let amount = match item.get("salary") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Number(number)) => number.to_string(),
        _ => return Err(invalid("salary")),
    };
    let value = Decimal::from_str_exact(&amount).map_err(|_| invalid("salary"))?;
    if value < Decimal::ZERO || value >= Decimal::from(1_000_000_000_000_i64)
        || value.normalize().scale() > 2
    {
        return Err(invalid("salary"));
    }
    Ok(Some(value))
}

fn text<'a>(item: &'a Value, field: &str) -> Result<Option<&'a str>, Error> {
    item.get(field)
        .map(|value| value.as_str().map(str::trim).ok_or_else(|| invalid(field)))
        .transpose()
}

struct Profile<'a> {
    name: &'a str,
    email: Option<&'a str>,
    department: Option<&'a str>,
    role: Option<&'a str>,
    status: Option<&'a str>,
    hired_at: Option<DateTime<Utc>>,
    location: Option<&'a str>,
    manager: Option<&'a str>,
    employment_type: Option<&'a str>,
    salary: Option<Decimal>,
    salary_supplied: bool,
}

impl<'a> Profile<'a> {
    fn parse(item: &'a Value) -> Result<Self, Error> {
        let name = text(item, "name")?.filter(|s| !s.is_empty()).ok_or_else(|| invalid("name"))?;
        let status = text(item, "status")?;
        let location = text(item, "location")?;
        let employment_type = text(item, "employment_type")?;
        if !matches!(status, None | Some("active" | "on_leave" | "terminated")) {
            return Err(invalid("status"));
        }
        if !matches!(location, None | Some("" | "sao-paulo" | "rio" | "remote" | "new-york")) {
            return Err(invalid("location"));
        }
        if !matches!(employment_type, None | Some("" | "full-time" | "part-time" | "contractor" | "intern")) {
            return Err(invalid("employment type"));
        }
        Ok(Self {
            name,
            email: text(item, "email")?,
            department: text(item, "department")?,
            role: text(item, "role")?,
            status,
            hired_at: hire_date(item)?,
            location,
            manager: text(item, "manager")?,
            employment_type,
            salary: salary(item)?,
            salary_supplied: item.get("salary").is_some(),
        })
    }
}

// Keep compensation and manager details out of shared directory responses.
#[derive(diesel::QueryableByName, serde::Serialize)]
struct Employee {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    email: String,
    #[diesel(sql_type = Text)]
    department: String,
    #[diesel(sql_type = Text)]
    role: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Timestamptz)]
    hired_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
    #[diesel(sql_type = Text)]
    location: String,
    #[diesel(sql_type = Text)]
    employment_type: String,
}

#[derive(diesel::QueryableByName, serde::Serialize)]
struct EmployeeDetails {
    #[diesel(embed)]
    #[serde(flatten)]
    employee: Employee,
    #[diesel(sql_type = Text)]
    manager: String,
    #[diesel(sql_type = Nullable<Text>)]
    salary: Option<String>,
}

pub async fn list_employees(
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Query(page): Query<Page>,
) -> Result<Response, Error> {
    let (mut conn, branch) = connection(&headers)?;
    let items = diesel::sql_query(
        "SELECT id, name, email, department, role, status, hired_at, created_at, location, employment_type
         FROM hr_employees WHERE branch_id = $1 ORDER BY name ASC, id LIMIT 500 OFFSET $2",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<BigInt, _>(page.offset.unwrap_or_default().max(0))
    .load::<Employee>(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(response(json!({"items": items, "can_manage": can_manage(&user)})))
}

pub async fn employee_details(
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
) -> Result<Response, Error> {
    authorize_directory(&user)?;
    let (mut conn, branch) = connection(&headers)?;
    let item = if can_manage(&user) {
        let item = diesel::sql_query(
            "SELECT id, name, email, department, role, status, hired_at, created_at, location,
                    employment_type, manager, salary::text AS salary
             FROM hr_employees WHERE id = $1 AND branch_id = $2",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(branch)
        .get_result::<EmployeeDetails>(&mut conn)
        .map_err(db::map_diesel_err)?;
        serde_json::to_value(item).map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?
    } else {
        let item = diesel::sql_query(
            "SELECT id, name, email, department, role, status, hired_at, created_at, location,
                    employment_type
             FROM hr_employees WHERE id = $1 AND branch_id = $2",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(branch)
        .get_result::<Employee>(&mut conn)
        .map_err(db::map_diesel_err)?;
        serde_json::to_value(item).map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?
    };
    Ok(response(json!({"item": item})))
}

pub async fn create_employee(
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Json(item): Json<Value>,
) -> Result<Response, Error> {
    authorize(&user)?;
    let p = Profile::parse(&item)?;
    let (mut conn, branch) = connection(&headers)?;
    let now = Utc::now();
    let saved = diesel::sql_query(
        "INSERT INTO hr_employees
            (id, name, email, department, role, status, hired_at, created_at, branch_id, updated_at,
             location, manager, employment_type, salary)
         VALUES ($1, $2, $3, $4, $5, 'active', $6, $7, $8, $7, $9, $10, $11, $12)
         RETURNING id, name, email, department, role, status, hired_at, created_at, location, employment_type",
    )
    .bind::<SqlUuid, _>(Uuid::new_v4())
    .bind::<Text, _>(p.name)
    .bind::<Text, _>(p.email.unwrap_or_default())
    .bind::<Text, _>(p.department.unwrap_or_default())
    .bind::<Text, _>(p.role.unwrap_or_default())
    .bind::<Timestamptz, _>(p.hired_at.unwrap_or(now))
    .bind::<Timestamptz, _>(now)
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(p.location.unwrap_or_default())
    .bind::<Text, _>(p.manager.unwrap_or_default())
    .bind::<Text, _>(p.employment_type.unwrap_or_default())
    .bind::<Nullable<Numeric>, _>(p.salary)
    .get_result::<Employee>(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(response(json!({"item": saved})))
}

pub async fn update_employee(
    headers: HeaderMap,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
    Json(item): Json<Value>,
) -> Result<Response, Error> {
    authorize(&user)?;
    let p = Profile::parse(&item)?;
    let (mut conn, branch) = connection(&headers)?;
    let saved = diesel::sql_query(
        "UPDATE hr_employees SET name = $1, email = COALESCE($2, email),
            department = COALESCE($3, department), role = COALESCE($4, role),
            status = COALESCE($5, status), hired_at = COALESCE($6, hired_at),
            location = COALESCE($7, location), manager = COALESCE($8, manager),
            employment_type = COALESCE($9, employment_type),
            salary = CASE WHEN $10 THEN $11::numeric ELSE salary END, updated_at = statement_timestamp()
         WHERE id = $12 AND branch_id = $13
         RETURNING id, name, email, department, role, status, hired_at, created_at, location, employment_type",
    )
    .bind::<Text, _>(p.name)
    .bind::<Nullable<Text>, _>(p.email)
    .bind::<Nullable<Text>, _>(p.department)
    .bind::<Nullable<Text>, _>(p.role)
    .bind::<Nullable<Text>, _>(p.status)
    .bind::<Nullable<Timestamptz>, _>(p.hired_at)
    .bind::<Nullable<Text>, _>(p.location)
    .bind::<Nullable<Text>, _>(p.manager)
    .bind::<Nullable<Text>, _>(p.employment_type)
    .bind::<Bool, _>(p.salary_supplied)
    .bind::<Nullable<Numeric>, _>(p.salary)
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(branch)
    .get_result::<Employee>(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(response(json!({"item": saved})))
}

#[cfg(test)]
mod tests {
    use super::*;
    use botsecurity_auth::Role;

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

    #[test]
    fn profile_distinguishes_a_status_change_from_clearing_compensation() {
        let status = json!({"name":"Ana Lima", "status":"terminated"});
        let clear = json!({"name":"Ana Lima", "salary":null});
        assert!(Profile::parse(&status).is_ok_and(|p| {
            !p.salary_supplied && p.hired_at.is_none() && p.employment_type.is_none()
                && p.location.is_none() && p.manager.is_none()
        }));
        assert!(Profile::parse(&clear).is_ok_and(|p| p.salary_supplied && p.salary.is_none()));
        assert_eq!(salary(&json!({"salary":0})), Ok(Some(Decimal::ZERO)));
        assert_eq!(salary(&json!({"salary":"1200.05"})), Ok(Some(Decimal::new(120005, 2))));
        for value in ["-1", "1.001", "1000000000000", "abc"] {
            assert!(salary(&json!({"salary":value})).is_err());
        }
    }

    #[test]
    fn profile_validates_directory_codes() {
        let item = json!({
            "name":"Ana Lima", "manager":" Lee ", "location":"remote",
            "employment_type":"part-time", "hired_at":"2022-06-01"
        });
        assert!(Profile::parse(&item).is_ok_and(|p| {
            p.manager == Some("Lee") && p.location == Some("remote")
                && p.employment_type == Some("part-time") && p.hired_at.is_some()
        }));
        assert!(Profile::parse(&json!({"name":"Ana", "location":"unknown"})).is_err());
        assert!(Profile::parse(&json!({"name":"Ana", "employment_type":"unknown"})).is_err());
    }

    #[test]
    fn directory_viewers_can_open_a_redacted_profile_but_only_admins_can_edit() {
        let user = AuthenticatedUser::new(Uuid::new_v4(), "employee".into());
        assert!(authorize(&user).is_err());
        assert!(authorize(&user.clone().with_role(Role::Admin)).is_ok());
        assert!(authorize_directory(&user).is_err());
        assert!(authorize_directory(&user.with_role(Role::Admin)).is_ok());
        let details = EmployeeDetails {
            employee: Employee {
                id: Uuid::new_v4(), name: "Ana".into(), email: String::new(),
                department: "hr".into(), role: "Analyst".into(), status: "active".into(),
                hired_at: Utc::now(), created_at: Utc::now(), location: "remote".into(),
                employment_type: "intern".into(),
            },
            manager: "Lee".into(),
            salary: Some("123.45".into()),
        };
        let directory = json!(&details.employee);
        assert!(directory.get("salary").is_none() && directory.get("manager").is_none());
        let detail = json!(details);
        assert_eq!(detail["salary"], "123.45");
        assert_eq!(detail["name"], "Ana");
    }
}
