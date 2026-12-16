//! Checkpoint policy for goal runs (#3223).
//!
//! A goal run may only move a key result through **work**: executing a
//! `.gbdialog` program or reading the metric source configured for the key
//! result (#3216). The fixed-step arithmetic that used to fabricate progress
//! (and the LLM-chosen step of #1706) is now reachable only when a run is
//! created in demo mode **and** the demo flag is on — the flag is off unless
//! [`DEMO_ENV`] is set, and no shipped `.product.*` file sets it.
//!
//! Everything here is dependency-free so the bounds, the slot predicate and
//! the output/value parsing are covered by executed tests
//! (`run_policy_tests.rs`).

use super::scoring::{key_result_reached, ScoringType};

/// Review code emitted for a historical run marked `completed` whose last
/// measurement never reached the target under its scoring semantics.
pub const REVIEW_REASON_SUSPECT_COMPLETION: &str = "suspect_completion";

/// Minimum/maximum automatic checkpoint interval (seconds).
pub const MIN_INTERVAL_SECS: u64 = 5;
pub const MAX_INTERVAL_SECS: u64 = 24 * 60 * 60;
/// Hard bound so a goal can never schedule an unbounded number of checkpoints.
pub const MAX_CHECKPOINTS: u32 = 200;

/// Failure policy bounds (#3225): after `max_failures` consecutive failed
/// checkpoints the run is paused instead of retrying forever.
pub const MIN_MAX_FAILURES: u32 = 1;
pub const MAX_MAX_FAILURES: u32 = 100;
pub const DEFAULT_MAX_FAILURES: u32 = 3;

/// Wall clock a single checkpoint's work may take when the run does not say.
pub const DEFAULT_TIMEOUT_SECS: u64 = 120;
/// Upper bound for one checkpoint: a stuck program never blocks the run forever.
pub const MAX_TIMEOUT_SECS: u64 = 600;
/// Output kept per checkpoint. The rest is dropped with a marker.
pub const DEFAULT_OUTPUT_CAP: usize = 4_000;

/// Environment switch that re-enables simulated progress. Default: off.
pub const DEMO_ENV: &str = "GB_GOALS_DEMO";

/// Why a checkpoint did not move a key result (machine codes; the API returns
/// the localized message and this code).
pub const REASON_NOT_RUNNING: &str = "not_running";
pub const REASON_DUPLICATE_SLOT: &str = "duplicate_slot";
pub const REASON_NO_PROGRAM: &str = "no_program";
pub const REASON_PROGRAM_FAILED: &str = "program_failed";
pub const REASON_RUN_TIMEOUT: &str = "run_timeout";
pub const REASON_DEMO_DISABLED: &str = "demo_disabled";
pub const REASON_NO_TARGET: &str = "no_target";
pub const REASON_SIMULATION_RETIRED: &str = "simulation_retired";
/// The run was paused because it reached its consecutive-failure budget.
pub const REASON_FAILURE_LIMIT: &str = "failure_limit";
/// The checkpoint budget ran out while the last attempts were failing.
pub const REASON_CHECKPOINT_BUDGET: &str = "checkpoint_budget";
/// A checkpoint was in flight when the process stopped; the next claim closes
/// its ledger row instead of leaving it open forever.
pub const REASON_INTERRUPTED: &str = "interrupted";
/// A cron tick arrived before the scheduled occurrence.
pub const REASON_NOT_DUE: &str = "not_due";

/// Check-in provenance written by the runner. `manual` is the default for a
/// human filing a check-in; the runner never uses it.
pub const CHECKIN_SOURCE_AUTO: &str = "auto";
pub const CHECKIN_SOURCE_DEMO: &str = "demo";

/// How a run produces its checkpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunMode {
    /// Program or metric source; the only mode that may move a real key result.
    Real,
    /// Fixed-step arithmetic behind [`DEMO_ENV`]. Never on in a shipped build.
    Demo,
}

