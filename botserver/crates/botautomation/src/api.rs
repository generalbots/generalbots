//! HTTP API for the automations dashboard (#1170): schedule CRUD, manual
//! triggers, run listing, cancellation and the SSE progress stream.

use crate::cron::CronExpr;
use crate::engine;
use crate::models::{
    AgentRun, AgentSchedule, NewAgentRun, NewAgentSchedule, ScheduleCreateBody, ScheduleUpdateBody,
};
use crate::schema::{agent_runs, agent_schedules, agent_spans};
use crate::state::AutomationService;
use axum::{
    extract::{Extension, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::sse::{Event, KeepAlive, Sse},
    Json,
};
use botsecurity::auth::AuthenticatedUser;
use botsecurity_core::tenant;
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Uuid as SqlUuid};
use diesel::Connection;
use serde::Deserialize;
use serde_json::json;
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

const MAX_SCHEDULES_PER_ORG: usize = 50;
const RUNS_PAGE_LIMIT: i64 = 100;
const SSE_POLL_INTERVAL_MS: u64 = 1000;
const SSE_MAX_TICKS: u64 = 3600;

#[derive(Debug, Deserialize)]
pub struct CreateQuery {
    pub bot_id: Uuid,
}

#[derive(Debug, Deserialize)]
pub struct ListRunsQuery {
    #[serde(default)]
    pub schedule_id: Option<Uuid>,
    #[serde(default)]
    pub status: Option<String>,
}

/// Owner identity from the verified JWT. Uses the same stable subject
/// derivation as the ownership guard, so a row created by a caller is actually
/// manageable by that caller later (#2823). An unverifiable token yields the
/// nil sentinel, which the ownership predicate never treats as an owner.
fn resolve_owner(headers: &HeaderMap) -> Uuid {
    owner_from_headers(headers)
}

fn db_err(context: &str, e: impl std::fmt::Display) -> (StatusCode, String) {
    tracing::error!("automation api {context}: {e}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Internal storage error".to_string(),
    )
}

pub async fn list_schedules(
    State(state): State<Arc<AutomationService>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = state
        .pool()
        .get()
        .map_err(|e| db_err("list schedules", e))?;
    let org = tenant::org_from_claims(&headers);
    let items = match org {
        Some(org_id) => agent_schedules::dsl::agent_schedules
            .filter(agent_schedules::dsl::org_id.eq(org_id))
            .order(agent_schedules::dsl::created_at.desc())
            .load::<AgentSchedule>(&mut conn)
            .map_err(|e| db_err("query schedules", e))?,
        None => agent_schedules::dsl::agent_schedules
            .order(agent_schedules::dsl::created_at.desc())
            .limit(RUNS_PAGE_LIMIT)
            .load::<AgentSchedule>(&mut conn)
            .map_err(|e| db_err("query schedules", e))?,
    };
    Ok(Json(json!({ "schedules": items })))
}

