//! Run endpoints for the translation workspace (#3096): execute, status, cancel
//! and the finished result.
//!
//! A job is started by `handlers::jobs::create_draft` (queued) and executed
//! here, so the lifecycle is explicit: `queued -> running -> done`, or
//! `failed`/`cancelled`, both of which carry a typed reason. A cancel that
//! lands while the model is answering wins — the run stops before it writes
//! anything back — and a request for a job that already finished is answered
//! with the job it is, never with a second run.

use axum::extract::{Path, State};
use axum::response::Json;
use axum::Extension;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;

use super::{
    budget_exhausted, conflict, internal, model_failed, not_found, owner_key, provider_unavailable,
    unauthorized, ApiError,
};
use crate::main_module::translation::budget;
use crate::main_module::translation::engine;
use crate::main_module::translation::glossary;
use crate::main_module::translation::job;
use crate::main_module::translation::store;
use crate::main_module::translation::store_glossary;
use crate::main_module::translation::store_job;
use crate::main_module::translation::store_spend;
use crate::main_module::translation::types::run_state;
use crate::security::auth::AuthenticatedUser;

/// One translation run.
#[derive(Debug, Deserialize)]
pub struct TranslateBody {
    #[serde(default)]
    pub overrides: Vec<glossary::GlossaryTerm>,
    #[serde(default)]
    pub session_id: Option<Uuid>,
    #[serde(default)]
    pub max_cost_micro: Option<i64>,
}

