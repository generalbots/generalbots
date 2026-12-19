//! One checkpoint of a goal run (#3223).
//!
//! This is the state machine the background runner and `POST /runs/:id/tick`
//! both execute:
//!
//! 1. **Load** the run. A run that is not `running` is skipped without work.
//! 2. **Claim the scheduled slot.** The claim is one atomic conditional update
//!    (`last_slot < slot`), so a second tick of the same slot returns
//!    [`SlotReport::Skipped`] and can never write a duplicate check-in.
//! 3. **Do the work.** A real run executes its program or resolves its metric
//!    source, bounded by [`clamp_timeout`]; a demo run applies `step_value`
//!    only when the demo flag is on.
//! 4. **Record** the outcome. A failure stores `status=failed` and a reason and
//!    leaves the key result alone. A success writes a check-in only when the
//!    run has `auto_check_in` **and** the work reported a value — the runner
//!    never invents a number.
//!
//! The database and the program execution are injected
//! ([`RunStore`] / [`RunWork`]) so this module has no I/O of its own and every
//! branch is covered by tests with fakes.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::goal_schedule::{Cadence, ScheduleMode};
use super::scoring::ScoringType;
use super::run_policy::{
    clamp_timeout, next_value, parse_outcome_value, truncate_output, FailureBudget,
    ProgramRef, RunMode, CHECKIN_SOURCE_AUTO, CHECKIN_SOURCE_DEMO, DEFAULT_OUTPUT_CAP,
    MAX_CHECKPOINTS, REASON_CHECKPOINT_BUDGET, REASON_DEMO_DISABLED, REASON_DUPLICATE_SLOT,
    REASON_FAILURE_LIMIT, REASON_NOT_DUE, REASON_NOT_RUNNING, REASON_NO_PROGRAM, REASON_NO_TARGET,
    REASON_PROGRAM_FAILED, REASON_RUN_TIMEOUT,
};

/// Snapshot of a run needed to execute one checkpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct RunSlot {
    pub id: String,
    pub status: String,
    pub mode: RunMode,
    pub program_ref: Option<ProgramRef>,
    pub auto_check_in: bool,
    pub interval_seconds: u64,
    pub timeout_seconds: u64,
    pub step_value: f64,
    pub last_value: Option<f64>,
    pub current_value: Option<f64>,
    pub start_value: Option<f64>,
    pub target_value: Option<f64>,
    pub scoring_type: ScoringType,
    pub key_result_id: Option<Uuid>,
    /// Parent objective, carried so the ledger's activity entry can name it.
    pub objective_id: Option<Uuid>,
    pub user_id: Uuid,
    pub org_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub bot_id: Option<Uuid>,
    pub has_metric_source: bool,
    pub checkpoints: u32,
    pub last_slot: Option<i64>,
    /// #3225: how the run is scheduled and how often it may fail.
    pub schedule_mode: ScheduleMode,
    pub cron: Option<String>,
    pub cron_tz: String,
    pub failure_count: u32,
    pub max_failures: u32,
    pub created_at: DateTime<Utc>,
}

impl RunSlot {
    /// The stored schedule, parsed. A stored expression that no longer parses
    /// is a hard error: guessing would fire the run at the wrong time.
    pub fn cadence(&self) -> Result<Cadence, String> {
        Cadence::new(
            self.schedule_mode,
            self.interval_seconds,
            self.cron.as_deref(),
            Some(self.cron_tz.as_str()),
        )
        .map_err(|error| error.code().to_string())
    }

    /// Slot this tick may claim. `Ok(None)` means there is nothing new to run
    /// (an interval run is always due). `Err` means the stored schedule is
    /// unusable ([`CronError::code`]).
    pub fn due_slot(&self, now: DateTime<Utc>) -> Result<Option<i64>, String> {
        let cadence = self.cadence()?;
        Ok(cadence.due_slot(now, self.last_slot, self.created_at))
    }

