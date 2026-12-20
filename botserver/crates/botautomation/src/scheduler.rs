//! Background scheduler: fires due natural-language schedules on a fixed tick.
use crate::cron::CronExpr;
use crate::delayed_authorization::{delayed_work_is_authorized, DelayedWorkScope};
use crate::models::{AgentSchedule, NewAgentRun};
use crate::schema::agent_runs;
use crate::schema::agent_schedules;
use crate::state::AutomationService;
use botcontracts::jobs::JobRecord;
use botscale_pg::scheduler::PgSchedulerStore;
use diesel::prelude::*;
use serde_json::json;
use std::sync::Arc;
use tracing::error;
use uuid::Uuid;

const TICK_SECS: u64 = 30;

/// #3573 — the bot scope a due schedule is about to drive, read at fire time.
///
/// `Ok(None)` means the bot no longer exists (a permanent refusal); `Err(())`
/// means the lookup itself failed (transient — skip this tick, keep the row).
fn bot_scope_for_schedule(
    state: &AutomationService,
    bot_id: Uuid,
) -> Result<Option<(Uuid, Uuid)>, ()> {
    let mut conn = state.pool().get().map_err(|_| ())?;
    use botschema::bots::dsl as b;
    b::bots
        .filter(b::id.eq(bot_id))
        .select((b::org_id, b::branch_id))
        .first::<(Uuid, Uuid)>(&mut conn)
        .optional()
        .map_err(|_| ())
}

fn disable_schedule(conn: &mut diesel::PgConnection, schedule_id: Uuid) {
    if let Err(e) = diesel::update(agent_schedules::dsl::agent_schedules.find(schedule_id))
        .set((
            agent_schedules::dsl::enabled.eq(false),
            agent_schedules::dsl::next_run_at.eq(None::<chrono::DateTime<chrono::Utc>>),
        ))
        .execute(conn)
    {
        error!("[automation] disable unauthorized schedule {schedule_id}: {e}");
    }
}

fn due_schedules(state: &AutomationService) -> Result<Vec<AgentSchedule>, String> {
    let mut conn = state.pool().get().map_err(|e| format!("DB pool: {e}"))?;
    let now = chrono::Utc::now();
    agent_schedules::dsl::agent_schedules
        .filter(agent_schedules::dsl::enabled.eq(true))
        .filter(agent_schedules::dsl::next_run_at.le(now))
        .limit(25)
        .load::<AgentSchedule>(&mut conn)
        .map_err(|e| format!("query due schedules: {e}"))
}

fn scheduler_owner(schedule_id: Uuid) -> String {
    let replica = std::env::var("GB_REPLICA_ID").unwrap_or_else(|_| "local".to_string());
    format!("{replica}-{}-{schedule_id}", std::process::id())
}

fn claim_schedule_occurrence(
    state: &AutomationService,
    schedule: &AgentSchedule,
    due_ms: i64,
) -> Option<(PgSchedulerStore, String, botscale_pg::scheduler::ClaimedJob)> {
    let store = PgSchedulerStore::new(state.pool().clone());
    let tenant_id = schedule
        .org_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| schedule.owner_user_id.to_string());
    let occurrence_key = format!("automation:{}:{}", schedule.id, due_ms);
    let job = JobRecord::queued(
        format!("automation-job-{}", Uuid::new_v4()),
        tenant_id,
        "scheduler",
        occurrence_key.clone(),
        occurrence_key.clone(),
    );
    let payload = json!({
        "kind": "agent_schedule",
        "coordinator_only": true,
        "schedule_id": schedule.id.to_string(),
        "due_at_ms": due_ms,
        "cron_expr": schedule.cron_expr.clone(),
    });
    if let Err(error) = store.enqueue(&job, payload) {
        error!("[automation] enqueue schedule occurrence {}: {error}", schedule.id);
        return None;
    }
    let owner = scheduler_owner(schedule.id);
    match store.claim_occurrence(&occurrence_key, &owner, "scheduler", chrono::Utc::now().timestamp_millis(), 30_000) {
        Ok(Some(claimed)) => Some((store, owner, claimed)),
        Ok(None) => None,
        Err(error) => {
            error!("[automation] claim schedule occurrence {}: {error}", schedule.id);
            None
        }
    }
}

