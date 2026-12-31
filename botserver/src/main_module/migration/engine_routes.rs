//! Read operations for the administrator migration job console.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::{Extension, Json};
use botcore::shared::state::AppState;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::security::auth_api::types::AuthenticatedUser;

use super::{
    api_error, api_error_internal,
    engine::{Job, JobCounters, JobState, SourceKind},
    engine_store::MigrationStore,
    ApiError, TenantScope,
};

#[derive(Deserialize)]
pub(super) struct JobQuery {
    pub(super) bot_id: Option<Uuid>,
    pub(super) limit: Option<i64>,
    pub(super) offset: Option<i64>,
}

pub(super) fn scope(
    state: &Arc<AppState>,
    headers: &HeaderMap,
    user: &AuthenticatedUser,
    query: &JobQuery,
) -> Result<TenantScope, ApiError> {
    let denied = || {
        api_error(
            &botcore::i18n::locale_from_headers(headers),
            StatusCode::FORBIDDEN,
            "error-permission-denied",
        )
    };
    let db_admin = crate::security::user_role::resolve_user_role(&state.conn, user.user_id)
        == crate::security::user_role::ROLE_ADMIN;
    let is_admin = user.is_admin() || user.is_super_admin() || db_admin;
    if user.user_id.is_nil() || !is_admin {
        return Err(denied());
    }
    let resolved = TenantScope::resolve(state, headers, query.bot_id)?;
    if resolved.user_id != user.user_id
        || resolved.org_id.is_nil()
        || resolved.branch_id.is_nil()
    {
        return Err(denied());
    }
    // Migration is an administrator-only surface. The resolved bot already
    // proves tenant/scope authority through TenantScope::resolve; an admin's
    // login organization can be the platform org rather than the selected
    // bot's org, so that optional attribute must not reject a valid admin.
    Ok(resolved)
}

pub(super) async fn list(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<JobQuery>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let scope = scope(&state, &headers, &user, &query)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|err| api_error_internal("migration jobs pool", err))?;
    let jobs = MigrationStore::list_jobs(
        &mut conn,
        scope.org_id,
        scope.branch_id,
        query.limit.unwrap_or(50),
        query.offset.unwrap_or(0),
    )
    .map_err(|err| api_error_internal("list migration jobs", err))?;
    Ok(Json(json!({ "jobs": jobs })))
}

pub(super) async fn detail(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    Query(query): Query<JobQuery>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let scope = scope(&state, &headers, &user, &query)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|err| api_error_internal("migration detail pool", err))?;
    let job = MigrationStore::get_job(&mut conn, scope.org_id, scope.branch_id, job_id)
        .map_err(|err| api_error_internal("read migration job", err))?
        .ok_or_else(|| {
            api_error(
                &botcore::i18n::locale_from_headers(&headers),
                StatusCode::NOT_FOUND,
                "error-http-404",
            )
        })?;
    if let Some(worker) = &job.bundle_run {
        if worker.bot_id != scope.bot_id {
            return Err(super::bundle_worker::error(super::bundle_worker_store::WorkerError::Missing, &headers));
        }
        let progress = MigrationStore::resume_preview(&mut conn, scope.org_id, scope.branch_id, job_id, scope.bot_id)
            .map_err(|err| api_error_internal("read bundle worker progress", err))?
            .ok_or_else(|| super::bundle_worker::error(super::bundle_worker_store::WorkerError::Missing, &headers))?;
        let mut display = serde_json::to_value(&job)
            .map_err(|err| api_error_internal("bundle worker progress", err))?;
        display["surfaces"] = progress["surfaces"].clone();
        display["bundle_worker"] = json!(true);
        display["retryable"] = progress["retryable"].clone();
        display["retry_review"] = json!({
            "checkpoint_revision": progress["revision"],
            "plan_revision": progress["plan_revision"],
        });
        // The public job view never needs the internal worker claim.
        if let Some(object) = display.as_object_mut() {
            object.remove("bundle_run");
        }
        return Ok(Json(json!({ "job": display })));
    }
    Ok(Json(json!({ "job": job })))
}