pub async fn create_schedule(
    State(state): State<Arc<AutomationService>>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
    Query(query): Query<CreateQuery>,
    Json(body): Json<ScheduleCreateBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if body.title.trim().is_empty() || body.goal.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Title and goal are required".to_string(),
        ));
    }
    let cron = CronExpr::parse(&body.cron_expr).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            format!("Invalid cron expression: {e}"),
        )
    })?;

    // The client-supplied bot must belong to the caller's verified org/branch:
    // it drives an LLM goal with that bot's tool allowlist (engine/exec.rs:63).
    match user.as_ref() {
        Some(Extension(user)) => assert_owned_bot_for_user(&state, &headers, user, query.bot_id)?,
        None => assert_owned_bot(&state, &headers, query.bot_id)?,
    }

    let mut conn = state
        .pool()
        .get()
        .map_err(|e| db_err("create schedule", e))?;

    let org = tenant::org_from_claims(&headers).or_else(|| {
        user.as_ref()
            .and_then(|Extension(user)| user.organization_id)
    });
    let owner = {
        let owner = resolve_owner(&headers);
        if owner.is_nil() {
            user.as_ref().map_or(owner, |Extension(user)| user.user_id)
        } else {
            owner
        }
    };
    let existing = match org {
        Some(org_id) => agent_schedules::dsl::agent_schedules
            .filter(agent_schedules::dsl::org_id.eq(org_id))
            .count()
            .get_result::<i64>(&mut conn)
            .map_err(|e| db_err("quota check", e))?,
        None => agent_schedules::dsl::agent_schedules
            .filter(agent_schedules::dsl::owner_user_id.eq(owner))
            .count()
            .get_result::<i64>(&mut conn)
            .map_err(|e| db_err("quota check", e))?,
    };
    if existing as usize >= MAX_SCHEDULES_PER_ORG {
        return Err((
            StatusCode::TOO_MANY_REQUESTS,
            format!("Schedule quota of {MAX_SCHEDULES_PER_ORG} reached"),
        ));
    }

    let now = chrono::Utc::now();
    let prefs = match body.delivery {
        Some(prefs) => prefs,
        None => Default::default(),
    };
    let delivery_json = serde_json::to_value(&prefs)
        .unwrap_or_else(|_| json!({ "email": true, "sms": false, "channels": [] }));
    let max_runtime = body.max_runtime_secs.unwrap_or(900).clamp(30, 86400);
    let new_schedule = NewAgentSchedule {
        id: Uuid::new_v4(),
        org_id: org,
        branch_id: tenant::branch_from_claims(&headers),
        bot_id: query.bot_id,
        title: body.title.trim().to_string(),
        goal: body.goal.clone(),
        cron_expr: cron.as_str().to_string(),
        timezone: body.timezone.unwrap_or_else(|| "UTC".to_string()),
        owner_user_id: owner,
        delivery: delivery_json,
        enabled: true,
        max_runtime_secs: max_runtime,
        tool_allowlist: body.tool_allowlist.map(|list| json!(list)),
        next_run_at: cron.next_after(now),
    };
    let schedule_id = new_schedule.id;
    // Insert and reload in one transaction: a failed response must roll the
    // row back so a retried create cannot produce a duplicate schedule.
    let saved = conn
        .transaction::<AgentSchedule, diesel::result::Error, _>(|conn| {
            diesel::insert_into(agent_schedules::dsl::agent_schedules)
                .values(&new_schedule)
                .execute(conn)?;
            agent_schedules::dsl::agent_schedules
                .find(schedule_id)
                .first::<AgentSchedule>(conn)
        })
        .map_err(|e| db_err("create schedule", e))?;
    drop(conn);

    Ok(Json(json!({ "schedule": saved })))
}

fn load_schedule(
    state: &AutomationService,
    id: Uuid,
) -> Result<AgentSchedule, (StatusCode, String)> {
    let mut conn = state.pool().get().map_err(|e| db_err("load schedule", e))?;
    agent_schedules::dsl::agent_schedules
        .find(id)
        .first::<AgentSchedule>(&mut conn)
        .optional()
        .map_err(|e| db_err("load schedule", e))?
        .ok_or((StatusCode::NOT_FOUND, "Schedule not found".to_string()))
}