impl RunMode {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Real => "real",
            Self::Demo => "demo",
        }
    }

    #[must_use]
    pub fn from_label(label: &str) -> Self {
        match label.trim().to_ascii_lowercase().as_str() {
            "demo" => Self::Demo,
            _ => Self::Real,
        }
    }

    /// Parses the persisted database label without silently upgrading unknown
    /// data to a real run. Callers loading stored rows should use this strict
    /// form and fail closed when the value is corrupt or from a newer schema.
    pub fn parse_label(label: &str) -> Option<Self> {
        // Persisted values are written by the schema as canonical lowercase
        // labels. Do not normalize corrupt values here: a value such as
        // ` DEMO ` or `REAL` must fail closed instead of being executed.
        match label {
            "real" => Some(Self::Real),
            "demo" => Some(Self::Demo),
            _ => None,
        }
    }
}

/// A program a run executes. Programs live in the bot's git-owned `.gbdialog`
/// (reform #1501/#1505), so the ref is a tool name, never a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramRef {
    pub name: String,
}

/// Why a `program_ref` is unusable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramRefError {
    /// Empty ref.
    Empty,
    /// A scheme other than `tool:` (no goals-private program store).
    Unsupported,
    /// A tool name with characters the work dir cannot carry.
    InvalidName,
}

/// Longest accepted tool name.
pub const MAX_PROGRAM_NAME_CHARS: usize = 64;

/// Parses `tool:<name>`. Only the bot's own `.gbdialog` tools are addressable.
pub fn parse_program_ref(raw: &str) -> Result<ProgramRef, ProgramRefError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ProgramRefError::Empty);
    }
    let name = trimmed
        .strip_prefix("tool:")
        .ok_or(ProgramRefError::Unsupported)?
        .trim();
    if name.is_empty() || name.chars().count() > MAX_PROGRAM_NAME_CHARS {
        return Err(ProgramRefError::InvalidName);
    }
    let valid = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !valid {
        return Err(ProgramRefError::InvalidName);
    }
    Ok(ProgramRef {
        name: name.to_string(),
    })
}

/// True when the demo flag value switches simulation on.
#[must_use]
pub fn demo_flag(value: Option<&str>) -> bool {
    match value {
        Some(value) => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "on" | "yes"
        ),
        None => false,
    }
}

/// The demo flag as configured for this process. Off when unset.
#[must_use]
pub fn demo_enabled() -> bool {
    demo_flag(std::env::var(DEMO_ENV).ok().as_deref())
}

/// Clamps a requested interval into the supported range.
#[must_use]
pub fn clamp_interval(seconds: u64) -> u64 {
    seconds.clamp(MIN_INTERVAL_SECS, MAX_INTERVAL_SECS)
}

/// Clamps a requested timeout into the supported range.
#[must_use]
pub fn clamp_timeout(seconds: u64) -> u64 {
    seconds.clamp(1, MAX_TIMEOUT_SECS)
}

/// Clamps a requested failure budget into the supported range.
#[must_use]
pub fn clamp_max_failures(failures: u32) -> u32 {
    failures.clamp(MIN_MAX_FAILURES, MAX_MAX_FAILURES)
}

/// Retry budget of a run (#3226): `max_failures` consecutive failures are
/// allowed, each retry happens at the next scheduled slot (the schedule is the
/// backoff), and the attempt that reaches the budget pauses the run. A success
/// resets the streak, so the next failure starts from one again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FailureBudget {
    /// Consecutive failures recorded so far.
    pub failures: u32,
    /// Consecutive failures allowed before the run pauses.
    pub max_failures: u32,
}

impl FailureBudget {
    #[must_use]
    pub fn new(failures: u32, max_failures: u32) -> Self {
        Self {
            failures,
            max_failures: clamp_max_failures(max_failures),
        }
    }

    /// The streak after one more failure.
    #[must_use]
    pub fn after_failure(self) -> Self {
        Self {
            failures: self.failures.saturating_add(1),
            max_failures: self.max_failures,
        }
    }