/// Returns the durable ledger summary without exposing provider cursors or
/// advancing the job. Legacy rows have no reviewed pause baseline.
pub(super) async fn resume_preview(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    Query(query): Query<JobQuery>,
    headers: HeaderMap,
) -> Result<(HeaderMap, Json<Value>), ApiError> {
    let scope = scope(&state, &headers, &user, &query)?;
    let (mut projection, hash) = {
        let mut conn = state.conn.get()
            .map_err(|err| api_error_internal("migration resume preview pool", err))?;
        let projection = MigrationStore::resume_preview(
            &mut conn, scope.org_id, scope.branch_id, job_id, scope.bot_id,
        )
        .map_err(|err| api_error_internal("read migration resume preview", err))?
        .ok_or_else(|| super::bundle_worker::error(super::bundle_worker_store::WorkerError::Missing, &headers))?;
        let hash = if projection["can_continue"] == true {
            MigrationStore::get_job(&mut conn, scope.org_id, scope.branch_id, job_id)
                .map_err(|err| api_error_internal("read migration bundle revision", err))?
                .and_then(|job| job.bundle_run)
                .filter(|run| run.bot_id == scope.bot_id)
                .map(|run| run.bundle_sha256)
        } else {
            None
        };
        (projection, hash)
    };
    if projection["can_continue"] == true {
        let stored = super::drive_write::read_bundle(&state, &scope, &job_id.to_string()).await;
        let verified = hash.as_deref().is_some_and(|expected| {
            stored.as_ref().is_ok_and(|bytes| super::parse::sha256_of(bytes) == expected)
        });
        projection["can_continue"] = json!(verified);
        projection["plan_changed"] = json!(hash.is_some() && stored.is_ok() && !verified);
        if verified {
            // The ZIP is immutable. Newly discovered source work belongs to
            // a separate upload, never to the paused revision.
            projection["newly_discovered"] = json!(0);
        }
    }
    let mut response_headers = HeaderMap::new();
    response_headers.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("private, no-store"),
    );
    Ok((response_headers, Json(projection)))
}

