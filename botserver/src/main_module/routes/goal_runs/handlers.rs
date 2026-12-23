use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use botanalytics::goals as run_policy;
use botanalytics::goals::RunMode;
use botanalytics::goals::{RunSlot, SlotReport};
use botcore::shared::state::AppState;
use diesel::prelude::*;
use serde_json::{json, Value};

use super::advance::{load_run, run_slot};
use super::authz::{authorize_objective, authorize_run, load_key_result_scope, record_allows};
use super::create_rules::{
    bind_program_hash, demo_instruction, demo_step, ensure_no_active_run, goal_bot_id,
    key_result_has_source,
};
use super::runner::spawn_goal_runner;
use super::schedule;
use super::types::{
    api_error, api_error_db, run_json, user_from_headers, ApiError, CreateBody, ResumeRow, RunRow,
};

/// Creates a run. A real run needs a program or a metric source (#3216);
/// without one the request is refused instead of fabricating progress.
pub(super) async fn create(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<CreateBody>,
) -> Result<Json<Value>, ApiError> {
    let user = user_from_headers(&headers)?;
    let locale = botcore::i18n::locale_from_headers(&headers);
    let demo = body.demo.unwrap_or(false);
    if demo && !run_policy::demo_enabled() {
        return Err(api_error(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-goal-run-demo-disabled",
        ));
    }
    let interval = run_policy::clamp_interval(body.interval_seconds.unwrap_or(60));
    let timeout = run_policy::clamp_timeout(
        body.timeout_seconds
            .unwrap_or(run_policy::DEFAULT_TIMEOUT_SECS),
    );
    let auto_check_in = body.auto_check_in.unwrap_or(false);
    let max_failures = run_policy::clamp_max_failures(
        body.max_failures
            .unwrap_or(run_policy::DEFAULT_MAX_FAILURES),
    );
    let mode = if demo { RunMode::Demo } else { RunMode::Real };
    // A cron schedule and a demo run are mutually exclusive: only real work can
    // be scheduled, and a cron run must be validated before it is stored.
    let schedule = schedule::resolve_schedule(
        &locale,
        body.schedule_mode.as_deref(),
        body.cron.as_deref(),
        body.cron_tz.as_deref(),
        demo,
    )?;
    let cadence = schedule
        .cadence(interval)
        .map_err(|error| schedule::cron_refusal(&locale, error))?;

    let program_ref = match body.program_ref.as_deref() {
        Some(raw) => Some(run_policy::parse_program_ref(raw).map_err(|_| {
            api_error(
                &locale,
                StatusCode::BAD_REQUEST,
                "error-goal-run-program-invalid",
            )
        })?),
        None => None,
    };
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    // #3632 — a run may only target an objective the caller owns or shares a
    // tenant with; a foreign objective answers the same 404 as a missing one.
    let caller = authorize_objective(&mut conn, &headers, body.objective_id, &locale)?;
    if let Some(key_result) = body.key_result_id {
        let scope = load_key_result_scope(&mut conn, key_result)
            .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
        // The key result must exist, belong to the posted objective and be in
        // the caller's tenant: all three failures look like the same choice.
        let allowed = scope.is_some_and(|(objective_id, record)| {
            objective_id == body.objective_id && record_allows(record, caller)
        });
        if !allowed {
            return Err(api_error(
                &locale,
                StatusCode::BAD_REQUEST,
                "error-goal-run-key-result-required",
            ));
        }
        // #3225: one active run per key result (409 before the DB index does).
        ensure_no_active_run(&mut conn, Some(key_result), &locale)?;
    }
    if mode == RunMode::Real && program_ref.is_none() {
        let key_result = body.key_result_id.ok_or_else(|| {
            api_error(
                &locale,
                StatusCode::BAD_REQUEST,
                "error-goal-run-key-result-required",
            )
        })?;
        if !key_result_has_source(&mut conn, key_result, &locale)? {
            return Err(api_error(
                &locale,
                StatusCode::BAD_REQUEST,
                "error-goal-run-program-required",
            ));
        }
    }
    if auto_check_in && body.key_result_id.is_none() {
        return Err(api_error(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-goal-run-key-result-required",
        ));
    }

    // #3229 — a run over a repository program stores the fingerprint of the
    // committed source at creation time. The executor compares it with the
    // materialized `.bas`; a run without it fails closed as `program_stale`.
    let program_content_hash = match program_ref.as_ref() {
        Some(program) => {
            let bot_id = goal_bot_id(&mut conn, body.objective_id, body.key_result_id, &locale)?;
            Some(
                bind_program_hash(&state, bot_id, &program.name)
                    .await
                    .map_err(|key| api_error(&locale, StatusCode::BAD_REQUEST, key))?,
            )
        }
        None => None,
    };

    // Demo mode keeps the retired fixed step; a real run's step is unused.
    let step = demo_step(&mut conn, &body);
    let stored_cron = schedule.cron.clone();
    let stored_tz = schedule.cron_tz.clone();
    let run = diesel::sql_query(
        "INSERT INTO goal_runs \
            (objective_id, key_result_id, user_id, step_value, interval_seconds, \
             timeout_seconds, mode, program_ref, program_content_hash, auto_check_in, \
             instruction, next_checkpoint_at, \
             schedule_mode, cron, cron_tz, max_failures) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, \
                 NOW() + ($5 * INTERVAL '1 second'), $12, $13, $14, $15) \
         RETURNING id::text AS id, status, mode, key_result_id, program_ref, auto_check_in, checkpoints, \
                   interval_seconds, timeout_seconds, \
                   step_value::double precision AS step_value, \
                   last_value::double precision AS last_value, \
                   (SELECT k.start_value::double precision FROM okr_key_results k WHERE k.id = $2) AS start_value, \
                   (SELECT k.target_value::double precision FROM okr_key_results k WHERE k.id = $2) AS target_value, \
                   (SELECT k.scoring_type FROM okr_key_results k WHERE k.id = $2) AS scoring_type, \
                   reason, last_output, last_slot, last_run_at, next_checkpoint_at, \
                   NULL::text AS owner_name, \
                   schedule_mode, cron, cron_tz, failure_count, max_failures",
    )
    .bind::<diesel::sql_types::Uuid, _>(body.objective_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(body.key_result_id)
    .bind::<diesel::sql_types::Uuid, _>(user)
    .bind::<diesel::sql_types::Double, _>(step)
    .bind::<diesel::sql_types::Integer, _>(interval as i32)
    .bind::<diesel::sql_types::Integer, _>(timeout as i32)
    .bind::<diesel::sql_types::Text, _>(mode.as_str())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
        program_ref
            .as_ref()
            .map(|program| format!("tool:{}", program.name)),
    )
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(program_content_hash)
    .bind::<diesel::sql_types::Bool, _>(auto_check_in)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(demo_instruction(&body, demo))
    .bind::<diesel::sql_types::Text, _>(schedule.mode.as_str())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(stored_cron)
    .bind::<diesel::sql_types::Text, _>(stored_tz)
    .bind::<diesel::sql_types::Integer, _>(i32::try_from(max_failures).unwrap_or(i32::MAX))
    .get_result::<RunRow>(&mut conn)
    .map_err(|error| {
        if schedule::is_unique_violation(&error) {
            // The partial unique index caught a race the read above missed.
            api_error(
                &locale,
                StatusCode::CONFLICT,
                "error-goal-run-already-active",
            )
        } else {
            api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error)
        }
    })?;
    let run_id = run.id.clone();
    let run = match load_run(&mut conn, &run_id) {
        Ok(loaded) => loaded,
        Err(error) => {
            log::warn!("goal run reload after create failed: {error}");
            run
        }
    };

    spawn_goal_runner(
        &state,
        run.id.clone(),
        cadence,
        demo_instruction(&body, demo),
        run_policy::MAX_CHECKPOINTS,
    );
    Ok(Json(json!({ "run": run_json(&run) })))
}