pub async fn update_schedule(
    State(state): State<Arc<AutomationService>>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
    Path(schedule_id): Path<Uuid>,
    Json(body): Json<ScheduleUpdateBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    // Resolve org/branch/owner from verified claims only; a missing or null
    // org claim and a foreign owner are refused with 404 before any mutation.
    match user.as_ref() {
        Some(Extension(user)) => {
            assert_owned_schedule_for_user(&state, &headers, user, schedule_id)?;
        }
        None => {
            assert_owned_schedule(&state, &headers, "", schedule_id)?;
        }
    }
    let mut conn = state
        .pool()
        .get()
        .map_err(|e| db_err("update schedule", e))?;
    let cron_changed = match &body.cron_expr {
        Some(expr) => {
            CronExpr::parse(expr).map_err(|e| {
                (
                    StatusCode::BAD_REQUEST,
                    format!("Invalid cron expression: {e}"),
                )
            })?;
            true
        }
        None => false,
    };
    let updated = conn
        .transaction::<AgentSchedule, diesel::result::Error, _>(|conn| {
            use agent_schedules::dsl as d;

            macro_rules! set_field {
                ($col:ident, $value:expr) => {
                    diesel::update(d::agent_schedules.find(schedule_id))
                        .set(d::$col.eq($value))
                        .execute(conn)?;
                };
            }
            if let Some(v) = body.title.as_deref() {
                set_field!(title, v.to_string());
            }
            if let Some(v) = &body.goal {
                set_field!(goal, v.clone());
            }
            if let Some(v) = &body.cron_expr {
                set_field!(cron_expr, v.clone());
            }
            if let Some(v) = &body.timezone {
                set_field!(timezone, v.clone());
            }
            if let Some(v) = body.enabled {
                set_field!(enabled, v);
            }
            if let Some(prefs) = &body.delivery {
                let value = serde_json::to_value(prefs).unwrap_or_else(|_| json!({}));
                set_field!(delivery, value);
            }
            if let Some(v) = body.max_runtime_secs {
                set_field!(max_runtime_secs, v.clamp(30, 86400));
            }
            if let Some(list) = &body.tool_allowlist {
                set_field!(tool_allowlist, Some(json!(list)));
            }
            if cron_changed || body.enabled.is_some() {
                let current = d::agent_schedules
                    .find(schedule_id)
                    .select((d::cron_expr, d::enabled))
                    .first::<(String, bool)>(conn)?;
                let (current_expr, schedule_enabled) = current;
                let next = CronExpr::parse(&current_expr)
                    .ok()
                    .and_then(|c| c.next_after(chrono::Utc::now()))
                    .filter(|_| schedule_enabled);
                set_field!(next_run_at, next);
            }
            set_field!(updated_at, chrono::Utc::now());
            d::agent_schedules
                .find(schedule_id)
                .first::<AgentSchedule>(conn)
        })
        .map_err(|e| db_err("update schedule", e))?;
    drop(conn);

    Ok(Json(json!({ "schedule": updated })))
}

pub async fn delete_schedule(
    State(state): State<Arc<AutomationService>>,
    user: Option<Extension<AuthenticatedUser>>,
    Path(schedule_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    // Foreign/unknown ids answer 404 before any mutation (#2762).
    match user.as_ref() {
        Some(Extension(user)) => {
            assert_owned_schedule_for_user(&state, &headers, user, schedule_id)?;
        }
        None => {
            assert_owned_schedule(&state, &headers, "", schedule_id)?;
        }
    }
    let mut conn = state
        .pool()
        .get()
        .map_err(|e| db_err("delete schedule", e))?;
    let deleted = diesel::delete(agent_schedules::dsl::agent_schedules.find(schedule_id))
        .execute(&mut conn)
        .map_err(|e| db_err("delete schedule", e))?;
    if deleted == 0 {
        return Err((StatusCode::NOT_FOUND, "Schedule not found".to_string()));
    }
    Ok(Json(json!({ "status": "deleted" })))
}

pub async fn trigger_run(
    State(state): State<Arc<AutomationService>>,
    Path(schedule_id): Path<Uuid>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, String)> {
    // Never trigger a run for a schedule the verified caller does not own.
    let schedule = match user.as_ref() {
        Some(Extension(user)) => {
            assert_owned_schedule_for_user(&state, &headers, user, schedule_id)?
        }
        None => assert_owned_schedule(&state, &headers, "", schedule_id)?,
    };
    let mut conn = state.pool().get().map_err(|e| db_err("trigger run", e))?;
    let new_run = NewAgentRun {
        id: Uuid::new_v4(),
        schedule_id: Some(schedule.id),
        bot_id: schedule.bot_id,
        trigger_kind: "manual".to_string(),
        status: engine::STATUS_QUEUED.to_string(),
    };
    let run_id = new_run.id;
    diesel::insert_into(agent_runs::dsl::agent_runs)
        .values(&new_run)
        .execute(&mut conn)
        .map_err(|e| db_err("insert run", e))?;
    drop(conn);

    tokio::spawn(engine::execute_run(state.clone(), run_id));
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({ "run_id": run_id, "status": "queued" })),
    ))
}

