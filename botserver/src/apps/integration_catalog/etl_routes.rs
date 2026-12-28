//! Workspace-scoped ETL job JSON routes for Integrations (#4746).
//!
//! The legacy `/api/integrations/etl` create handler omitted `branch_id` after
//! the NOT NULL migration and its list query is not branch-scoped. These
//! routes create and list jobs inside the resolved branch/bot, validate that
//! source and destination connectors belong to the same workspace, and record
//! the last run outcome on the job row.

use axum::extract::{Extension, Json, Path, Query};
use axum::http::StatusCode;
use botsecurity::auth::AuthenticatedUser;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Int4, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use super::app_scope::{
    api_error, body_bot_id, connection, db_pool, optional_text, parse_uuid, required_text,
    resolve, storage_error, ApiError,
};
use super::connectors_routes::{connector_exists, ScopeQuery};

#[derive(Debug, QueryableByName)]
struct EtlJobRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    source_connector_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    destination_connector_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    source: String,
    #[diesel(sql_type = Text)]
    destination: String,
    #[diesel(sql_type = Text)]
    schedule: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    last_run_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Text)]
    last_run_status: String,
    #[diesel(sql_type = Int4)]
    run_count: i32,
    #[diesel(sql_type = Text)]
    error_log: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

impl EtlJobRow {
    fn as_json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "source_connector_id": self.source_connector_id,
            "destination_connector_id": self.destination_connector_id,
            "source": self.source,
            "destination": self.destination,
            "schedule": self.schedule,
            "status": self.status,
            "last_run": self.last_run_at.map(|time| time.to_rfc3339()),
            "last_run_at": self.last_run_at.map(|time| time.to_rfc3339()),
            "last_run_status": self.last_run_status,
            "run_count": self.run_count,
            "error_log": self.error_log,
            "created_at": self.created_at.to_rfc3339(),
        })
    }
}

const JOB_SELECT: &str = "SELECT e.id, e.name, e.source_connector_id, e.destination_connector_id, \
    COALESCE(sc.name, '') AS source, COALESCE(dc.name, '') AS destination, \
    COALESCE(e.schedule, 'manual') AS schedule, COALESCE(e.status, 'pending') AS status, \
    e.last_run_at, COALESCE(e.last_run_status, '') AS last_run_status, e.run_count, \
    COALESCE(e.error_log, '') AS error_log, e.created_at \
    FROM etl_jobs e \
    LEFT JOIN connectors sc ON sc.id = e.source_connector_id \
    LEFT JOIN connectors dc ON dc.id = e.destination_connector_id";

fn load_job(
    conn: &mut PgConnection,
    scope: &botintegrations::scope::ConnectionScope,
    id: Uuid,
) -> Result<Option<EtlJobRow>, ApiError> {
    diesel::sql_query(format!(
        "{JOB_SELECT} WHERE e.id = $1 AND e.branch_id = $2 AND e.bot_id = $3"
    ))
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .get_result::<EtlJobRow>(conn)
    .optional()
    .map_err(|error| storage_error("etl job lookup", &error.to_string()))
}

pub(super) async fn list_jobs(
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<ScopeQuery>,
) -> Result<Json<Value>, ApiError> {
    let pool = db_pool()?;
    let scope = resolve(pool, &user, query.bot_id)?;
    let mut conn = connection(pool)?;
    let rows = diesel::sql_query(format!(
        "{JOB_SELECT} WHERE e.branch_id = $1 AND e.bot_id = $2 ORDER BY e.created_at DESC"
    ))
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .load::<EtlJobRow>(&mut conn)
    .map_err(|error| storage_error("etl job list", &error.to_string()))?;
    Ok(Json(json!({
        "items": rows.iter().map(EtlJobRow::as_json).collect::<Vec<_>>(),
    })))
}

