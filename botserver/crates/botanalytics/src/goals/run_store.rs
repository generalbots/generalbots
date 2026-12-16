//! PostgreSQL side of a goal-run checkpoint (#3223).
//!
//! The engine (`run_state.rs`) is I/O-free; these functions are the only place
//! that writes the run row, the check-in and the key result. One checkpoint is
//! one transaction, so a failed check-in insert cannot leave `goal_runs`
//! claiming a result it does not have.
//!
//! `goal_runs` is not modelled in `botschema` (the #1705 module always used raw
//! SQL for it), so the column list lives here and in `goal_runs/types.rs`.

use super::goal_schedule::ScheduleMode;
use super::metric_source::{MetricSource, SourceKind};
use super::metric_source_run::resolve_source;
use super::metric_source_store::load_metric_source;
use super::run_ledger::CheckpointEntry;
use super::run_ledger_store::{
    begin_checkpoint, finish_checkpoint, load_checkpoints, note_checkpoint,
};
use super::run_policy::{
    clamp_timeout, parse_program_ref, truncate_output, RunMode, DEFAULT_OUTPUT_CAP,
    DEFAULT_TIMEOUT_SECS,
};
use super::run_state::{RunSlot, SlotOutcome};
use super::run_store_write::{objective_archived, write_check_in, REASON_OBJECTIVE_ARCHIVED};
use super::*;
use chrono::DateTime;
use diesel::sql_types::{BigInt, Bool, Double, Integer, Nullable, Text, Uuid as SqlUuid};

#[derive(Debug, QueryableByName)]
struct RunDbRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Text)]
    mode: String,
    #[diesel(sql_type = Nullable<Text>)]
    program_ref: Option<String>,
    #[diesel(sql_type = Bool)]
    auto_check_in: bool,
    #[diesel(sql_type = Integer)]
    interval_seconds: i32,
    #[diesel(sql_type = Integer)]
    timeout_seconds: i32,
    #[diesel(sql_type = Double)]
    step_value: f64,
    #[diesel(sql_type = Nullable<Double>)]
    last_value: Option<f64>,
    #[diesel(sql_type = Nullable<Double>)]
    current_value: Option<f64>,
    #[diesel(sql_type = Nullable<Double>)]
    target_value: Option<f64>,
    #[diesel(sql_type = Nullable<Double>)]
    start_value: Option<f64>,
    #[diesel(sql_type = Nullable<Text>)]
    scoring_type: Option<String>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    key_result_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    objective_id: Option<Uuid>,
    #[diesel(sql_type = SqlUuid)]
    user_id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    org_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    branch_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    bot_id: Option<Uuid>,
    #[diesel(sql_type = Integer)]
    checkpoints: i32,
    #[diesel(sql_type = Nullable<BigInt>)]
    last_slot: Option<i64>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
    #[diesel(sql_type = Text)]
    schedule_mode: String,
    #[diesel(sql_type = Nullable<Text>)]
    cron: Option<String>,
    #[diesel(sql_type = Text)]
    cron_tz: String,
    #[diesel(sql_type = Integer)]
    failure_count: i32,
    #[diesel(sql_type = Integer)]
    max_failures: i32,
}

/// Key result scope needed to validate a real run at POST time.
#[derive(Debug, QueryableByName)]
pub struct KeyResultTenancy {
    #[diesel(sql_type = SqlUuid)]
    pub org_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub branch_id: Uuid,
}