pub async fn list_runs(
    State(state): State<Arc<AutomationService>>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
    Query(query): Query<ListRunsQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    // Runs inherit their owner/org/branch from the parent schedule. Derive the
    // set of schedules the verified caller owns and scope the listing to those;
    // a caller without a verified owner/org sees no runs at all (fail closed).
    // Cookie sessions have no JWT branch claim, so fall back to the middleware
    // principal with the same org/owner rule used by update/delete (#3349).
    let jwt_caller = caller_identity(&headers, "");
    let cookie_caller = match (jwt_caller, user.as_ref()) {
        (None, Some(Extension(principal))) => caller_from_user(&headers, principal),
        _ => None,
    };
    let caller = jwt_caller.or(cookie_caller);
    let owned_ids = match caller {
        Some(caller) if caller.is_admin => None,
        Some(caller) => {
            if caller.owner.is_nil() {
                return Ok(Json(json!({ "runs": [] })));
            }
            let Some(org_id) = caller.org else {
                return Ok(Json(json!({ "runs": [] })));
            };
            let mut scope_conn = state
                .pool()
                .get()
                .map_err(|e| db_err("list runs scope", e))?;
            use agent_schedules::dsl as s;
            let schedules = s::agent_schedules
                .filter(s::org_id.eq(org_id))
                .load::<AgentSchedule>(&mut scope_conn)
                .map_err(|e| db_err("list runs scope", e))?;
            let cookie_session = cookie_caller.is_some();
            Some(
                schedules
                    .iter()
                    .filter(|sc| {
                        let resource = OwnedResource::from(*sc);
                        if cookie_session {
                            is_owned_without_branch(&caller, &resource)
                        } else {
                            is_owned(&caller, &resource)
                        }
                    })
                    .map(|sc| sc.id)
                    .collect::<Vec<_>>(),
            )
        }
        None => return Ok(Json(json!({ "runs": [] }))),
    };

    let mut conn = state.pool().get().map_err(|e| db_err("list runs", e))?;
    let mut boxed = agent_runs::dsl::agent_runs
        .order(agent_runs::dsl::created_at.desc())
        .limit(RUNS_PAGE_LIMIT)
        .into_boxed();
    if let Some(sid) = query.schedule_id {
        boxed = boxed.filter(agent_runs::dsl::schedule_id.eq(sid));
    }
    if let Some(st) = query.status {
        boxed = boxed.filter(agent_runs::dsl::status.eq(st));
    }
    match owned_ids {
        None => {}
        Some(ids) if ids.is_empty() => return Ok(Json(json!({ "runs": [] }))),
        Some(ids) => boxed = boxed.filter(agent_runs::dsl::schedule_id.eq_any(ids)),
    }
    let runs = boxed
        .load::<AgentRun>(&mut conn)
        .map_err(|e| db_err("query runs", e))?;
    Ok(Json(json!({ "runs": runs })))
}