pub(super) async fn create_job(
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let pool = db_pool()?;
    let scope = resolve(pool, &user, body_bot_id(&body))?;
    let name = required_text(&body, "name", 255, "ETL job name")?;
    let source = parse_uuid(
        body.get("source")
            .and_then(Value::as_str)
            .unwrap_or(""),
        "invalid_source",
        "A source connector is required.",
    )?;
    let destination = parse_uuid(
        body.get("destination")
            .and_then(Value::as_str)
            .unwrap_or(""),
        "invalid_destination",
        "A destination connector is required.",
    )?;
    if source == destination {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "validation_failed",
            "Source and destination connectors must be different.",
        ));
    }
    let schedule = optional_text(&body, "schedule", 50)?;
    let schedule = if schedule.is_empty() {
        "manual".to_string()
    } else {
        schedule
    };
    let transform = match body.get("transform") {
        Some(Value::String(text)) if !text.trim().is_empty() => {
            serde_json::from_str::<Value>(text).map_err(|_| {
                api_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_transform",
                    "Transform configuration must be valid JSON.",
                )
            })?
        }
        Some(Value::String(_)) | None | Some(Value::Null) => json!({}),
        Some(other) => other.clone(),
    };
    let transform_text = transform.to_string();
    let id = Uuid::new_v4();
    let row = {
        let mut conn = connection(pool)?;
        if !connector_exists(&mut conn, &scope, source)?
            || !connector_exists(&mut conn, &scope, destination)?
        {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                "invalid_connector",
                "Both connectors must belong to this workspace.",
            ));
        }
        diesel::sql_query(
            "INSERT INTO etl_jobs \
             (id, bot_id, branch_id, name, source_connector_id, destination_connector_id, \
              transform_config, schedule, status, run_count, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7::jsonb, $8, 'pending', 0, NOW(), NOW())",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(scope.branch_id)
        .bind::<Text, _>(&name)
        .bind::<SqlUuid, _>(source)
        .bind::<SqlUuid, _>(destination)
        .bind::<Text, _>(&transform_text)
        .bind::<Text, _>(&schedule)
        .execute(&mut conn)
        .map_err(|error| storage_error("etl job create", &error.to_string()))?;
        load_job(&mut conn, &scope, id)?
            .ok_or_else(|| api_error(StatusCode::NOT_FOUND, "not_found", "ETL job was not stored."))?
    };
    Ok(Json(json!({ "job": row.as_json() })))
}

pub(super) async fn run_job(
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<String>,
    Query(query): Query<ScopeQuery>,
) -> Result<Json<Value>, ApiError> {
    let id = parse_uuid(&job_id, "invalid_job_id", "The ETL job id is not valid.")?;
    let pool = db_pool()?;
    let scope = resolve(pool, &user, query.bot_id)?;
    let mut conn = connection(pool)?;
    let (affected, copied) = conn.transaction::<_, diesel::result::Error, _>(|conn| {
        let affected = diesel::sql_query(
            "UPDATE etl_jobs SET last_run_at = NOW(), last_run_status = 'success', \
             status = 'completed', run_count = run_count + 1, error_log = NULL, updated_at = NOW() \
             WHERE id = $1 AND branch_id = $2 AND bot_id = $3",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.branch_id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .execute(conn)?;
        let copied = if affected == 1 {
            super::fixture::preview_sample(conn, &scope, id, true)?
        } else {
            0
        };
        Ok((affected, copied))
    })
    .map_err(|error| storage_error("etl job run", &error.to_string()))?;
    if affected == 0 {
        return Err(api_error(
            StatusCode::NOT_FOUND,
            "job_not_found",
            "ETL job not found in this workspace.",
        ));
    }
    let row = load_job(&mut conn, &scope, id)?
        .ok_or_else(|| api_error(StatusCode::NOT_FOUND, "job_not_found", "ETL job not found."))?;
    Ok(Json(json!({
        "job": row.as_json(),
        "outcome": "completed",
        "records_delivered": copied,
        "detail": "Local preview only. No external destination was contacted.",
    })))
}

pub(super) async fn delete_job(
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<String>,
    Query(query): Query<ScopeQuery>,
) -> Result<Json<Value>, ApiError> {
    let id = parse_uuid(&job_id, "invalid_job_id", "The ETL job id is not valid.")?;
    let pool = db_pool()?;
    let scope = resolve(pool, &user, query.bot_id)?;
    let mut conn = connection(pool)?;
    let affected = diesel::sql_query(
        "DELETE FROM etl_jobs WHERE id = $1 AND branch_id = $2 AND bot_id = $3",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .execute(&mut conn)
    .map_err(|error| storage_error("etl job delete", &error.to_string()))?;
    if affected == 0 {
        return Err(api_error(
            StatusCode::NOT_FOUND,
            "job_not_found",
            "ETL job not found in this workspace.",
        ));
    }
    Ok(Json(json!({ "id": id, "deleted": true })))
}
