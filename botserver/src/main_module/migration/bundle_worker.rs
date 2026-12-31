//! Checkpointed execution for the existing immutable ZIP importer.

use std::{collections::HashMap, sync::Arc};

use axum::http::{HeaderMap, StatusCode};
use botcore::shared::state::AppState;
use chrono::Utc;
use uuid::Uuid;

use super::{
    ApiError, api_error, api_error_internal, apply, drive_write, parse, plan,
    bundle::ItemStatus,
    bundle_worker_store::{self as journal, WorkerError},
    engine::{BundleRun, Job, JobCounters, JobState, SourceKind},
    scope::TenantScope,
};

pub(super) fn is_registered(
    state: &AppState, scope: &TenantScope, id: Uuid,
) -> Result<bool, ApiError> {
    let mut conn = state.conn.get().map_err(|e| api_error_internal("migration job pool", e))?;
    super::engine_store::MigrationStore::get_job(&mut conn, scope.org_id, scope.branch_id, id)
        .map(|job| job.is_some_and(|job| job.bundle_run.is_some()))
        .map_err(|e| api_error_internal("migration job lookup", e))
}

pub(super) fn register(
    state: &AppState, scope: &TenantScope, id: Uuid, plan: &plan::DryRunPlan,
) -> Result<(), ApiError> {
    let now = Utc::now();
    let job = Job {
        id, org_id: scope.org_id, branch_id: scope.branch_id,
        target_org_id: scope.org_id, source_kind: SourceKind::GbReference,
        state: JobState::Draft, created_by: scope.user_id, created_at: now, updated_at: now,
        counters: JobCounters {
            discovered: plan.totals.total, pending: plan.totals.new,
            skipped: plan.totals.duplicate, errors: plan.totals.rejected, done: 0, bytes: 0,
        },
        bundle_run: Some(BundleRun {
            bot_id: scope.bot_id,
            bundle_sha256: plan.bundle_sha256.clone(),
            plan_revision: Uuid::new_v4(),
            checkpoint_revision: Uuid::new_v4(),
            generation: Uuid::nil(),
            in_flight: None,
        }),
    };
    let mut conn = state.conn.get().map_err(|e| api_error_internal("migration job pool", e))?;
    journal::create(&mut conn, &job, plan).map_err(|e| error(e, &HeaderMap::new()))?;
    Ok(())
}

pub(super) fn error(value: WorkerError, headers: &HeaderMap) -> ApiError {
    let locale = botcore::i18n::locale_from_headers(headers);
    match value {
        WorkerError::Missing => api_error(&locale, StatusCode::NOT_FOUND, "error-http-404"),
        WorkerError::Conflict => api_error(&locale, StatusCode::CONFLICT, "error-http-409"),
        WorkerError::Database(e) => api_error_internal("migration worker database", e),
        WorkerError::Json(e) => api_error_internal("migration worker journal", e),
    }
}

pub(super) fn request_pause(
    state: &AppState, scope: &TenantScope, id: Uuid, headers: &HeaderMap,
) -> Result<Job, ApiError> {
    let mut conn = state.conn.get().map_err(|e| api_error_internal("migration pause pool", e))?;
    journal::update(&mut conn, scope, id, |_, job| {
        if job.state == JobState::Seeding {
            let run = job.bundle_run.as_mut().ok_or(WorkerError::Conflict)?;
            job.state = if run.in_flight.is_some() {
                JobState::PauseRequested
            } else {
                run.checkpoint_revision = Uuid::new_v4();
                JobState::Paused
            };
        } else if !matches!(job.state, JobState::PauseRequested | JobState::Paused) {
            return Err(WorkerError::Conflict);
        }
        Ok(job.clone())
    }).map_err(|e| error(e, headers))
}

