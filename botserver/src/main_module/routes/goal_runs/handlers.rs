use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use botanalytics::goals as run_policy;
use botanalytics::goals::RunMode;
use botanalytics::goals::{RunSlot, SlotReport};
use botcore::shared::state::AppState;
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::advance::{load_run, run_slot};
use super::runner::spawn_goal_runner;
use super::types::{
    api_error, api_error_db, run_json, user_from_headers, ApiError, CreateBody, KrValues,
    ResumeRow, RunRow, RUN_COLUMNS, RUN_FROM,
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
        body.timeout_seconds.unwrap_or(run_policy::DEFAULT_TIMEOUT_SECS),
    );
    let auto_check_in = body.auto_check_in.unwrap_or(false);
    let mode = if demo { RunMode::Demo } else { RunMode::Real };

    let program_ref = match body.program_ref.as_deref() {
        Some(raw) => Some(
            run_policy::parse_program_ref(raw).map_err(|_| {
                api_error(
                    &locale,
                    StatusCode::BAD_REQUEST,
                    "error-goal-run-program-invalid",
                )
            })?,
        ),
        None => None,
    };
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    if let Some(key_result) = body.key_result_id {
        let known = botanalytics::goals::key_result_tenancy(&mut conn, key_result)
            .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?
            .is_some();
        if !known {
            return Err(api_error(
                &locale,
                StatusCode::BAD_REQUEST,
                "error-goal-run-key-result-required",
            ));
        }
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

    // Demo mode keeps the retired fixed step; a real run's step is unused.
    let step = demo_step(&mut conn, &body);
    let run = diesel::sql_query(
        "INSERT INTO goal_runs \
            (objective_id, key_result_id, user_id, step_value, interval_seconds, \
             timeout_seconds, mode, program_ref, auto_check_in, instruction, next_checkpoint_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, \
                 NOW() + ($5 * INTERVAL '1 second')) \
         RETURNING id::text AS id, status, mode, program_ref, auto_check_in, checkpoints, \
                   interval_seconds, timeout_seconds, \
                   step_value::double precision AS step_value, \
                   last_value::double precision AS last_value, \
                   NULL::double precision AS target_value, \
                   reason, last_output, last_slot, last_run_at",
    )
    .bind::<diesel::sql_types::Uuid, _>(body.objective_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(body.key_result_id)
    .bind::<diesel::sql_types::Uuid, _>(user)
    .bind::<diesel::sql_types::Double, _>(step)
    .bind::<diesel::sql_types::Integer, _>(interval as i32)
    .bind::<diesel::sql_types::Integer, _>(timeout as i32)
    .bind::<diesel::sql_types::Text, _>(mode.as_str())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
        program_ref.as_ref().map(|program| format!("tool:{}", program.name)),
    )
    .bind::<diesel::sql_types::Bool, _>(auto_check_in)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
        demo_instruction(&body, demo),
    )
    .get_result::<RunRow>(&mut conn)
    .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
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
        interval,
        demo_instruction(&body, demo),
        run_policy::MAX_CHECKPOINTS,
    );
    Ok(Json(json!({ "run": run_json(&run) })))
}

/// True when the key result already carries a metric source (#3216).
fn key_result_has_source(
    conn: &mut diesel::PgConnection,
    key_result: Uuid,
    locale: &botcore::i18n::Locale,
) -> Result<bool, ApiError> {
    let scope = botanalytics::goals::key_result_tenancy(conn, key_result)
        .map_err(|error| api_error_db(locale, StatusCode::INTERNAL_SERVER_ERROR, error))?
        .ok_or_else(|| {
            api_error(
                locale,
                StatusCode::BAD_REQUEST,
                "error-goal-run-key-result-required",
            )
        })?;
    Ok(botanalytics::goals::key_result_has_source(
        conn,
        scope.org_id,
        scope.branch_id,
        key_result,
    ))
}