pub async fn cancel_run(
    State(state): State<Arc<AutomationService>>,
    Path(run_id): Path<Uuid>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    // Resolve ownership through the run's parent schedule before touching it.
    let existing = match user.as_ref() {
        Some(Extension(user)) => assert_owned_run_for_user(&state, &headers, user, run_id)?,
        None => assert_owned_run(&state, &headers, "", run_id)?,
    };
    if is_terminal(&existing.status) {
        return Ok(Json(
            json!({ "status": "already_finished", "run_status": existing.status }),
        ));
    }
    let flag = state.cancel_flag(run_id);
    flag.store(true, std::sync::atomic::Ordering::Relaxed);
    // A queued run has no engine task polling the flag yet; cancel directly.
    let mut conn = state.pool().get().map_err(|e| db_err("cancel run", e))?;
    diesel::update(agent_runs::dsl::agent_runs.find(run_id))
        .filter(agent_runs::dsl::status.eq(engine::STATUS_QUEUED))
        .set((
            agent_runs::dsl::status.eq(engine::STATUS_CANCELLED),
            agent_runs::dsl::finished_at.eq(diesel::dsl::now),
        ))
        .execute(&mut conn)
        .map_err(|e| db_err("cancel run", e))?;
    Ok(Json(json!({ "status": "cancel_requested" })))
}

fn load_run_row(state: &AutomationService, run_id: Uuid) -> Result<AgentRun, (StatusCode, String)> {
    let mut conn = state.pool().get().map_err(|e| db_err("load run", e))?;
    agent_runs::dsl::agent_runs
        .find(run_id)
        .first::<AgentRun>(&mut conn)
        .optional()
        .map_err(|e| db_err("load run", e))?
        .ok_or((StatusCode::NOT_FOUND, "Run not found".to_string()))
}

