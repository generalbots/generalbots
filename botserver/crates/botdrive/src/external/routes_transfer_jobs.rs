//! HTTP controls for one-way bridge jobs (#3145).
//!
//! `/api/external-drives/transfers/*` is the provider surface. The same
//! handlers are also mounted at `/api/transfers/*` and
//! `/api/integrations/transfers/*`, the names the Integrations window was
//! specified with; the RBAC catalogue must list those prefixes or default-deny
//! answers 403 before the handler runs.
//!
//! Every route resolves the caller's branch first, so a job of another tenant
//! is a 404, never a cross-tenant read or control.

use super::routes::{caller_branch, surface, ApiResult};
use super::surface::{SurfaceCode, SurfaceError};
use super::transfer_control::{self, Schedule};
use super::transfer_store;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
    Extension, Json, Router,
};
use botcore::shared::state::AppState;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

/// Routes under the provider namespace.
pub fn configure() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/external-drives/transfers/dead-letter",
            get(list_dead_letter),
        )
        .route("/api/external-drives/transfers/:id/audit", get(list_audit))
        .route("/api/external-drives/transfers/:id/pause", post(pause))
        .route("/api/external-drives/transfers/:id/resume", post(resume))
        .route("/api/external-drives/transfers/:id/cancel", post(cancel))
        .route("/api/external-drives/transfers/:id/retry", post(retry))
        .route(
            "/api/external-drives/transfers/:id/schedule",
            post(schedule),
        )
}

/// The aliases specified for the Integrations window (#3141, #3145).
pub fn configure_alias() -> Router<Arc<AppState>> {
    let mut router = Router::new();
    for prefix in ["/api/transfers", "/api/integrations/transfers"] {
        router = router
            .route(prefix, get(super::routes_transfers::list_transfers))
            .route(&format!("{prefix}/dead-letter"), get(list_dead_letter))
            .route(&format!("{prefix}/:id"), get(status))
            .route(&format!("{prefix}/:id/audit"), get(list_audit))
            .route(&format!("{prefix}/:id/pause"), post(pause))
            .route(&format!("{prefix}/:id/resume"), post(resume))
            .route(&format!("{prefix}/:id/cancel"), post(cancel))
            .route(&format!("{prefix}/:id/retry"), post(retry))
            .route(&format!("{prefix}/:id/schedule"), post(schedule));
    }
    router
}