/// `POST /api/translation/jobs/:job_id/translate` — execute a queued job,
/// charging the run against the caller's budget.
pub async fn translate_draft(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<String>,
    Json(body): Json<TranslateBody>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation run: pool"))?;
    let run = store_job::load_run(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation run: job read"))?
        .ok_or_else(not_found)?;
    if run.state.as_str() == run_state::DONE {
        return finished(&mut conn, &owner, &job_id);
    }
    if job::is_terminal(&run.state) {
        return Err(conflict(
            job::conflict_code(&run.state),
            &run.state,
            "This translation job has already finished",
        ));
    }
    if !job::can_transition(&run.state, run_state::RUNNING) {
        return Err(conflict(
            job::conflict_code(&run.state),
            &run.state,
            "This translation job can no longer run",
        ));
    }
    let moved = store_job::mark_running(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation run: mark running"))?;
    if !moved {
        // Another request moved the row between the read and the update. Its
        // state decides what this request may answer.
        let current = store_job::load_run(&mut conn, &owner, &job_id)
            .map_err(|error| internal(error, "translation run: state read"))?
            .ok_or_else(not_found)?;
        if current.state.as_str() == run_state::DONE {
            return finished(&mut conn, &owner, &job_id);
        }
        return Err(conflict(
            job::conflict_code(&current.state),
            &current.state,
            "This translation job can no longer run",
        ));
    }
    let draft = store::load_draft(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation run: draft read"))?
        .ok_or_else(not_found)?;
    let pending = store::load_pending(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation run: segments"))?;
    if pending.is_empty() {
        store_job::mark_done(&mut conn, &owner, &job_id)
            .map_err(|error| internal(error, "translation run: mark done"))?;
        return finished(&mut conn, &owner, &job_id);
    }
    let terms =
        store_glossary::load_job_terms(&mut conn, &owner, &draft.glossary_ids, &body.overrides)
            .map_err(|error| internal(error, "translation run: glossary"))?;
    let plan = engine::Plan {
        job_id: draft.id.clone(),
        owner_id: owner.clone(),
        bot_id: Uuid::parse_str(&draft.bot_id).unwrap_or_else(|_| Uuid::nil()),
        user_id: user.user_id,
        session_id: body.session_id.unwrap_or_else(Uuid::nil),
        source_language: draft.source_language.clone(),
        target_language: draft.target_language.clone(),
        strategy: draft.strategy,
        terms,
    };
    let pricing = budget::Pricing::from_env();
    let cap = budget::cap_for(body.max_cost_micro.unwrap_or(0), budget::cap_from_env());
    let mut ledger = budget::CostLedger::new(cap);
    let report = match engine::translate(&state, &plan, &pending, &mut ledger, &pricing).await {
        Ok(report) => report,
        Err(error) => {
            let reason = job::reason_from_engine(&error);
            store_job::mark_failed(
                &mut conn,
                &owner,
                &job_id,
                reason,
                job::failure_message(reason),
            )
            .map_err(|error| internal(error, "translation run: mark failed"))?;
            return Err(run_error(error));
        }
    };
    // A cancel that arrived while the model was answering is the caller's last
    // word: the run stops and the text it produced is not written back.
    if let Some(current) = store_job::load_state(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation run: cancel check"))?
    {
        if current.as_str() == run_state::CANCELLED {
            return Err(conflict(
                "translation_cancelled",
                &current,
                "The translation was cancelled before it finished",
            ));
        }
    }
    let mut applied: Vec<String> = Vec::new();
    let mut misses: Vec<String> = Vec::new();
    for segment in &report.segments {
        store::save_translation(&mut conn, &job_id, segment)
            .map_err(|error| internal(error, "translation run: save"))?;
        for term in &segment.glossary_hits {
            if !applied.contains(term) {
                applied.push(term.clone());
            }
        }
        for term in &segment.glossary_misses {
            if !misses.contains(term) {
                misses.push(term.clone());
            }
        }
    }
    store::add_job_cost(&mut conn, &job_id, report.cost_micro)
        .map_err(|error| internal(error, "translation run: cost"))?;
    store_spend::charge_spend(&mut conn, &owner, report.cost_micro)
        .map_err(|error| internal(error, "translation run: budget"))?;
    store_job::mark_done(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation run: mark done"))?;
    let mut draft = store::load_draft(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation run: read back"))?
        .ok_or_else(not_found)?;
    store::annotate_draft(&mut conn, &owner, &mut draft, &[]);
    let job_run = store_job::load_run(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation run: job read back"))?
        .ok_or_else(not_found)?;
    Ok(Json(json!({
        "draft": draft,
        "job": job_run,
        "cost_micro": report.cost_micro,
        "latency_ms": report.latency_ms,
        "glossary_applied": applied,
        "glossary_misses": misses,
        "translated": report.segments.len(),
    })))
}

/// `GET /api/translation/jobs/:job_id/status` — the state a client polls.
pub async fn status(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation status: pool"))?;
    let run = store_job::load_run(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation status: job read"))?
        .ok_or_else(not_found)?;
    Ok(Json(json!({ "job": run, "states": run_state::ALL })))
}

/// `POST /api/translation/jobs/:job_id/cancel` — stop a queued or running job.
/// Cancelling an already cancelled job is answered with it, so a retried cancel
/// is harmless; every other finished state is a conflict.
pub async fn cancel(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation cancel: pool"))?;
    let run = store_job::load_run(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation cancel: job read"))?
        .ok_or_else(not_found)?;
    if run.state.as_str() == run_state::CANCELLED {
        return Ok(Json(json!({
            "job": run,
            "cancelled": true,
            "idempotent": true,
        })));
    }
    if !job::can_transition(&run.state, run_state::CANCELLED) {
        return Err(conflict(
            job::conflict_code(&run.state),
            &run.state,
            "This translation job has already finished",
        ));
    }
    store_job::mark_cancelled(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation cancel"))?;
    let job_run = store_job::load_run(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation cancel: read back"))?
        .ok_or_else(not_found)?;
    Ok(Json(json!({ "job": job_run, "cancelled": true })))
}

/// `GET /api/translation/jobs/:job_id/result` — the finished run: every segment
/// with its source and its target, plus the glossary terms it honoured.
pub async fn result(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let owner = owner_key(&user).ok_or_else(unauthorized)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| internal(error, "translation result: pool"))?;
    let run = store_job::load_run(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation result: job read"))?
        .ok_or_else(not_found)?;
    if run.state.as_str() != run_state::DONE {
        return Err(conflict(
            "translation_not_ready",
            &run.state,
            "This translation job has no result yet",
        ));
    }
    let mut segments = store::load_segments(&mut conn, &job_id)
        .map_err(|error| internal(error, "translation result: segments"))?;
    let owned = store::load_draft(&mut conn, &owner, &job_id)
        .map_err(|error| internal(error, "translation result: draft read"))?
        .ok_or_else(not_found)?;
    store::annotate_segments(
        &mut conn,
        &owner,
        &owned.glossary_ids,
        &mut segments,
        &[],
    );
    let applied = run.glossary_applied.clone();
    Ok(Json(json!({
        "job": run,
        "segments": segments,
        "glossary_applied": applied,
    })))
}

/// Answers with a job that already finished, instead of running it twice.
fn finished(
    conn: &mut diesel::PgConnection,
    owner: &str,
    job_id: &str,
) -> Result<Json<Value>, ApiError> {
    let mut draft = store::load_draft(conn, owner, job_id)
        .map_err(|error| internal(error, "translation run: read back"))?
        .ok_or_else(not_found)?;
    store::annotate_draft(conn, owner, &mut draft, &[]);
    let run = store_job::load_run(conn, owner, job_id)
        .map_err(|error| internal(error, "translation run: job read back"))?
        .ok_or_else(not_found)?;
    let applied = run.glossary_applied.clone();
    Ok(Json(json!({
        "draft": draft,
        "job": run,
        "cost_micro": 0,
        "latency_ms": 0,
        "glossary_applied": applied,
        "glossary_misses": [],
        "translated": 0,
        "idempotent": true,
    })))
}

/// Maps an engine failure to the response the client receives.
fn run_error(error: engine::EngineError) -> ApiError {
    match error {
        engine::EngineError::NoProvider => provider_unavailable(),
        engine::EngineError::Model => model_failed(),
        engine::EngineError::Budget {
            cap_micro,
            spent_micro,
        } => budget_exhausted(cap_micro, spent_micro),
    }
}