    /// Most recent cron occurrence at or before `now`. Used only to tell a
    /// duplicate tick ("this occurrence already ran") from an early tick.
    #[must_use]
    pub fn latest_due_slot(&self, now: DateTime<Utc>) -> Option<i64> {
        let cadence = self.cadence().ok()?;
        cadence
            .latest_due(now, self.created_at)
            .map(|next| next.timestamp())
    }

    /// Whether a measured value reached the target under this run's scoring
    /// semantics (direction aware and using the unrounded attainment).
    #[must_use]
    pub fn reached_target(&self, value: f64) -> bool {
        match self.target_value {
            Some(target) => {
                // Without a stored baseline, fall back to the target (zero span)
                // instead of 0.0: for an inverse goal 0 -> 30 would otherwise
                // mark a halfway reading of 45 as already complete.
                let start = self.start_value.unwrap_or(target);
                super::scoring::key_result_reached(self.scoring_type, start, target, value)
            }
            None => false,
        }
    }

    /// When the next checkpoint should be attempted, for `next_checkpoint_at`.
    #[must_use]
    pub fn next_due_at(&self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        match self.cadence().ok()? {
            Cadence::Interval(seconds) => {
                let seconds = i64::try_from(seconds).ok()?;
                Some(now + chrono::Duration::seconds(seconds))
            }
            Cadence::Cron { expr, tz } => expr.next_fire(tz, now),
        }
    }
}

/// What the injected work reports for one checkpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkOutcome {
    pub ok: bool,
    /// Machine code when `ok` is false (`program_failed`, `run_timeout`, …).
    pub code: Option<String>,
    pub output: String,
    /// Number the work measured, when it reported one.
    pub value: Option<f64>,
}

impl WorkOutcome {
    #[must_use]
    pub fn success(output: String, value: Option<f64>) -> Self {
        Self {
            ok: true,
            code: None,
            output,
            value,
        }
    }

    #[must_use]
    pub fn failure(code: &str, output: String) -> Self {
        Self {
            ok: false,
            code: Some(code.to_string()),
            output,
            value: None,
        }
    }
}

/// What the store persists for one checkpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct SlotOutcome {
    /// Run status after the attempt: `running`, `completed` or `paused`.
    /// A failed attempt below the budget stays `running` so the next scheduled
    /// slot retries it (#3226).
    pub status: &'static str,
    /// The attempt itself failed (program error, timeout, missing value).
    /// The key result is never touched by a failed attempt.
    pub failed: bool,
    pub reason: Option<String>,
    pub value: Option<f64>,
    /// `Some("auto")` / `Some("demo")` when a check-in must be written.
    pub checkin_source: Option<&'static str>,
    pub output: String,
    /// New consecutive-failure count (`Some(0)` resets after a success).
    pub failure_count: Option<u32>,
}

impl Default for SlotOutcome {
    fn default() -> Self {
        Self {
            status: "running",
            failed: false,
            reason: None,
            value: None,
            checkin_source: None,
            output: String::new(),
            failure_count: None,
        }
    }
}

/// Result of one checkpoint attempt.
#[derive(Debug, Clone, PartialEq)]
pub enum SlotReport {
    /// Nothing ran: the run is not running, or this slot was already claimed.
    Skipped { status: String, reason: String },
    /// Work ran and the run moved (or recorded a result without moving a KR).
    Recorded(SlotOutcome),
    /// Work failed; the run is `failed` and the key result is untouched.
    Failed(SlotOutcome),
}

impl SlotReport {
    #[must_use]
    pub fn outcome(&self) -> Option<&SlotOutcome> {
        match self {
            Self::Skipped { .. } => None,
            Self::Recorded(outcome) | Self::Failed(outcome) => Some(outcome),
        }
    }
}