#[derive(Debug, Deserialize)]
pub struct LimitQuery {
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ScheduleBody {
    pub schedule: String,
}

fn db_error(error: String) -> (StatusCode, Json<Value>) {
    surface(SurfaceError::with_detail(SurfaceCode::ProviderError, error))
}

fn load_job(
    state: &AppState,
    branch_id: Uuid,
    job_id: Uuid,
) -> ApiResult<transfer_store::TransferJob> {
    let mut conn = super::db::conn(&state.conn).map_err(db_error)?;
    transfer_store::get_job(&mut conn, branch_id, job_id)
        .map_err(db_error)?
        .ok_or_else(|| surface(SurfaceError::new(SurfaceCode::NotFound)))
}

fn conflict(message: &str) -> (StatusCode, Json<Value>) {
    let mut body = SurfaceError::new(SurfaceCode::InvalidRequest).body();
    body["error"] = json!(message);
    (StatusCode::CONFLICT, Json(body))
}

/// `GET /api/external-drives/transfers/dead-letter` — exhausted retries.
pub async fn list_dead_letter(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<LimitQuery>,
) -> ApiResult<Json<Value>> {
    let branch_id = caller_branch(&state, &user)?;
    let mut conn = super::db::conn(&state.conn).map_err(db_error)?;
    let jobs = transfer_store::list_dead_letter(&mut conn, branch_id, params.limit.unwrap_or(50))
        .map_err(db_error)?;
    let transfers: Vec<Value> = jobs.iter().map(super::routes_transfers::job_json).collect();
    Ok(Json(json!({ "transfers": transfers, "dead_letter": true })))
}

/// `GET .../:id/audit` — the immutable run/control trail.
pub async fn list_audit(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let branch_id = caller_branch(&state, &user)?;
    let mut conn = super::db::conn(&state.conn).map_err(db_error)?;
    transfer_store::get_job(&mut conn, branch_id, job_id)
        .map_err(db_error)?
        .ok_or_else(|| surface(SurfaceError::new(SurfaceCode::NotFound)))?;
    let events = transfer_store::list_audit(&mut conn, branch_id, job_id, 500).map_err(db_error)?;
    Ok(Json(json!({ "events": events })))
}

fn audit(
    conn: &mut diesel::PgConnection,
    job: &transfer_store::TransferJob,
    action: &str,
    outcome: &str,
    actor: Uuid,
    metadata: Value,
) {
    if let Err(error) =
        transfer_store::record_audit(conn, job, action, outcome, Some(actor), &metadata)
    {
        log::warn!("transfer audit {} for {} failed: {error}", action, job.id);
    }
}

/// `POST .../:id/pause` — stop at the next item boundary.
pub async fn pause(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let branch_id = caller_branch(&state, &user)?;
    let mut conn = super::db::conn(&state.conn).map_err(db_error)?;
    let job = transfer_store::get_job(&mut conn, branch_id, job_id)
        .map_err(db_error)?
        .ok_or_else(|| surface(SurfaceError::new(SurfaceCode::NotFound)))?;
    let changed = transfer_store::set_control(
        &mut conn,
        branch_id,
        job_id,
        &["running", "queued", "scheduled"],
        "paused",
        Some("user"),
    )
    .map_err(db_error)?;
    if !changed {
        return Err(conflict("the job cannot be paused in its current state"));
    }
    audit(&mut conn, &job, "job.paused", "ok", user.user_id, json!({}));
    drop(conn);
    Ok(Json(super::routes_transfers::job_json(&load_job(
        &state, branch_id, job_id,
    )?)))
}

/// `POST .../:id/resume` — continue a paused schedule or replay a stopped run.
pub async fn resume(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let branch_id = caller_branch(&state, &user)?;
    let job = load_job(&state, branch_id, job_id)?;
    if job.status != "paused" {
        return Err(conflict("only a paused job can be resumed"));
    }
    {
        let mut conn = super::db::conn(&state.conn).map_err(db_error)?;
        audit(
            &mut conn,
            &job,
            "job.resumed",
            "ok",
            user.user_id,
            json!({}),
        );
    }
    if let Some(schedule) = job.schedule.as_deref() {
        let next =
            transfer_control::next_run(schedule, Utc::now()).map_err(|error| conflict(&error))?;
        let mut conn = super::db::conn(&state.conn).map_err(db_error)?;
        let changed = transfer_store::set_control(
            &mut conn,
            branch_id,
            job_id,
            &["paused"],
            "scheduled",
            None,
        )
        .map_err(db_error)?;
        if !changed {
            return Err(conflict("the schedule could not be resumed"));
        }
        transfer_store::set_next_run(&mut conn, job_id, next).map_err(db_error)?;
    } else if transfer_control::is_active(job_id) {
        let mut conn = super::db::conn(&state.conn).map_err(db_error)?;
        transfer_store::set_control(&mut conn, branch_id, job_id, &["paused"], "running", None)
            .map_err(db_error)?;
    } else {
        let mut conn = super::db::conn(&state.conn).map_err(db_error)?;
        transfer_store::set_control(&mut conn, branch_id, job_id, &["paused"], "queued", None)
            .map_err(db_error)?;
        drop(conn);
        transfer_control::replay(state.clone(), &job).map_err(|error| conflict(&error))?;
    }
    Ok(Json(super::routes_transfers::job_json(&load_job(
        &state, branch_id, job_id,
    )?)))
}

/// `POST .../:id/cancel` — terminal; counters and checkpoints stay readable.
pub async fn cancel(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let branch_id = caller_branch(&state, &user)?;
    let mut conn = super::db::conn(&state.conn).map_err(db_error)?;
    let job = transfer_store::get_job(&mut conn, branch_id, job_id)
        .map_err(db_error)?
        .ok_or_else(|| surface(SurfaceError::new(SurfaceCode::NotFound)))?;
    let changed = transfer_store::set_control(
        &mut conn,
        branch_id,
        job_id,
        &["running", "queued", "scheduled", "paused", "failed"],
        "cancelled",
        None,
    )
    .map_err(db_error)?;
    if !changed {
        return Err(conflict("the job cannot be cancelled in its current state"));
    }
    transfer_store::set_next_run(&mut conn, job_id, None).map_err(db_error)?;
    audit(
        &mut conn,
        &job,
        "job.cancelled",
        "ok",
        user.user_id,
        json!({}),
    );
    drop(conn);
    Ok(Json(super::routes_transfers::job_json(&load_job(
        &state, branch_id, job_id,
    )?)))
}

/// `POST .../:id/retry` — replay a dead-lettered run.
pub async fn retry(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let branch_id = caller_branch(&state, &user)?;
    let job = load_job(&state, branch_id, job_id)?;
    if !matches!(job.status.as_str(), "failed" | "partial" | "conflict") {
        return Err(conflict("only a failed or dead-letter job can be retried"));
    }
    {
        let mut conn = super::db::conn(&state.conn).map_err(db_error)?;
        let reset = diesel::sql_query(
            "UPDATE external_drive_transfers SET status = 'queued', attempts = 0,
                dead_letter = FALSE, next_run_at = NULL, paused_reason = NULL,
                updated_at = NOW()
             WHERE branch_id = $1 AND id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .bind::<diesel::sql_types::Uuid, _>(job_id)
        .execute(&mut conn)
        .map_err(|error| db_error(error.to_string()))?;
        if reset == 0 {
            return Err(surface(SurfaceError::new(SurfaceCode::NotFound)));
        }
        audit(
            &mut conn,
            &job,
            "job.retried",
            "ok",
            user.user_id,
            json!({}),
        );
    }
    transfer_control::replay(state.clone(), &job).map_err(|error| conflict(&error))?;
    Ok(Json(super::routes_transfers::job_json(&load_job(
        &state, branch_id, job_id,
    )?)))
}

/// `POST .../:id/schedule` — turn a finished job into a schedule template.
pub async fn schedule(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    Json(body): Json<ScheduleBody>,
) -> ApiResult<Json<Value>> {
    let branch_id = caller_branch(&state, &user)?;
    let job = load_job(&state, branch_id, job_id)?;
    if matches!(job.status.as_str(), "running" | "queued" | "paused") {
        return Err(conflict("wait for the job to finish before scheduling it"));
    }
    if job
        .params
        .as_object()
        .map(|object| object.is_empty())
        .unwrap_or(true)
    {
        return Err(conflict(
            "this job has no stored request parameters; start a new job to schedule it",
        ));
    }
    let parsed = Schedule::parse(&body.schedule).map_err(|error| conflict(&error))?;
    let next = parsed.next_after(Utc::now());
    if next.is_none() {
        return Err(conflict("schedule has no future firing"));
    }
    let mut conn = super::db::conn(&state.conn).map_err(db_error)?;
    diesel::sql_query(
        "UPDATE external_drive_transfers SET schedule = $3, next_run_at = $4,
            status = 'scheduled', updated_at = NOW()
         WHERE branch_id = $1 AND id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(job_id)
    .bind::<diesel::sql_types::Text, _>(body.schedule.trim())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(next)
    .execute(&mut conn)
    .map_err(|error| db_error(error.to_string()))?;
    audit(
        &mut conn,
        &job,
        "job.scheduled",
        "ok",
        user.user_id,
        json!({ "schedule": body.schedule.trim(), "next_run_at": next }),
    );
    drop(conn);
    Ok(Json(super::routes_transfers::job_json(&load_job(
        &state, branch_id, job_id,
    )?)))
}

/// `GET .../:id` for the alias router (the provider route owns the same shape).
pub async fn status(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let branch_id = caller_branch(&state, &user)?;
    Ok(Json(super::routes_transfers::job_json(&load_job(
        &state, branch_id, job_id,
    )?)))
}

use diesel::RunQueryDsl;