/// POST /api/goals/runs/:id/pause — the background task exits at its next
/// checkpoint (the engine refuses a non-running run).
pub(super) async fn pause(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    // #3632 — only the run's owner/tenant may pause it; a foreign id is a 404.
    authorize_run(&mut conn, &headers, &id, &locale)?;
    let updated = diesel::sql_query(
        "UPDATE goal_runs SET status = 'paused', reason = 'paused', updated_at = NOW() \
         WHERE id = $1::uuid AND status = 'running'",
    )
    .bind::<diesel::sql_types::Text, _>(&id)
    .execute(&mut conn)
    .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    if updated == 0 {
        return Err(api_error(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-goal-run-not-running",
        ));
    }
    let run = load_run(&mut conn, &id)
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    Ok(Json(json!({ "run": run_json(&run) })))
}

/// POST /api/goals/runs/:id/resume — restarts a paused run only when it still
/// has real work (or the demo flag is on). A retired simulation stays paused.
/// A `failed` run may be resumed too: the retry keeps its failure streak until
/// a checkpoint succeeds (#3225), while resuming a paused run grants a fresh
/// budget.
pub(super) async fn resume(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    // #3632 — resuming re-executes the program, so the tenant check runs before
    // the status is read (a foreign run answers 404, never "not paused").
    authorize_run(&mut conn, &headers, &id, &locale)?;
    // Read first, decide, then flip the status: a retired simulation must not
    // be started for a single tick just to be paused again.
    let paused = diesel::sql_query(
        "SELECT interval_seconds, checkpoints, instruction, mode, program_ref, \
                schedule_mode, cron, cron_tz, key_result_id \
           FROM goal_runs WHERE id = $1::uuid AND status IN ('paused', 'failed')",
    )
    .bind::<diesel::sql_types::Text, _>(&id)
    .get_result::<ResumeRow>(&mut conn)
    .map_err(|_| {
        api_error(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-goal-run-not-paused",
        )
    })?;
    // Keep resume consistent with the background loader: persisted mode is
    // schema data, not an arbitrary request label.  Refuse corrupt/newer
    // values before deciding whether real work or demo work is allowed.
    let mode = RunMode::parse_label(&paused.mode).ok_or_else(|| {
        log::warn!(
            "goal run {id} has unsupported persisted mode {:?}",
            paused.mode
        );
        api_error(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-goal-run-advance-refused",
        )
    })?;
    drop(conn);
    let real_work = mode == RunMode::Real
        && (paused.program_ref.is_some() || run_has_source(&state, &id).await);
    let demo_ok = mode == RunMode::Demo && run_policy::demo_enabled();
    if !real_work && !demo_ok {
        let message = if mode == RunMode::Demo {
            "error-goal-run-demo-disabled"
        } else {
            "error-goal-run-program-required"
        };
        return Err(api_error(&locale, StatusCode::BAD_REQUEST, message));
    }
    let interval =
        run_policy::clamp_interval(u64::try_from(paused.interval_seconds.max(0)).unwrap_or(60));
    let cadence = schedule::resume_cadence(
        &locale,
        &paused.schedule_mode,
        interval,
        paused.cron.as_deref(),
        &paused.cron_tz,
    )?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    // #3225: the key result may have acquired another active run while this
    // one was not running; resuming would give it two writers.
    ensure_no_active_run(&mut conn, paused.key_result_id, &locale)?;
    let resumed = diesel::sql_query(
        // A retry of a failed run keeps its streak; a paused run starts a new
        // budget (the pause was a human decision).
        "UPDATE goal_runs \
         SET status = 'running', reason = NULL, updated_at = NOW(), \
             failure_count = CASE WHEN status = 'failed' THEN failure_count ELSE 0 END, \
             next_checkpoint_at = NOW() + (interval_seconds * INTERVAL '1 second') \
         WHERE id = $1::uuid AND status IN ('paused', 'failed')",
    )
    .bind::<diesel::sql_types::Text, _>(&id)
    .execute(&mut conn)
    .map_err(|error| {
        if schedule::is_unique_violation(&error) {
            api_error(
                &locale,
                StatusCode::CONFLICT,
                "error-goal-run-already-active",
            )
        } else {
            api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error)
        }
    })?;
    if resumed == 0 {
        return Err(api_error(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-goal-run-not-paused",
        ));
    }
    let done = u32::try_from(paused.checkpoints.max(0)).unwrap_or(run_policy::MAX_CHECKPOINTS);
    let budget = run_policy::MAX_CHECKPOINTS.saturating_sub(done);
    if budget > 0 {
        spawn_goal_runner(&state, id.clone(), cadence, paused.instruction, budget);
    }
    let run = load_run(&mut conn, &id)
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    Ok(Json(json!({ "run": run_json(&run) })))
}