/// Persistence the engine needs. Implemented over PostgreSQL in
/// `run_store.rs` and faked in the tests.
#[async_trait]
pub trait RunStore: Send + Sync {
    async fn load_run(&self, id: &str) -> Result<Option<RunSlot>, String>;
    /// Atomically claims `slot` and opens its ledger row; `false` means another
    /// tick already ran it.
    async fn claim_slot(&self, id: &str, slot: i64) -> Result<bool, String>;
    /// Finishes the ledger row of `slot` and applies the outcome. Idempotent:
    /// an already finished slot is a no-op, so it cannot write a second
    /// check-in.
    async fn record(&self, run: &RunSlot, slot: i64, outcome: &SlotOutcome) -> Result<(), String>;
    /// Ledger rows of one run, newest first (restart-safe: they come from the
    /// database, not from this process).
    async fn list_checkpoints(
        &self,
        run_id: &str,
        limit: i64,
    ) -> Result<Vec<super::run_ledger::CheckpointEntry>, String>;
}

/// Execution of the run's real work. Implemented in botserver on top of the
/// `.gbdialog` tool runner and the metric-source resolver.
#[async_trait]
pub trait RunWork: Send + Sync {
    async fn execute_program(&self, program: &ProgramRef) -> WorkOutcome;
    async fn resolve_metric_source(&self) -> WorkOutcome;
}

/// Runs one checkpoint of `run_id` at `now`.
///
/// `demo_allowed` is the resolved demo flag: a demo run refuses to simulate
/// when it is `false`, and a real run never consults it.
pub async fn execute_slot<S, W>(
    store: &S,
    work: &W,
    run_id: &str,
    now: DateTime<Utc>,
    demo_allowed: bool,
) -> Result<SlotReport, String>
where
    S: RunStore,
    W: RunWork,
{
    let run = match store.load_run(run_id).await? {
        Some(run) => run,
        None => return Err(format!("goal run not found: {run_id}")),
    };
    if run.status != "running" {
        return Ok(SlotReport::Skipped {
            status: run.status.clone(),
            reason: REASON_NOT_RUNNING.to_string(),
        });
    }
    let slot = match run.due_slot(now) {
        Ok(Some(slot)) => slot,
        Ok(None) => {
            // A cron tick can be early, or repeat the occurrence that already
            // ran. The latter is a duplicate slot and must never look like new
            // work (the ledger/check-in guarantee starts at the claim).
            let duplicate = match run.last_slot {
                Some(last) if last > now.timestamp() => true,
                Some(last) => run.latest_due_slot(now) == Some(last),
                None => false,
            };
            let reason = if duplicate {
                REASON_DUPLICATE_SLOT
            } else {
                REASON_NOT_DUE
            };
            return Ok(SlotReport::Skipped {
                status: run.status.clone(),
                reason: reason.to_string(),
            });
        }
        Err(error) => return Err(format!("goal run schedule is unusable: {error}")),
    };
    if !store.claim_slot(&run.id, slot).await? {
        return Ok(SlotReport::Skipped {
            status: run.status.clone(),
            reason: REASON_DUPLICATE_SLOT.to_string(),
        });
    }
    let outcome = match run.mode {
        RunMode::Demo => demo_outcome(&run, demo_allowed),
        RunMode::Real => real_outcome(&run, work).await,
    };
    let outcome = apply_failure_policy(&run, outcome);
    store.record(&run, slot, &outcome).await?;
    if outcome.failed {
        Ok(SlotReport::Failed(outcome))
    } else {
        Ok(SlotReport::Recorded(outcome))
    }
}

/// Counts consecutive failures (#3226). A failure below `max_failures` leaves
/// the run `running` so the next scheduled slot retries it — the schedule is
/// the backoff, so retries are bounded by time and by the budget. The attempt
/// that reaches the budget pauses the run instead of retrying forever, and a
/// success resets the streak. The key result is never touched here: only a
/// value-bearing success writes a check-in.
fn apply_failure_policy(run: &RunSlot, mut outcome: SlotOutcome) -> SlotOutcome {
    if !outcome.failed {
        outcome.failure_count = Some(0);
        return outcome;
    }
    let budget = FailureBudget::new(run.failure_count, run.max_failures);
    let after = budget.after_failure();
    outcome.failure_count = Some(after.failures);
    if after.exhausted() {
        outcome.status = "paused";
        outcome.reason = Some(REASON_FAILURE_LIMIT.to_string());
    } else if run.checkpoints.saturating_add(1) >= MAX_CHECKPOINTS {
        // No attempt budget left to retry in: pause rather than leaving a
        // `running` row no runner will tick again.
        outcome.status = "paused";
        outcome.reason = Some(REASON_CHECKPOINT_BUDGET.to_string());
    } else {
        outcome.status = "running";
    }
    outcome
}