/// Loads one run joined with its key result. `None` when the run is gone.
pub fn load_run_slot(conn: &mut PgConnection, id: &str) -> Result<Option<RunSlot>, String> {
    let row = diesel::sql_query(
        "SELECT r.id::text AS id, r.status, r.mode, r.program_ref, r.auto_check_in, \
                r.interval_seconds, r.timeout_seconds, \
                r.step_value::double precision AS step_value, \
                r.last_value::double precision AS last_value, \
                k.current_value::double precision AS current_value, \
                k.start_value::double precision AS start_value, \
                k.target_value::double precision AS target_value, \
                k.scoring_type, \
                r.key_result_id, r.objective_id, r.user_id, k.org_id, k.branch_id, k.bot_id, \
                r.checkpoints, r.last_slot, r.created_at, r.schedule_mode, r.cron, \
                r.cron_tz, r.failure_count, r.max_failures \
         FROM goal_runs r LEFT JOIN okr_key_results k ON k.id = r.key_result_id \
         WHERE r.id = $1::uuid",
    )
    .bind::<diesel::sql_types::Text, _>(id)
    .get_result::<RunDbRow>(conn)
    .optional()
    .map_err(|error| format!("goal run load failed: {error}"))?;
    let Some(row) = row else {
        return Ok(None);
    };
    let program_ref = match row.program_ref.as_deref() {
        Some(raw) => match parse_program_ref(raw) {
            Ok(program) => Some(program),
            Err(error) => {
                log::warn!("goal run {} has an unusable program ref: {error:?}", row.id);
                None
            }
        },
        None => None,
    };
    let has_metric_source = match (row.org_id, row.branch_id, row.key_result_id) {
        (Some(org), Some(branch), Some(key_result)) => {
            load_metric_source(conn, org, branch, key_result)
                .map(|source| {
                    source
                        .map(|source| automatable(source.kind))
                        .unwrap_or(false)
                })
                .unwrap_or(false)
        }
        _ => false,
    };
    let mode = RunMode::parse_label(&row.mode).ok_or_else(|| {
        format!(
            "goal run {} has unsupported mode {:?}; refusing to execute",
            row.id, row.mode
        )
    })?;
    Ok(Some(RunSlot {
        id: row.id,
        status: row.status,
        mode,
        program_ref,
        auto_check_in: row.auto_check_in,
        interval_seconds: u64::try_from(row.interval_seconds.max(1)).unwrap_or(1),
        timeout_seconds: clamp_timeout(
            u64::try_from(row.timeout_seconds.max(1)).unwrap_or(DEFAULT_TIMEOUT_SECS),
        ),
        step_value: row.step_value,
        last_value: row.last_value,
        current_value: row.current_value,
        start_value: row.start_value,
        target_value: row.target_value,
        scoring_type: row
            .scoring_type
            .as_deref()
            .map(super::scoring::ScoringType::from_label)
            .unwrap_or(super::scoring::ScoringType::Linear),
        key_result_id: row.key_result_id,
        objective_id: row.objective_id,
        user_id: row.user_id,
        org_id: row.org_id,
        branch_id: row.branch_id,
        bot_id: row.bot_id,
        has_metric_source,
        checkpoints: u32::try_from(row.checkpoints.max(0)).unwrap_or(0),
        last_slot: row.last_slot,
        schedule_mode: ScheduleMode::from_label(&row.schedule_mode),
        cron: row.cron,
        cron_tz: row.cron_tz,
        failure_count: u32::try_from(row.failure_count.max(0)).unwrap_or(0),
        max_failures: super::run_policy::clamp_max_failures(
            u32::try_from(row.max_failures.max(0))
                .unwrap_or(super::run_policy::DEFAULT_MAX_FAILURES),
        ),
        created_at: row.created_at,
    }))
}

/// Claims `slot` in one statement and opens its ledger row in the same
/// transaction. `false` means the slot is not new (or the run is no longer
/// running); no ledger row is written in that case.
pub fn claim_run_slot(
    conn: &mut PgConnection,
    id: &str,
    slot: i64,
    now: DateTime<Utc>,
) -> Result<bool, String> {
    #[derive(Debug, QueryableByName)]
    struct ClaimedRow {
        #[diesel(sql_type = SqlUuid)]
        claimed: Uuid,
    }
    conn.transaction::<bool, diesel::result::Error, _>(|conn| {
        let claimed = diesel::sql_query(
            "UPDATE goal_runs \
                SET last_slot = $2, last_run_at = $3, updated_at = NOW() \
              WHERE id = $1::uuid AND status = 'running' \
                AND (last_slot IS NULL OR last_slot < $2) \
              RETURNING id AS claimed",
        )
        .bind::<diesel::sql_types::Text, _>(id)
        .bind::<BigInt, _>(slot)
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .get_result::<ClaimedRow>(conn)
        .optional()?;
        let Some(row) = claimed else {
            return Ok(false);
        };
        begin_checkpoint(conn, row.claimed, slot, now)?;
        Ok(true)
    })
    .map_err(|error| format!("goal run slot claim failed: {error}"))
}