pub(super) async fn begin(
    state: Arc<AppState>, scope: TenantScope, id: Uuid,
    reviewed: Option<(Uuid, Uuid)>, headers: &HeaderMap,
) -> Result<Job, ApiError> {
    let expected = {
        let mut conn = state.conn.get().map_err(|e| api_error_internal("migration worker pool", e))?;
        super::engine_store::MigrationStore::get_job(&mut conn, scope.org_id, scope.branch_id, id)
            .map_err(|e| api_error_internal("migration worker scope", e))?
            .and_then(|job| job.bundle_run)
            .filter(|run| run.bot_id == scope.bot_id)
            .ok_or_else(|| error(WorkerError::Missing, headers))?
    };
    let bytes = drive_write::read_bundle(&state, &scope, &id.to_string()).await
        .map_err(|e| api_error_internal("migration worker bundle", e))?;
    let parsed = parse::parse_bundle(&bytes)
        .map_err(|_| error(WorkerError::Conflict, headers))?;
    if expected.bundle_sha256 != parsed.bundle_sha256 {
        return Err(error(WorkerError::Conflict, headers));
    }
    let current = plan::plan_bundle(&parsed, &scope, &state)?;
    let generation = Uuid::new_v4();
    let job = {
        let mut conn = state.conn.get().map_err(|e| api_error_internal("migration worker pool", e))?;
        journal::update(&mut conn, &scope, id, |_, job| {
            let run = job.bundle_run.as_mut().ok_or(WorkerError::Conflict)?;
            let allowed = match reviewed {
                None => job.state == JobState::Draft,
                Some(revision) => job.state == JobState::Paused
                    && revision == (run.checkpoint_revision, run.plan_revision),
            };
            if !allowed || run.in_flight.is_some() || run.plan_revision != expected.plan_revision {
                return Err(WorkerError::Conflict);
            }
            run.generation = generation;
            job.state = JobState::Seeding;
            Ok(job.clone())
        }).map_err(|e| error(e, headers))?
    };
    tokio::spawn(async move {
        if run(&state, &scope, id, generation, &parsed, &bytes, current).await.is_err() {
            // A failed journal write leaves its durable claim intact. Do not
            // replay a write whose outcome may have reached the destination.
            log::warn!("Migration worker stopped with an unresolved execution error");
            if let Ok(mut conn) = state.conn.get() {
                let _ = journal::update(&mut conn, &scope, id, |_, job| {
                    let run = job.bundle_run.as_ref().ok_or(WorkerError::Conflict)?;
                    if run.generation == generation
                        && matches!(job.state, JobState::Seeding | JobState::PauseRequested)
                    {
                        job.state = JobState::Failed;
                    }
                    Ok(())
                });
            }
        }
    });
    Ok(job)
}

enum Claim { Continue, Skip, Stop }

async fn run(
    state: &Arc<AppState>, scope: &TenantScope, id: Uuid, generation: Uuid,
    parsed: &parse::ParsedBundle, bytes: &[u8], current: plan::DryRunPlan,
) -> Result<(), WorkerError> {
    let items: HashMap<_, _> = current.items.into_iter()
        .map(|item| (item.source_key.clone(), item)).collect();
    let sample_job = id == super::fixture::sample_job_id(scope);
    for work in apply::bundle_work(parsed) {
        let key = work.key();
        let item = items.get(&key).ok_or(WorkerError::Conflict)?;
        // Give the operator a pause window in the tiny training job. No lock or
        // database connection is held, and real imports run at their normal rate.
        if sample_job && item.status == ItemStatus::New {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
        let claim = {
            let mut conn = state.conn.get().map_err(|_| WorkerError::Conflict)?;
            journal::update(&mut conn, scope, id, |conn, job| {
                let run = job.bundle_run.as_mut().ok_or(WorkerError::Conflict)?;
                if run.generation != generation || job.state != JobState::Seeding {
                    return Ok(Claim::Stop);
                }
                if run.in_flight.is_some() {
                    return Err(WorkerError::Conflict);
                }
                if !journal::has_pending(conn, id, item)? {
                    return Ok(Claim::Skip);
                }
                run.in_flight = Some(item.fingerprint.clone());
                Ok(Claim::Continue)
            })?
        };
        match claim {
            Claim::Stop => return Ok(()),
            Claim::Skip => continue,
            Claim::Continue => {}
        }
        let (status, result) = match item.status {
            ItemStatus::New => match apply::write_work_checkpointed(state, scope, parsed, bytes, &key, &work).await {
                Ok(target) => ("done", serde_json::json!({"target":target})),
                Err(reason) => ("error", serde_json::json!({"reason":reason})),
            },
            ItemStatus::Duplicate => ("skipped", serde_json::json!({"reason":"already-present"})),
            _ => ("error", serde_json::json!({"reason":item.reason_code})),
        };
        let mut conn = state.conn.get().map_err(|_| WorkerError::Conflict)?;
        journal::update(&mut conn, scope, id, |conn, job| {
            let run = job.bundle_run.as_ref().ok_or(WorkerError::Conflict)?;
            if run.generation != generation || run.in_flight.as_deref() != Some(item.fingerprint.as_str()) {
                return Err(WorkerError::Conflict);
            }
            journal::finish(conn, job, item, status, result)
        })?;
    }
    let mut conn = state.conn.get().map_err(|_| WorkerError::Conflict)?;
    journal::update(&mut conn, scope, id, |_, job| {
        let run = job.bundle_run.as_ref().ok_or(WorkerError::Conflict)?;
        if run.generation == generation && job.state == JobState::Seeding {
            job.state = if job.counters.pending == 0 { JobState::Done } else { JobState::Failed };
        }
        Ok(())
    })
}