/// Demo checkpoint: fixed-step arithmetic, flagged as demo provenance.
fn demo_outcome(run: &RunSlot, demo_allowed: bool) -> SlotOutcome {
    if !demo_allowed {
        return failed(REASON_DEMO_DISABLED, String::new());
    }
    let Some(target) = run.target_value else {
        return failed(REASON_NO_TARGET, "demo run has no target value".to_string());
    };
    let current = run
        .last_value
        .or(run.current_value)
        .or(run.start_value)
        .unwrap_or(0.0);
    let value = if matches!(run.scoring_type, ScoringType::Inverse) {
        next_lower_value(current, target, run.step_value)
    } else {
        next_value(current, target, run.step_value)
    };
    let status = if run.reached_target(value) {
        "completed"
    } else {
        "running"
    };
    SlotOutcome {
        status,
        failed: false,
        reason: None,
        value: Some(value),
        checkin_source: Some(CHECKIN_SOURCE_DEMO),
        output: truncate_output(
            &format!("demo step: {current} -> {value}"),
            DEFAULT_OUTPUT_CAP,
        ),
        failure_count: None,
    }
}

/// Real checkpoint: run the program or resolve the metric source, bounded in
/// time. Never invents a value.
async fn real_outcome<W: RunWork>(run: &RunSlot, work: &W) -> SlotOutcome {
    let timeout = std::time::Duration::from_secs(clamp_timeout(run.timeout_seconds));
    let result = match &run.program_ref {
        Some(program) => match tokio::time::timeout(timeout, work.execute_program(program)).await {
            Ok(outcome) => outcome,
            Err(_) => WorkOutcome::failure(REASON_RUN_TIMEOUT, String::new()),
        },
        None if run.has_metric_source => {
            match tokio::time::timeout(timeout, work.resolve_metric_source()).await {
                Ok(outcome) => outcome,
                Err(_) => WorkOutcome::failure(REASON_RUN_TIMEOUT, String::new()),
            }
        }
        None => return failed(REASON_NO_PROGRAM, String::new()),
    };
    if !result.ok {
        let code = result.code.as_deref().unwrap_or(REASON_PROGRAM_FAILED);
        return failed(code, result.output);
    }
    let value = result.value.or_else(|| parse_outcome_value(&result.output));
    let checkin_source = if run.auto_check_in && run.key_result_id.is_some() && value.is_some() {
        Some(CHECKIN_SOURCE_AUTO)
    } else {
        None
    };
    // Missing evidence never completes a run: with no measured value the run
    // stays running and the next scheduled tick measures again. Direction and
    // unrounded attainment come from the shared scoring rules.
    let status = match value {
        Some(value) if run.reached_target(value) => "completed",
        _ => "running",
    };
    SlotOutcome {
        status,
        failed: false,
        reason: None,
        value,
        checkin_source,
        output: truncate_output(&result.output, DEFAULT_OUTPUT_CAP),
        failure_count: None,
    }
}

/// Demo-only mirror of `next_value` for lower-is-better goals.
fn next_lower_value(current: f64, target: f64, step: f64) -> f64 {
    if !current.is_finite() || !target.is_finite() || !step.is_finite() || step <= 0.0 {
        return current;
    }
    if current <= target {
        return target;
    }
    let next = current - step;
    if next <= target {
        target
    } else {
        next
    }
}

fn failed(reason: &str, output: String) -> SlotOutcome {
    SlotOutcome {
        status: "running",
        failed: true,
        reason: Some(reason.to_string()),
        value: None,
        checkin_source: None,
        output: truncate_output(&output, DEFAULT_OUTPUT_CAP),
        failure_count: None,
    }
}
