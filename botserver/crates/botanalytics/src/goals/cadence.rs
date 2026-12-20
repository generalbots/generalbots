//! #4221 — one cadence evaluator for alerts, digest, dashboard and review.
//!
//! The three reads used to disagree: the review required both a past due date
//! and stale evidence, the digest measured days since evidence or creation, and
//! alerts added a hidden pace condition. This module is the single place that
//! turns a key result snapshot and a fixed clock into explicit reasons:
//! evidence age, pace, missed deadline, failed automation, pending approval
//! and open work. Every consumer reads these same flags, so a result due next
//! month with a 15-day-old reading is visible everywhere at a 14-day cadence.

use super::metric_pace::{derive_pace, PaceStatus};
use chrono::{DateTime, NaiveDate, Utc};

/// Default check-in cadence in days; an explicit branch rule may override it.
pub(crate) const DEFAULT_CADENCE_DAYS: i64 = 14;

/// An open task is ordinary work in progress, never an approval.
pub(crate) const CATEGORY_PENDING_TASK: &str = "pending_task";
pub(crate) const CATEGORY_PENDING_APPROVAL: &str = "pending_approval";
pub(crate) const CATEGORY_FAILED_AUTOMATION: &str = "failed_automation";
pub(crate) const CATEGORY_OVERDUE_CHECK_IN: &str = "overdue_check_in";
pub(crate) const CATEGORY_MISSING_DATA: &str = "missing_data";
pub(crate) const CATEGORY_MISSED_DEADLINE: &str = "missed_deadline";
pub(crate) const CATEGORY_BEHIND_PACE: &str = "behind_pace";
pub(crate) const CATEGORY_OFF_TRACK: &str = "off_track";

/// Everything the cadence contract reads. The pure struct keeps the evaluator
/// independent from SQL rows and from the wall clock (tests pass a fixed day).
#[derive(Debug, Clone, Copy)]
pub(crate) struct CadenceInput<'a> {
    pub today: NaiveDate,
    pub status: &'a str,
    pub objective_status: Option<&'a str>,
    pub start_value: f64,
    pub target_value: f64,
    pub current_value: f64,
    pub due_date: Option<NaiveDate>,
    pub period_start: Option<NaiveDate>,
    pub period_end: Option<NaiveDate>,
    pub last_evidence_on: Option<NaiveDate>,
    pub last_evidence_at: Option<DateTime<Utc>>,
    pub created_on: NaiveDate,
    pub threshold_days: i64,
    pub run_status: Option<&'a str>,
    pub run_reason: Option<&'a str>,
    pub last_run_at: Option<DateTime<Utc>>,
    pub auto_check_in: Option<bool>,
    pub has_open_task: bool,
}

/// Explicit dimensions of one key result at one fixed clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CadenceEvaluation {
    /// Days since the last evidence (or creation when no evidence exists).
    pub evidence_age_days: i64,
    pub evidence_stale: bool,
    pub missing_evidence: bool,
    pub behind_pace: bool,
    pub missed_deadline: bool,
    pub failed_automation: bool,
    pub pending_approval: bool,
    pub pending_task: bool,
    pub off_track: bool,
    /// Machine reasons, deduplicated, in rendering order.
    pub categories: Vec<&'static str>,
}

impl CadenceEvaluation {
    pub(crate) fn is_actionable(&self) -> bool {
        !self.categories.is_empty()
    }

    #[cfg(test)]
    pub(crate) fn has(&self, category: &str) -> bool {
        self.categories.iter().any(|entry| *entry == category)
    }
}

pub(crate) fn is_closed_status(status: &str) -> bool {
    matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "completed" | "done" | "cancelled" | "canceled"
    )
}

/// Whether a status is "behind" according to its stored label or derived pace.
fn stored_behind(status: &str) -> bool {
    matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "at_risk" | "off_track" | "behind"
    )
}