async fn run_has_source(state: &Arc<AppState>, run_id: &str) -> bool {
    let store = super::store::PgRunStore::new(state.conn.clone());
    let loaded: Option<RunSlot> =
        match botanalytics::goals::RunStore::load_run(&store, run_id).await {
            Ok(run) => run,
            Err(error) => {
                log::warn!("goal run resume lookup failed: {error}");
                None
            }
        };
    loaded.map(|run| run.has_metric_source).unwrap_or(false)
}

/// POST /api/goals/runs/:id/tick — one checkpoint now, through the same engine
/// the background runner uses.
pub(super) async fn tick_now(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    // #3632 — force a checkpoint only after proving the caller owns the run.
    {
        let mut conn = state
            .conn
            .get()
            .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
        authorize_run(&mut conn, &headers, &id, &locale)?;
    }
    let report = run_slot(&state, &id).await.map_err(|error| {
        log::warn!("goal run tick refused: {error}");
        api_error(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-goal-run-advance-refused",
        )
    })?;
    let report_name = match &report {
        SlotReport::Skipped { .. } => "skipped",
        SlotReport::Recorded(_) => "recorded",
        SlotReport::Failed(_) => "failed",
    };
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    let run = load_run(&mut conn, &id).map_err(|error| {
        log::warn!("goal run reload failed: {error}");
        api_error(&locale, StatusCode::NOT_FOUND, "error-goal-run-not-found")
    })?;
    Ok(Json(
        json!({ "run": run_json(&run), "report": report_name }),
    ))
}

pub(super) async fn stop(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    authorize_run(&mut conn, &headers, &id, &locale)?;
    diesel::sql_query(
        "UPDATE goal_runs SET status = 'stopped', reason = 'stopped', updated_at = NOW() \
         WHERE id = $1::uuid AND status IN ('running', 'paused')",
    )
    .bind::<diesel::sql_types::Text, _>(id)
    .execute(&mut conn)
    .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    Ok(Json(json!({ "stopped": true })))
}

pub(super) async fn status(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    authorize_run(&mut conn, &headers, &id, &locale)?;
    let run = load_run(&mut conn, &id)
        .map_err(|_| api_error(&locale, StatusCode::NOT_FOUND, "error-goal-run-not-found"))?;
    Ok(Json(json!({ "run": run_json(&run) })))
}