pub(super) async fn report(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    Query(query): Query<JobQuery>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let scope = scope(&state, &headers, &user, &query)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|err| api_error_internal("migration report pool", err))?;
    let report = MigrationStore::get_report(&mut conn, scope.org_id, scope.branch_id, job_id)
        .map_err(|err| api_error_internal("read migration report", err))?
        .ok_or_else(|| {
            api_error(
                &botcore::i18n::locale_from_headers(&headers),
                StatusCode::NOT_FOUND,
                "error-http-404",
            )
        })?;
    Ok(Json(json!({ "report": report })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CreateDraft {
    source_kind: SourceKind,
}

/// Creates an inert job draft. Only a separate worker transition can start a copy.
pub(super) async fn create_draft(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<JobQuery>,
    headers: HeaderMap,
    Json(body): Json<CreateDraft>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let scope = scope(&state, &headers, &user, &query)?;
    let now = chrono::Utc::now();
    let job = Job {
        id: Uuid::new_v4(),
        org_id: scope.org_id,
        branch_id: scope.branch_id,
        source_kind: body.source_kind,
        target_org_id: scope.org_id,
        state: JobState::Draft,
        created_by: scope.user_id,
        created_at: now,
        updated_at: now,
        bundle_run: None,
        counters: JobCounters {
            discovered: 0,
            pending: 0,
            skipped: 0,
            done: 0,
            errors: 0,
            bytes: 0,
        },
    };
    let mut conn = state
        .conn
        .get()
        .map_err(|err| api_error_internal("migration draft pool", err))?;
    MigrationStore::create_job(&mut conn, &job)
        .map_err(|err| api_error_internal("create migration job draft", err))?;
    Ok((StatusCode::CREATED, Json(json!({ "job": job }))))
}

/// Start the durable job lifecycle. Discovery work is resumed by the worker
/// coordinator; this transition is persisted before it is scheduled.
pub(super) async fn start(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    Query(query): Query<JobQuery>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let scope = scope(&state, &headers, &user, &query)?;
    if super::bundle_worker::is_registered(&state, &scope, job_id)? {
        let job = super::bundle_worker::begin(state, scope, job_id, None, &headers).await?;
        return Ok(Json(json!({ "job": job })));
    }
    let mut conn = state
        .conn
        .get()
        .map_err(|err| api_error_internal("migration start pool", err))?;
    let job = MigrationStore::transition(
        &mut conn,
        scope.org_id,
        scope.branch_id,
        job_id,
        JobState::Discovering,
        chrono::Utc::now(),
    )
    .map_err(|err| {
        let status = if err == "migration job not found" {
            StatusCode::NOT_FOUND
        } else if err == "invalid migration job state transition"
            || err.starts_with("migration job changed")
        {
            StatusCode::CONFLICT
        } else {
            return api_error_internal("start migration job", err);
        };
        api_error(
            &botcore::i18n::locale_from_headers(&headers),
            status,
            if status == StatusCode::NOT_FOUND {
                "error-http-404"
            } else {
                "error-http-409"
            },
        )
    })?;
    Ok(Json(json!({ "job": job })))
}


pub(super) async fn pause(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    Query(query): Query<JobQuery>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let scope = scope(&state, &headers, &user, &query)?;
    let job = super::bundle_worker::request_pause(&state, &scope, job_id, &headers)?;
    Ok(Json(json!({ "job": job })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ResumeRevision {
    checkpoint_revision: Uuid,
    plan_revision: Uuid,
}

pub(super) async fn resume(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    Query(query): Query<JobQuery>,
    headers: HeaderMap,
    Json(reviewed): Json<ResumeRevision>,
) -> Result<Json<Value>, ApiError> {
    let scope = scope(&state, &headers, &user, &query)?;
    let revision = (reviewed.checkpoint_revision, reviewed.plan_revision);
    let job = super::bundle_worker::begin(state, scope, job_id, Some(revision), &headers).await?;
    Ok(Json(json!({ "job": job })))
}


#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RetryScope {
    surfaces: Option<Vec<String>>,
    error_classes: Option<Vec<String>>,
    reviewed: Option<ResumeRevision>,
}

pub(super) async fn retry(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    Query(query): Query<JobQuery>,
    headers: HeaderMap,
    Json(body): Json<RetryScope>,
) -> Result<Json<Value>, ApiError> {
    use super::bundle_worker_store as journal;
    let scope = scope(&state, &headers, &user, &query)?;
    if body.error_classes.as_ref().is_some_and(|classes|
        classes.len() != 1 || classes[0] != "store-failed")
    {
        return Err(super::bundle_worker::error(journal::WorkerError::Conflict, &headers));
    }
    let Some(reviewed) = body.reviewed else {
        return Err(super::bundle_worker::error(journal::WorkerError::Conflict, &headers));
    };
    let revision = (reviewed.checkpoint_revision, reviewed.plan_revision);
    let surfaces = body.surfaces.unwrap_or_else(|| vec!["conversation".into(), "memory".into()]);
    if surfaces.is_empty() || surfaces.len() > 2 ||
        surfaces.iter().any(|surface| !matches!(surface.as_str(), "conversation" | "memory"))
    {
        return Err(super::bundle_worker::error(journal::WorkerError::Conflict, &headers));
    }
    let mut conn = state.conn.get().map_err(|e| api_error_internal("migration retry pool", e))?;
    let count = journal::update(&mut conn, &scope, job_id, |conn, job| {
        journal::stage_retry(conn, job, &surfaces, revision)
    }).map_err(|e| super::bundle_worker::error(e, &headers))?;
    Ok(Json(json!({ "queued_for_review": count })))
}