fn run_outcomes(run: &AgentRun) -> Vec<serde_json::Value> {
    match run.steps.as_ref() {
        Some(serde_json::Value::Array(items)) => items.clone(),
        Some(serde_json::Value::Object(map)) => map
            .get("steps")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn failed_step_ids(run: &AgentRun) -> Vec<String> {
    run_outcomes(run)
        .into_iter()
        .filter_map(|outcome| {
            if outcome.get("ok").and_then(serde_json::Value::as_bool) != Some(false) {
                return None;
            }
            let error = outcome
                .get("error")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            if error.to_ascii_lowercase().starts_with("skipped") {
                return None;
            }
            outcome
                .get("id")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
        })
        .collect()
}

/// Builds a retry plan containing only the failed step(s) of `run`. Completed
/// steps are dropped so a targeted retry never replays their side effects.
pub(super) fn targeted_retry_plan(run: &AgentRun) -> Option<Vec<engine::PlanStep>> {
    let failed = failed_step_ids(run);
    if failed.is_empty() {
        return None;
    }
    let from_plan: Vec<engine::PlanStep> = match run.plan.as_ref() {
        Some(serde_json::Value::Array(_)) => run
            .plan
            .as_ref()
            .and_then(|value| serde_json::from_value::<Vec<engine::PlanStep>>(value.clone()).ok())
            .unwrap_or_default(),
        Some(serde_json::Value::Object(map)) => map
            .get("steps")
            .and_then(|value| {
                serde_json::from_value::<Vec<engine::PlanStep>>(value.clone()).ok()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let mut steps: Vec<engine::PlanStep> = from_plan
        .into_iter()
        .filter(|step| failed.contains(&step.id) && step.kind != "deliver")
        .collect();
    if steps.is_empty() {
        let outcomes = run_outcomes(run);
        for id in failed {
            if let Some(outcome) = outcomes
                .iter()
                .find(|item| item.get("id").and_then(serde_json::Value::as_str) == Some(id.as_str()))
            {
                let kind = outcome
                    .get("kind")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("llm");
                if kind == "deliver" {
                    continue;
                }
                steps.push(engine::PlanStep {
                    id: id.clone(),
                    name: outcome
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or(id.as_str())
                        .to_string(),
                    kind: kind.to_string(),
                    depends_on: Vec::new(),
                    tool: None,
                    input: json!({}),
                });
            }
        }
    }
    if steps.is_empty() {
        None
    } else {
        Some(steps)
    }
}

enum RetryTxError {
    Db(diesel::result::Error),
    Api(StatusCode, String),
}

impl From<diesel::result::Error> for RetryTxError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Db(error)
    }
}

enum RetryOutcome {
    Existing(AgentRun),
    Created { run_id: Uuid, step_ids: Vec<String> },
}

/// `POST /api/automations/runs/:id/retry` — retries only the failed step(s)
/// of a failed/timeout run. The parent run is locked while looking up or
/// creating its single retry child (`parent_run_id = parent.id`), so repeated
/// clicks and concurrent requests resolve to the same retry row instead of
/// duplicating side effects. Completed steps are never replayed and the
/// targeted engine path skips planner/verifier/delivery side effects.
pub async fn retry_run(
    State(state): State<Arc<AutomationService>>,
    Path(run_id): Path<Uuid>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, String)> {
    match user.as_ref() {
        Some(Extension(user)) => {
            assert_owned_run_for_user(&state, &headers, user, run_id)?;
        }
        None => {
            assert_owned_run(&state, &headers, "", run_id)?;
        }
    }
    let mut conn = state.pool().get().map_err(|e| db_err("retry run", e))?;
    let outcome = conn
        .transaction::<RetryOutcome, RetryTxError, _>(|conn| {
            let parent = agent_runs::dsl::agent_runs
                .find(run_id)
                .for_update()
                .first::<AgentRun>(conn)?;
            let existing = agent_runs::dsl::agent_runs
                .filter(agent_runs::dsl::parent_run_id.eq(run_id))
                .order(agent_runs::dsl::created_at.asc())
                .first::<AgentRun>(conn)
                .optional()?;
            if let Some(existing) = existing {
                return Ok(RetryOutcome::Existing(existing));
            }
            if parent.status != engine::STATUS_FAILED && parent.status != engine::STATUS_TIMEOUT {
                return Err(RetryTxError::Api((
                    StatusCode::CONFLICT,
                    "Only failed or timed-out runs can retry a failed step".to_string(),
                )));
            }
            let steps = targeted_retry_plan(&parent).ok_or_else(|| {
                RetryTxError::Api((
                    StatusCode::CONFLICT,
                    "This run has no failed step to retry".to_string(),
                ))
            })?;
            let step_ids: Vec<String> = steps.iter().map(|step| step.id.clone()).collect();
            let plan_json = serde_json::to_value(&steps).map_err(|error| {
                RetryTxError::Api((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Invalid retry plan: {error}"),
                ))
            })?;
            let retry_run_id = Uuid::new_v4();
            diesel::sql_query(
                "INSERT INTO agent_runs \
                 (id, schedule_id, bot_id, trigger_kind, status, plan, parent_run_id, user_id, \
                  session_id, thread_id, created_at) \
                 VALUES ($1, $2, $3, 'retry', 'queued', $4::jsonb, $5, $6, $7, $8, NOW())",
            )
            .bind::<SqlUuid, _>(retry_run_id)
            .bind::<Nullable<SqlUuid>, _>(parent.schedule_id)
            .bind::<SqlUuid, _>(parent.bot_id)
            .bind::<Text, _>(plan_json.to_string())
            .bind::<SqlUuid, _>(run_id)
            .bind::<Nullable<SqlUuid>, _>(parent.user_id)
            .bind::<Nullable<SqlUuid>, _>(parent.session_id)
            .bind::<Nullable<Text>, _>(parent.thread_id.as_deref())
            .execute(conn)?;
            Ok(RetryOutcome::Created {
                run_id: retry_run_id,
                step_ids,
            })
        })
        .map_err(|error| match error {
            RetryTxError::Db(error) => db_err("retry run transaction", error),
            RetryTxError::Api(status, message) => (status, message),
        })?;
    drop(conn);
    match outcome {
        RetryOutcome::Existing(retry) => Ok((
            StatusCode::OK,
            Json(json!({
                "run_id": retry.id,
                "status": retry.status,
                "parent_run_id": retry.parent_run_id,
                "idempotent": true
            })),
        )),
        RetryOutcome::Created {
            run_id: retry_run_id,
            step_ids,
        } => {
            tokio::spawn(engine::execute_targeted_retry(state.clone(), retry_run_id));
            Ok((
                StatusCode::ACCEPTED,
                Json(json!({
                    "run_id": retry_run_id,
                    "status": engine::STATUS_QUEUED,
                    "parent_run_id": run_id,
                    "retried_steps": step_ids,
                    "idempotent": false
                })),
            ))
        }
    }
}

#[path = "api_helpers.rs"]
mod api_helpers;
use api_helpers::*;

pub async fn run_events(
    State(state): State<Arc<AutomationService>>,
    Path(run_id): Path<Uuid>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
) -> Result<Sse<impl futures::Stream<Item = Result<Event, Infallible>>>, (StatusCode, String)> {
    let token_param = match query.get("token") {
        Some(token) => token.as_str(),
        None => "",
    };
    let principal = user.as_ref().map(|Extension(u)| u);
    if !sse_authorized_for_user(&headers, token_param, principal) {
        return Err((
            StatusCode::UNAUTHORIZED,
            "Authentication required".to_string(),
        ));
    }
    // Ownership is checked against the run's parent schedule BEFORE the stream
    // is opened: a foreign or unknown run must not emit a single span (#2823).
    match user.as_ref() {
        Some(Extension(user)) if caller_identity(&headers, token_param).is_none() => {
            assert_owned_run_for_user(&state, &headers, user, run_id)?;
        }
        _ => {
            assert_owned_run(&state, &headers, token_param, run_id)?;
        }
    }
    let stream = async_stream::stream! {
        let mut emitted: usize = 0;
        for _ in 0..SSE_MAX_TICKS {
            if let Some(tick_data) = poll_tick(&state, run_id, emitted) {
                for span in tick_data.spans {
                    if let Ok(data) = serde_json::to_string(&span) {
                        yield Ok(Event::default().event("span").data(data));
                    }
                    emitted += 1;
                }
                if let Some(run) = tick_data.run {
                    if is_terminal(&run.status) && emitted as i64 >= tick_data.total_spans {
                        if let Ok(data) = serde_json::to_string(&run) {
                            yield Ok(Event::default().event("run_status").data(data));
                        }
                        break;
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(SSE_POLL_INTERVAL_MS)).await;
        }
    };
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

#[derive(Debug, Deserialize)]
pub struct PreviewBody {
    pub cron_expr: String,
    #[serde(default)]
    pub count: Option<usize>,
}

/// `POST /api/automations/preview` — validates a cron expression and returns
/// the next occurrences. The dashboard uses this before saving so the preview
/// always agrees with the Rust scheduler (#3349).
pub async fn preview_schedule(Json(body): Json<PreviewBody>) -> impl axum::response::IntoResponse {
    match CronExpr::parse(&body.cron_expr) {
        Ok(expr) => {
            let count = body.count.unwrap_or(3).clamp(1, 10);
            let mut at = chrono::Utc::now();
            let mut next_runs = Vec::new();
            for _ in 0..count {
                let Some(next) = expr.next_after(at) else {
                    break;
                };
                next_runs.push(next.to_rfc3339());
                at = next;
            }
            (
                StatusCode::OK,
                Json(json!({ "ok": true, "next_runs": next_runs })),
            )
        }
        Err(error) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "ok": false, "error": error })),
        ),
    }
}

/// Router fragment merged by the integrator under the authenticated scope.
pub fn configure_routes() -> axum::Router<Arc<AutomationService>> {
    use axum::routing::{get, post, put};
    axum::Router::new()
        .route(
            "/api/automations/schedules",
            get(list_schedules).post(create_schedule),
        )
        .route(
            "/api/automations/schedules/:id",
            put(update_schedule).delete(delete_schedule),
        )
        .route("/api/automations/schedules/:id/run", post(trigger_run))
        .route("/api/automations/preview", post(preview_schedule))
        .route("/api/automations/runs", get(list_runs))
        .route("/api/automations/runs/:id/cancel", post(cancel_run))
        .route("/api/automations/runs/:id/retry", post(retry_run))
        .route("/api/automations/runs/:id/events", get(run_events))
}
