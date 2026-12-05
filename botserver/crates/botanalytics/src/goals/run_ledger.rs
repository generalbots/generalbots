//! Checkpoint ledger types (#3226).
//!
//! One row per scheduled slot a run actually attempts. The row is opened when
//! the slot is claimed, closed when the attempt is recorded, and carries the
//! attempt's outcome, machine reason, output excerpt and reported value. The
//! ledger lives in `goal_run_checkpoints` (migration `6.9.21`), not in memory:
//! a restart of the process must not lose the history of what the run did.
//!
//! This module is I/O-free so the outcome vocabulary, the page bounds and the
//! retry budget are covered by executed tests (`run_ledger_tests.rs`).

use chrono::{DateTime, Utc};

use super::run_policy::{clamp_max_failures, FailureBudget};

/// A claimed slot that is still executing (or was interrupted by a crash).
pub const LEDGER_RUNNING: &str = "running";
/// The attempt finished and reported its result (with or without a value).
pub const LEDGER_SUCCEEDED: &str = "succeeded";
/// The attempt failed; the run retries at the next scheduled slot.
pub const LEDGER_FAILED: &str = "failed";
/// The attempt failed and the run hit its consecutive-failure budget.
pub const LEDGER_PAUSED: &str = "paused";
/// The process died between claim and record; closed by the next claim.
pub const LEDGER_INTERRUPTED: &str = "interrupted";

/// Page used when the caller sends no limit.
pub const DEFAULT_CHECKPOINT_PAGE: i64 = 50;
/// Hard cap so one request cannot scan an unbounded run history.
pub const MAX_CHECKPOINT_PAGE: i64 = 200;

/// One ledger row. `finished_at`/`duration_ms` are `None` while the attempt is
/// in flight or was interrupted.
#[derive(Debug, Clone, PartialEq, serde::Serialize, diesel::QueryableByName)]
pub struct CheckpointEntry {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    pub slot: i64,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub started_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    pub finished_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub outcome: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub reason: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub output: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Double>)]
    pub value: Option<f64>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub checkin_source: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::BigInt>)]
    pub duration_ms: Option<i64>,
}

impl CheckpointEntry {
    /// True when the attempt produced the run's value. A success without a
    /// value still counts as an executed slot, just not as a check-in.
    #[must_use]
    pub fn recorded_a_value(&self) -> bool {
        self.outcome == LEDGER_SUCCEEDED && self.value.is_some()
    }
}

/// Clamps the requested page size to 1..=`MAX_CHECKPOINT_PAGE`.
#[must_use]
pub fn checkpoint_page(limit: Option<i64>) -> i64 {
    limit
        .unwrap_or(DEFAULT_CHECKPOINT_PAGE)
        .clamp(1, MAX_CHECKPOINT_PAGE)
}

/// Ledger outcome for a finished attempt. A pause is a failed attempt that also
/// exhausted the run's budget, so it keeps its own label.
#[must_use]
pub fn ledger_outcome(failed: bool, status: &str) -> &'static str {
    if !failed {
        return LEDGER_SUCCEEDED;
    }
    if status == "paused" {
        return LEDGER_PAUSED;
    }
    LEDGER_FAILED
}

/// Retry budget of a run: how many consecutive failures it may record before
/// the next one pauses it. Shared by the engine, the store and the API so the
/// three never disagree on the counter.
#[must_use]
pub fn retry_budget(failure_count: u32, max_failures: u32) -> FailureBudget {
    FailureBudget::new(failure_count, clamp_max_failures(max_failures))
}