/// Persists one checkpoint. A failure never touches a key result; a success
/// writes a check-in only when the engine demanded one. The ledger row of the
/// claimed slot is finished first: a slot that was already recorded is a no-op,
/// so a duplicate tick can never write a second check-in.
pub fn record_run_slot(
    conn: &mut PgConnection,
    run: &RunSlot,
    slot: i64,
    outcome: &SlotOutcome,
) -> Result<(), String> {
    let mut status = outcome.status;
    let mut reason = outcome.reason.clone();
    let next_checkpoints = run.checkpoints.saturating_add(1);
    if status == "running"
        && !outcome.failed
        && next_checkpoints >= super::run_policy::MAX_CHECKPOINTS
    {
        // The hard attempt budget pauses tracking; it must never mark a goal
        // with an unreached target as completed.
        status = "paused";
        reason = Some(super::run_policy::REASON_CHECKPOINT_BUDGET.to_string());
    }
    let output = truncate_output(&outcome.output, DEFAULT_OUTPUT_CAP);
    let run_id = run.id.clone();
    let check_in = match (
        outcome.value,
        outcome.checkin_source,
        run.key_result_id,
        run.org_id,
        run.branch_id,
        run.bot_id,
    ) {
        (Some(value), Some(source), Some(key_result), Some(org), Some(branch), Some(bot)) => {
            Some((value, source, key_result, org, branch, bot))
        }
        _ => None,
    };
    conn.transaction::<(), diesel::result::Error, _>(|conn| {
        let Some(duration_ms) = finish_checkpoint(conn, &run_id, slot, outcome)? else {
            // Another writer finished this slot first: nothing to apply.
            log::warn!("goal run {run_id} slot {slot} was already recorded");
            return Ok(());
        };
        note_checkpoint(conn, run, slot, outcome, Some(duration_ms))?;
        // #3249 — an archived objective is frozen. The checkpoint is still
        // recorded (history), but no auto check-in is written and the run is
        // paused with `objective_archived` instead of moving a read-only key
        // result. Restoring the objective lets the operator resume it.
        let archived = match run.key_result_id {
            Some(key_result) => objective_archived(conn, key_result)?,
            None => false,
        };
        if let Some((value, source, key_result, org, branch, bot)) = check_in {
            if archived {
                log::warn!("goal run {run_id}: objective archived, check-in skipped");
            } else {
                write_check_in(conn, run, (org, branch, bot), key_result, value, source, slot)?;
                if let Some(objective_id) = run.objective_id {
                    let _ = super::recompute_objective(
                        conn,
                        &super::GradeContext {
                            org_id: org,
                            branch_id: branch,
                            user_id: run.user_id,
                            today: Utc::now().date_naive(),
                        },
                        objective_id,
                    )?;
                }
            }
        }
        let now = Utc::now();
        let next_due = run.next_due_at(now);
        diesel::sql_query(
            // A checkpoint that was in flight when the operator paused or
            // stopped the run must not resurrect it: the status and reason only
            // change while the row is still `running`. The failure count is the
            // new streak (`Some(0)` after a success); `NULL` leaves it alone.
            "UPDATE goal_runs \
                SET checkpoints = $2, last_value = COALESCE($3, last_value), \
                    status = CASE WHEN status = 'running' THEN $4 ELSE status END, \
                    reason = CASE WHEN status = 'running' THEN $5 ELSE reason END, \
                    last_output = $6, failure_count = COALESCE($7, failure_count), \
                    next_checkpoint_at = COALESCE($8, next_checkpoint_at), \
                    updated_at = NOW() \
              WHERE id = $1::uuid",
        )
        .bind::<diesel::sql_types::Text, _>(&run_id)
        .bind::<Integer, _>(i32::try_from(next_checkpoints).unwrap_or(i32::MAX))
        .bind::<Nullable<Double>, _>(outcome.value)
        .bind::<Text, _>(if archived { "paused" } else { status })
        .bind::<Nullable<Text>, _>(if archived {
            Some(REASON_OBJECTIVE_ARCHIVED.to_string())
        } else {
            reason
        })
        .bind::<Nullable<Text>, _>(output)
        .bind::<Nullable<Integer>, _>(
            outcome
                .failure_count
                .map(|count| i32::try_from(count).unwrap_or(i32::MAX)),
        )
        .bind::<Nullable<diesel::sql_types::Timestamptz>, _>(next_due)
        .execute(conn)?;
        // #3222 — the failure-limit pause also escalates: one alert for the
        // key-result owner plus one human task, in a savepoint so a broken
        // escalation can never discard the recorded pause itself.
        if super::run_failure::failure_notice(run, outcome, slot).is_some() {
            let escalated = conn
                .transaction::<Option<Uuid>, diesel::result::Error, _>(|conn| {
                    super::run_failure::record_failure_notice(conn, run, slot, outcome)
                });
            match escalated {
                Ok(Some(task_id)) => log::info!(
                    "goal run {run_id} paused at the failure limit; escalation task {task_id}"
                ),
                Ok(None) => {}
                Err(error) => log::error!(
                    "goal run {run_id} failure escalation failed: {error}"
                ),
            }
        }
        Ok(())
    })
    .map_err(|error| format!("goal run record failed: {error}"))
}