fn fire_schedule(state: &Arc<AutomationService>, schedule: &AgentSchedule) {
    let due_ms = schedule
        .next_run_at
        .as_ref()
        .map(|instant| instant.timestamp_millis())
        .unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
    let Some((store, owner, claimed)) = claim_schedule_occurrence(state, schedule, due_ms) else {
        return;
    };
    let job_id = claimed.job.job_id.clone();
    let generation = claimed.job.generation;
    let mut conn = match state.pool().get() {
        Ok(c) => c,
        Err(e) => {
            error!("[automation] pool for cron fire: {e}");
            let _ = store.fail(&job_id, &owner, generation, true, chrono::Utc::now().timestamp_millis(), 5_000);
            return;
        }
    };
    // #3573 — re-authorize at execution time. The row was authorized when it
    // was created; the owner/org/bot may have changed since then.
    let scope = DelayedWorkScope::new(schedule.owner_user_id, schedule.org_id, schedule.branch_id);
    let bot_scope = match bot_scope_for_schedule(state, schedule.bot_id) {
        Ok(scope) => scope,
        Err(()) => {
            tracing::warn!(
                "[automation] skipping due schedule {}: bot scope lookup failed",
                schedule.id
            );
            let _ = store.fail(&job_id, &owner, generation, true, chrono::Utc::now().timestamp_millis(), 5_000);
            return;
        }
    };
    if let Err(refusal) = delayed_work_is_authorized(schedule.enabled, scope, bot_scope) {
        tracing::warn!(
            "[automation] refusing due schedule {}: {}",
            schedule.id,
            refusal.code()
        );
        disable_schedule(&mut *conn, schedule.id);
        let _ = store.complete(&job_id, &owner, generation, Some(format!("disabled:{}", refusal.code())));
        return;
    }
    let new_run = NewAgentRun {
        id: Uuid::new_v4(),
        schedule_id: Some(schedule.id),
        bot_id: schedule.bot_id,
        trigger_kind: "cron".to_string(),
        status: crate::engine::STATUS_QUEUED.to_string(),
    };
    let run_id = new_run.id;
    if let Err(e) = diesel::insert_into(agent_runs::dsl::agent_runs)
        .values(&new_run)
        .execute(&mut conn)
    {
        error!("[automation] insert cron run {}: {e}", schedule.id);
        let _ = store.fail(&job_id, &owner, generation, true, chrono::Utc::now().timestamp_millis(), 5_000);
        return;
    }
    let next = CronExpr::parse(&schedule.cron_expr)
        .ok()
        .and_then(|c| c.next_after(chrono::Utc::now()));
    if let Err(e) = diesel::update(agent_schedules::dsl::agent_schedules.find(schedule.id))
        .set(agent_schedules::dsl::next_run_at.eq(next))
        .execute(&mut conn)
    {
        error!("[automation] advance next_run_at {}: {e}", schedule.id);
    }
    drop(conn);
    let _ = store.complete(
        &job_id,
        &owner,
        generation,
        Some(format!("run:{run_id}")),
    );
    tokio::spawn(crate::engine::execute_run(state.clone(), run_id));
}

/// Backfill existing enabled schedules into the durable `scale_jobs` queue so
/// migration to distributed scheduler coordination does not wait for the next
/// tick/restart and old schedules remain visible to operators and metrics.
pub fn backfill_schedules_to_scale_jobs(state: &AutomationService) -> Result<usize, String> {
    let mut conn = state.pool().get().map_err(|e| format!("DB pool: {e}"))?;
    let schedules = agent_schedules::dsl::agent_schedules
        .filter(agent_schedules::dsl::enabled.eq(true))
        .filter(agent_schedules::dsl::next_run_at.is_not_null())
        .limit(1_000)
        .load::<AgentSchedule>(&mut conn)
        .map_err(|e| format!("query schedules for backfill: {e}"))?;
    drop(conn);
    let store = PgSchedulerStore::new(state.pool().clone());
    let mut imported = 0usize;
    for schedule in schedules {
        let Some(due_ms) = schedule
            .next_run_at
            .as_ref()
            .map(|instant| instant.timestamp_millis())
        else {
            continue;
        };
        let tenant_id = schedule
            .org_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| schedule.owner_user_id.to_string());
        let occurrence_key = format!("automation:{}:{}", schedule.id, due_ms);
        let job = JobRecord::queued(
            format!("automation-job-{}", Uuid::new_v4()),
            tenant_id,
            "scheduler",
            occurrence_key.clone(),
            occurrence_key,
        );
        let payload = json!({
            "kind": "agent_schedule",
            "coordinator_only": true,
            "schedule_id": schedule.id.to_string(),
            "due_at_ms": due_ms,
            "cron_expr": schedule.cron_expr.clone(),
        });
        store.enqueue(&job, payload)?;
        imported += 1;
    }
    Ok(imported)
}

pub fn spawn_scheduler(state: Arc<AutomationService>) {
    tokio::spawn(async move {
        match backfill_schedules_to_scale_jobs(&state) {
            Ok(count) => tracing::info!("[automation] migrated {count} schedule(s) into scale_jobs"),
            Err(error) => error!("[automation] schedule backfill: {error}"),
        }
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(TICK_SECS));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            match due_schedules(&state) {
                Ok(schedules) => {
                    for schedule in schedules {
                        fire_schedule(&state, &schedule);
                    }
                }
                Err(ctx) => error!("[automation] scheduler {ctx}"),
            }
        }
    });
}