/// Evaluate one key result against the cadence contract at `input.today`.
pub(crate) fn evaluate_cadence(input: &CadenceInput<'_>) -> CadenceEvaluation {
    let closed = is_closed_status(input.status);
    let threshold = input.threshold_days.max(1);
    let reference = input.last_evidence_on.unwrap_or(input.created_on);
    let evidence_age_days = input
        .today
        .signed_duration_since(reference)
        .num_days()
        .max(0);
    let missing_evidence = input.last_evidence_on.is_none() && !closed;
    let evidence_stale = !closed && evidence_age_days >= threshold;
    let missed_deadline = !closed && input.due_date.is_some_and(|due| due < input.today);

    let pace = derive_pace(
        input.period_start,
        input.period_end,
        input.start_value,
        input.target_value,
        input.current_value,
        input.today,
    );
    let pace_off_track = pace
        .as_ref()
        .is_some_and(|pace| matches!(pace.status, PaceStatus::OffTrack | PaceStatus::AtRisk));
    let behind_pace = !closed && (pace_off_track || stored_behind(input.status));
    let off_track = !closed
        && (input.status.eq_ignore_ascii_case("at_risk")
            || input
                .objective_status
                .is_some_and(|status| status.eq_ignore_ascii_case("at_risk")));

    let failure = input.run_status == Some("failed");
    let failure_pause =
        input.run_status == Some("paused") && input.run_reason == Some("failure_limit");
    let failed_automation = failure || failure_pause;
    let auto = input.auto_check_in == Some(true);
    let reviewed_after_run = match (input.last_evidence_at, input.last_run_at) {
        (Some(evidence), Some(run)) => evidence >= run,
        _ => false,
    };
    let pending_approval = !auto
        && input.last_run_at.is_some()
        && !failure
        && !failure_pause
        && !reviewed_after_run
        && input.run_status != Some("stopped");
    let pending_task = input.has_open_task;

    let mut categories = Vec::new();
    if failed_automation {
        categories.push(CATEGORY_FAILED_AUTOMATION);
    }
    if pending_approval {
        categories.push(CATEGORY_PENDING_APPROVAL);
    }
    if missed_deadline {
        categories.push(CATEGORY_MISSED_DEADLINE);
    }
    if pending_task {
        categories.push(CATEGORY_PENDING_TASK);
    }
    if evidence_stale {
        categories.push(CATEGORY_OVERDUE_CHECK_IN);
    }
    if behind_pace {
        categories.push(CATEGORY_BEHIND_PACE);
    }
    if off_track {
        categories.push(CATEGORY_OFF_TRACK);
    }
    if missing_evidence {
        categories.push(CATEGORY_MISSING_DATA);
    }

    CadenceEvaluation {
        evidence_age_days,
        evidence_stale,
        missing_evidence,
        behind_pace,
        missed_deadline,
        failed_automation,
        pending_approval,
        pending_task,
        off_track,
        categories,
    }
}

/// Severity rank of one review row: lower sorts first. Kept here so review,
/// briefing and alert ordering agree on which condition is most urgent.
pub(crate) fn severity(categories: &[&str]) -> u8 {
    if categories.contains(&CATEGORY_FAILED_AUTOMATION) {
        0
    } else if categories.contains(&CATEGORY_PENDING_APPROVAL) {
        1
    } else if categories.contains(&CATEGORY_MISSED_DEADLINE) {
        2
    } else if categories.contains(&CATEGORY_PENDING_TASK) {
        3
    } else if categories.contains(&CATEGORY_OVERDUE_CHECK_IN)
        || categories.contains(&CATEGORY_MISSING_DATA)
    {
        4
    } else if categories.contains(&CATEGORY_BEHIND_PACE)
        || categories.contains(&CATEGORY_OFF_TRACK)
    {
        5
    } else {
        6
    }
}

/// Primary action of one row. `Open result` stays distinct from `Check in`.
pub(crate) fn next_action(categories: &[&str]) -> &'static str {
    if categories.contains(&CATEGORY_PENDING_APPROVAL) {
        "review_outcome"
    } else if categories.contains(&CATEGORY_FAILED_AUTOMATION) {
        "fix_run"
    } else if categories.contains(&CATEGORY_PENDING_TASK) {
        "open_task"
    } else if categories.contains(&CATEGORY_OVERDUE_CHECK_IN)
        || categories.contains(&CATEGORY_MISSING_DATA)
        || categories.contains(&CATEGORY_MISSED_DEADLINE)
    {
        "check_in"
    } else {
        "review"
    }
}

#[cfg(test)]
#[path = "cadence_tests.rs"]
mod cadence_tests;