    /// The streak after a success.
    #[must_use]
    pub fn after_success(self) -> Self {
        Self {
            failures: 0,
            max_failures: self.max_failures,
        }
    }

    /// Retries left before the next failure pauses the run.
    #[must_use]
    pub fn retries_remaining(self) -> u32 {
        self.max_failures.saturating_sub(self.failures)
    }

    /// True when one more failure must pause the run.
    #[must_use]
    pub fn exhausted(self) -> bool {
        self.failures >= self.max_failures
    }
}

/// Scheduled slot a checkpoint belongs to. Two ticks inside the same interval
/// resolve to the same slot and therefore cannot both run.
#[must_use]
pub fn slot_for(now_unix: i64, interval_seconds: u64) -> i64 {
    if interval_seconds == 0 {
        return now_unix;
    }
    let interval = i64::try_from(interval_seconds).unwrap_or(i64::MAX);
    now_unix.div_euclid(interval.max(1))
}

/// Whether a slot is new for a run. The database applies the same predicate in
/// one atomic statement; keeping it here makes the rule testable.
#[must_use]
pub fn should_claim(last_slot: Option<i64>, slot: i64) -> bool {
    match last_slot {
        Some(last) => slot > last,
        None => true,
    }
}

/// Caps recorded output by characters (not bytes), marking where it was cut.
#[must_use]
pub fn truncate_output(output: &str, cap: usize) -> String {
    let cap = cap.max(1);
    if output.chars().count() <= cap {
        return output.to_string();
    }
    let mut kept: String = output.chars().take(cap).collect();
    kept.push('…');
    kept
}

/// Extracts the number a program reported: `{"value": 42}` (prose around the
/// JSON is tolerated) or a bare number. `None` when the output carries none —
/// the runner then records the run without touching the key result.
#[must_use]
pub fn parse_outcome_value(output: &str) -> Option<f64> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let (Some(start), Some(end)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if end > start {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&trimmed[start..=end]) {
                if let Some(number) = value.get("value").and_then(|value| value.as_f64()) {
                    return Some(number);
                }
            }
        }
    }
    trimmed.parse::<f64>().ok()
}

/// Advances `current` toward `target` by `step`, never overshooting.
///
/// Only demo mode calls this: a real run moves through work, never arithmetic.
#[must_use]
pub fn next_value(current: f64, target: f64, step: f64) -> f64 {
    if !current.is_finite() || !target.is_finite() || !step.is_finite() || step <= 0.0 {
        return current;
    }
    if current >= target {
        return target;
    }
    let next = current + step;
    if next >= target {
        target
    } else {
        next
    }
}

/// True when the value reached (or passed) its target.
#[must_use]
pub fn reached(current: f64, target: f64) -> bool {
    current >= target
}

/// Whether a stored `completed` run is suspect: its last measured value did
/// not actually reach the target. Flagged for owner review on read; never
/// restarted automatically.
#[must_use]
pub fn completion_is_suspect(
    status: &str,
    scoring_type: ScoringType,
    start_value: f64,
    target_value: Option<f64>,
    last_value: Option<f64>,
) -> bool {
    if status != "completed" {
        return false;
    }
    match (target_value, last_value) {
        (Some(target), Some(value)) => {
            !key_result_reached(scoring_type, start_value, target, value)
        }
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// Completion percentage of the key result, clamped to 0..=100.
#[must_use]
pub fn progress_percent(start: f64, target: f64, current: f64) -> u8 {
    if !start.is_finite() || !target.is_finite() || !current.is_finite() || target == start {
        return 100;
    }
    let ratio = (current - start) / (target - start);
    let percent = (ratio * 100.0).round();
    if percent <= 0.0 {
        return 0;
    }
    if percent >= 100.0 {
        return 100;
    }
    u8::try_from(percent as i64).unwrap_or(100)
}