/// Ledger rows of one run, newest first.
pub fn run_checkpoints(
    conn: &mut PgConnection,
    run_id: &str,
    limit: i64,
) -> Result<Vec<CheckpointEntry>, String> {
    load_checkpoints(conn, run_id, limit)
}

/// Scope of a key result, for POST-time validation.
pub fn key_result_tenancy(
    conn: &mut PgConnection,
    key_result: Uuid,
) -> Result<Option<KeyResultTenancy>, String> {
    diesel::sql_query("SELECT org_id, branch_id FROM okr_key_results WHERE id = $1")
        .bind::<SqlUuid, _>(key_result)
        .get_result::<KeyResultTenancy>(conn)
        .optional()
        .map_err(|error| format!("key result scope read failed: {error}"))
}

/// Id of the run that currently holds the `running` slot of a key result
/// (#3225). At most one row may hold it; the partial unique index enforces the
/// same rule in the database.
pub fn running_run_for_key_result(
    conn: &mut PgConnection,
    key_result: Uuid,
) -> Result<Option<String>, String> {
    #[derive(Debug, QueryableByName)]
    struct RunIdRow {
        #[diesel(sql_type = Text)]
        id: String,
    }
    diesel::sql_query(
        "SELECT id::text AS id FROM goal_runs \
          WHERE key_result_id = $1 AND status = 'running' LIMIT 1",
    )
    .bind::<SqlUuid, _>(key_result)
    .get_result::<RunIdRow>(conn)
    .optional()
    .map(|row| row.map(|row| row.id))
    .map_err(|error| format!("running goal run lookup failed: {error}"))
}

/// True when a key result already carries a metric source (#3216). A run over
/// such a key result needs no `program_ref`.
pub fn key_result_has_source(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result: Uuid,
) -> bool {
    load_metric_source(conn, org_id, branch_id, key_result)
        .map(|source| {
            source
                .map(|source| automatable(source.kind))
                .unwrap_or(false)
        })
        .unwrap_or(false)
}

/// A manual source means "a human files check-ins", so it is not work a run can
/// do. Sheet/API-command sources are accepted by the API but not wired yet, so
/// only the read-only SQL source authorizes a run today.
fn automatable(kind: SourceKind) -> bool {
    kind.is_resolvable() && !matches!(kind, SourceKind::Manual)
}

/// Resolves a stored metric source to the number a checkpoint records.
pub fn resolve_metric_source_value(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result: Uuid,
) -> Result<f64, String> {
    let source = load_metric_source(conn, org_id, branch_id, key_result)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "source_not_configured".to_string())?;
    resolve_source_for(conn, &source)
}

fn resolve_source_for(conn: &mut PgConnection, source: &MetricSource) -> Result<f64, String> {
    if !automatable(source.kind) {
        // Sheet and API-command sources are accepted by the API but not wired.
        return Err("source_kind_unsupported".to_string());
    }
    resolve_source(conn, source).map_err(|error| error.as_str().to_string())
}