/// Default demo step: a tenth of the distance so a demo still terminates.
fn demo_step(conn: &mut diesel::PgConnection, body: &CreateBody) -> f64 {
    if let Some(step) = body.step_value {
        if step > 0.0 {
            return step;
        }
    }
    let values = diesel::sql_query(
        "SELECT start_value::double precision AS start_value, \
                target_value::double precision AS target_value \
           FROM okr_key_results WHERE id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(body.key_result_id.unwrap_or_else(Uuid::nil))
    .get_result::<KrValues>(conn)
    .map_err(|error| log::debug!("key result lookup failed: {error}"))
    .ok();
    match values {
        Some(values) if values.target_value != values.start_value => {
            ((values.target_value - values.start_value) / 10.0).abs().max(0.01)
        }
        _ => 1.0,
    }
}

/// An instruction only ever reaches a demo run: a real run chooses nothing.
fn demo_instruction(body: &CreateBody, demo: bool) -> Option<String> {
    if !demo {
        return None;
    }
    body.instruction
        .clone()
        .filter(|value| !value.trim().is_empty())
}

/// POST /api/goals/runs/:id/pause — the background task exits at its next
/// checkpoint (the engine refuses a non-running run).
pub(super) async fn pause(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let _user = user_from_headers(&headers)?;
    let locale = botcore::i18n::locale_from_headers(&headers);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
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
pub(super) async fn resume(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let _user = user_from_headers(&headers)?;
    let locale = botcore::i18n::locale_from_headers(&headers);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    // Read first, decide, then flip the status: a retired simulation must not
    // be started for a single tick just to be paused again.
    let paused = diesel::sql_query(
        "SELECT interval_seconds, checkpoints, instruction, mode, program_ref \
           FROM goal_runs WHERE id = $1::uuid AND status = 'paused'",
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
    drop(conn);
    let real_work = paused.mode == RunMode::Real.as_str()
        && (paused.program_ref.is_some() || run_has_source(&state, &id).await);
    let demo_ok = paused.mode == RunMode::Demo.as_str() && run_policy::demo_enabled();
    if !real_work && !demo_ok {
        let message = if paused.mode == RunMode::Demo.as_str() {
            "error-goal-run-demo-disabled"
        } else {
            "error-goal-run-program-required"
        };
        return Err(api_error(&locale, StatusCode::BAD_REQUEST, message));
    }
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    diesel::sql_query(
        "UPDATE goal_runs \
         SET status = 'running', reason = NULL, updated_at = NOW(), \
             next_checkpoint_at = NOW() + (interval_seconds * INTERVAL '1 second') \
         WHERE id = $1::uuid AND status = 'paused'",
    )
    .bind::<diesel::sql_types::Text, _>(&id)
    .execute(&mut conn)
    .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    let interval = run_policy::clamp_interval(
        u64::try_from(paused.interval_seconds.max(0)).unwrap_or(60),
    );
    let done = u32::try_from(paused.checkpoints.max(0)).unwrap_or(run_policy::MAX_CHECKPOINTS);
    let budget = run_policy::MAX_CHECKPOINTS.saturating_sub(done);
    if budget > 0 {
        spawn_goal_runner(
            &state,
            id.clone(),
            interval,
            paused.instruction,
            budget,
        );
    }
    let run = load_run(&mut conn, &id)
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    Ok(Json(json!({ "run": run_json(&run) })))
}

async fn run_has_source(state: &Arc<AppState>, run_id: &str) -> bool {
    let store = super::store::PgRunStore::new(state.conn.clone());
    let loaded: Option<RunSlot> = match botanalytics::goals::RunStore::load_run(&store, run_id).await
    {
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
    let _user = user_from_headers(&headers)?;
    let locale = botcore::i18n::locale_from_headers(&headers);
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
        api_error(
            &locale,
            StatusCode::NOT_FOUND,
            "error-goal-run-not-found",
        )
    })?;
    Ok(Json(json!({ "run": run_json(&run), "report": report_name })))
}

pub(super) async fn stop(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let _user = user_from_headers(&headers)?;
    let locale = botcore::i18n::locale_from_headers(&headers);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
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
    let _user = user_from_headers(&headers)?;
    let locale = botcore::i18n::locale_from_headers(&headers);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    let run = load_run(&mut conn, &id).map_err(|_| {
        api_error(
            &locale,
            StatusCode::NOT_FOUND,
            "error-goal-run-not-found",
        )
    })?;
    Ok(Json(json!({ "run": run_json(&run) })))
}

#[derive(Debug, Deserialize)]
pub(super) struct ListQuery {
    objective_id: String,
}

pub(super) async fn list(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Value>, ApiError> {
    let _user = user_from_headers(&headers)?;
    let locale = botcore::i18n::locale_from_headers(&headers);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    let rows = diesel::sql_query(format!(
        "{RUN_COLUMNS}{RUN_FROM} WHERE r.objective_id = $1::uuid ORDER BY r.created_at DESC LIMIT 50"
    ))
    .bind::<diesel::sql_types::Text, _>(&query.objective_id)
    .load::<RunRow>(&mut conn)
    .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    Ok(Json(json!({
        "runs": rows.iter().map(run_json).collect::<Vec<_>>(),
    })))
}
