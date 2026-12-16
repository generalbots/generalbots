//! Status lifecycle and pace-derived grading (#3248).
//!
//! The lifecycle is `draft → active → on_track | at_risk | off_track →
//! completed | cancelled`. Which derived badge an active objective gets is
//! decided by its score against the pace of the period: the expected score
//! today is the elapsed share of `period_start..period_end`.
//!
//! Two guarantees live here and are tested offline:
//!
//! * [`validate_transition`] is the only allowed-transition table. A closed
//!   objective (`completed`, `cancelled`) cannot be reopened by a plain status
//!   write; the handler turns the error into a typed 400.
//! * [`suggest_grade`] only *suggests*. It returns the expected score, the
//!   actual score and a proposed status; nothing is written until a caller
//!   sends a grade request.

use super::*;

/// A gap of at most this much below the pace is still `on_track`.
pub(crate) const PACE_ON_TRACK_MARGIN: f32 = 0.05;
/// A gap of at most this much below the pace is merely `at_risk`.
pub(crate) const PACE_AT_RISK_MARGIN: f32 = 0.15;
/// A score at or above this is a completed objective (rounded 1.0).
pub(crate) const COMPLETE_SCORE: f32 = 0.9995;

/// Rejected status change. Carries both ends so the handler can answer with a
/// machine-readable `illegal_status_transition` body instead of prose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransitionError {
    pub from: ObjectiveStatus,
    pub to: ObjectiveStatus,
}

/// Rejected manual score. Out-of-range values are refused, never clamped: a
/// human typing 42 for "42%" must be corrected, not silently made 1.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScoreError {
    NotFinite,
    OutOfRange,
}

/// `behind` (legacy rows) is the same lifecycle state as `off_track`.
pub(crate) fn canonical(status: ObjectiveStatus) -> ObjectiveStatus {
    match status {
        ObjectiveStatus::Behind => ObjectiveStatus::OffTrack,
        other => other,
    }
}

const FROM_DRAFT: &[ObjectiveStatus] = &[
    ObjectiveStatus::Draft,
    ObjectiveStatus::Active,
    ObjectiveStatus::Cancelled,
];
const FROM_ACTIVE: &[ObjectiveStatus] = &[
    ObjectiveStatus::Active,
    ObjectiveStatus::OnTrack,
    ObjectiveStatus::AtRisk,
    ObjectiveStatus::OffTrack,
    ObjectiveStatus::Completed,
    ObjectiveStatus::Cancelled,
];
const FROM_TRACKING: &[ObjectiveStatus] = &[
    ObjectiveStatus::OnTrack,
    ObjectiveStatus::AtRisk,
    ObjectiveStatus::OffTrack,
    ObjectiveStatus::Completed,
    ObjectiveStatus::Cancelled,
];
const FROM_CLOSED: &[ObjectiveStatus] = &[];

/// The explicit allowed-transition table.
pub(crate) fn allowed_transitions(from: ObjectiveStatus) -> &'static [ObjectiveStatus] {
    match canonical(from) {
        ObjectiveStatus::Draft => FROM_DRAFT,
        ObjectiveStatus::Active => FROM_ACTIVE,
        ObjectiveStatus::OnTrack | ObjectiveStatus::AtRisk | ObjectiveStatus::OffTrack => {
            FROM_TRACKING
        }
        // `Behind` is folded into `OffTrack` by `canonical`, but the arm keeps
        // the match exhaustive on the full enum.
        ObjectiveStatus::Behind => FROM_TRACKING,
        ObjectiveStatus::Completed | ObjectiveStatus::Cancelled => FROM_CLOSED,
    }
}

/// Whether `from → to` may be stored. Re-applying the current status is always
/// legal; everything else must appear in [`allowed_transitions`].
pub(crate) fn validate_transition(
    from: ObjectiveStatus,
    to: ObjectiveStatus,
) -> Result<(), TransitionError> {
    let from = canonical(from);
    let to = canonical(to);
    if from == to || allowed_transitions(from).contains(&to) {
        Ok(())
    } else {
        Err(TransitionError { from, to })
    }
}

/// Fraction of the period elapsed, clamped to `0.0..=1.0`. `None` when the
/// period is missing or empty (a zero-day period has no pace).
pub(crate) fn period_fraction(
    period_start: Option<NaiveDate>,
    period_end: Option<NaiveDate>,
    today: NaiveDate,
) -> Option<f32> {
    let (start, end) = (period_start?, period_end?);
    let days_total = end.signed_duration_since(start).num_days();
    if days_total <= 0 {
        return None;
    }
    let elapsed = today
        .signed_duration_since(start)
        .num_days()
        .clamp(0, days_total);
    Some(elapsed as f32 / days_total as f32)
}

/// Whether the period is over (`today` is the first day without the period).
pub(crate) fn period_ended(period_end: Option<NaiveDate>, today: NaiveDate) -> bool {
    match period_end {
        Some(end) => today >= end,
        None => false,
    }
}

/// The score a perfectly paced objective would have today.
pub(crate) fn expected_score(
    period_start: Option<NaiveDate>,
    period_end: Option<NaiveDate>,
    today: NaiveDate,
) -> Option<f32> {
    Some(round_score(f64::from(period_fraction(
        period_start,
        period_end,
        today,
    )?)))
}

/// Badge derived from the data, independent of the stored status.
pub(crate) fn status_from_signals(actual: f32, expected: f32, ended: bool) -> ObjectiveStatus {
    let actual = round_score(f64::from(actual));
    if ended {
        return if actual >= COMPLETE_SCORE {
            ObjectiveStatus::Completed
        } else {
            // The period is over and the goal was missed: no longer "on track".
            ObjectiveStatus::OffTrack
        };
    }
    if actual >= COMPLETE_SCORE {
        return ObjectiveStatus::Completed;
    }
    let gap = actual - expected;
    if gap >= -PACE_ON_TRACK_MARGIN {
        ObjectiveStatus::OnTrack
    } else if gap >= -PACE_AT_RISK_MARGIN {
        ObjectiveStatus::AtRisk
    } else {
        ObjectiveStatus::OffTrack
    }
}

/// The status a derived write should store, or `None` when the objective must
/// keep the status it has: `draft` has not started, and a closed objective is
/// terminal.
pub(crate) fn next_status(
    current: ObjectiveStatus,
    actual: f32,
    expected: Option<f32>,
    ended: bool,
) -> Option<ObjectiveStatus> {
    let current = canonical(current);
    if matches!(
        current,
        ObjectiveStatus::Draft | ObjectiveStatus::Completed | ObjectiveStatus::Cancelled
    ) {
        return None;
    }
    let candidate = status_from_signals(actual, expected.unwrap_or(0.0), ended);
    if candidate == current {
        None
    } else {
        Some(candidate)
    }
}

/// What the pace of the period proposes for an objective.
///
/// Returned by reads; never persisted unless a caller sends a grade request.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct GradeSuggestion {
    /// 0–1 score a perfectly paced objective would have today.
    pub expected_score: f32,
    /// 0–1 score the objective actually has.
    pub actual_score: f32,
    /// `actual_score - expected_score`, rounded.
    pub gap: f32,
    /// Badge the pace proposes.
    pub suggested_status: ObjectiveStatus,
    /// Elapsed share of the period, 0–1.
    pub period_fraction: f32,
    pub days_elapsed: i64,
    pub days_total: i64,
}

/// Pace-derived suggestion for `today`; `None` when the period is unusable.
pub(crate) fn suggest_grade(
    period_start: Option<NaiveDate>,
    period_end: Option<NaiveDate>,
    actual_score: f32,
    today: NaiveDate,
) -> Option<GradeSuggestion> {
    let (start, end) = (period_start?, period_end?);
    let fraction = period_fraction(Some(start), Some(end), today)?;
    let actual = round_score(f64::from(actual_score));
    let expected = round_score(f64::from(fraction));
    let ended = period_ended(Some(end), today);
    let suggested_status = if today < start {
        ObjectiveStatus::Draft
    } else {
        status_from_signals(actual, expected, ended)
    };
    Some(GradeSuggestion {
        expected_score: expected,
        actual_score: actual,
        gap: round_gap(actual - expected),
        suggested_status,
        period_fraction: fraction,
        days_elapsed: today
            .signed_duration_since(start)
            .num_days()
            .clamp(0, end.signed_duration_since(start).num_days()),
        days_total: end.signed_duration_since(start).num_days(),
    })
}

/// Round a signed gap to the score precision (`-1..=1`, not clamped, so a
/// suggestion can report how far ahead an objective is).
fn round_gap(gap: f32) -> f32 {
    let rounded = (f64::from(gap) * 10_000.0).round() / 10_000.0;
    if rounded.is_finite() {
        rounded as f32
    } else {
        0.0
    }
}

/// Key-result badge derived from its score: a full score is done, no movement
/// is not started, anything in between is in progress. Used by a check-in so a
/// key result never keeps a stale status after its value moved (#3248).
pub(crate) fn key_result_status_from_score(score: f32) -> KRStatus {
    let score = round_score(f64::from(score));
    if score >= COMPLETE_SCORE {
        KRStatus::Completed
    } else if score <= 0.0 {
        KRStatus::NotStarted
    } else {
        KRStatus::InProgress
    }
}

/// Key-result badge from the shared unrounded scoring semantics. A value can
/// round to `1.0` for display without being complete; only exact attainment
/// completes the key result.
pub(crate) fn key_result_status_for_input(input: &KeyResultScoreInput) -> KRStatus {
    let attainment = super::scoring::raw_attainment(input);
    if !attainment.is_finite() || attainment <= 0.0 {
        KRStatus::NotStarted
    } else if attainment >= 1.0 {
        KRStatus::Completed
    } else {
        KRStatus::InProgress
    }
}

/// Whether an objective's effective status matches a `?status=` filter.
/// `behind` is the legacy spelling of `off_track`; an unknown label matches
/// nothing instead of silently falling back to `draft`.
pub(crate) fn status_filter_matches(status: ObjectiveStatus, filter: &str) -> bool {
    let wanted = filter.trim().to_ascii_lowercase();
    if wanted.is_empty() || wanted == "all" {
        return true;
    }
    let wanted = match wanted.as_str() {
        "draft" => ObjectiveStatus::Draft,
        "active" => ObjectiveStatus::Active,
        "on_track" => ObjectiveStatus::OnTrack,
        "at_risk" => ObjectiveStatus::AtRisk,
        "behind" | "off_track" => ObjectiveStatus::OffTrack,
        "completed" => ObjectiveStatus::Completed,
        "cancelled" => ObjectiveStatus::Cancelled,
        _ => return false,
    };
    canonical(status) == canonical(wanted)
}

/// Validate a manual 0–1 score. Refuses out-of-range and non-finite values.
pub(crate) fn manual_score(value: f32) -> Result<f32, ScoreError> {
    if !value.is_finite() {
        return Err(ScoreError::NotFinite);
    }
    if !(0.0..=1.0).contains(&value) {
        return Err(ScoreError::OutOfRange);
    }
    Ok(round_score(f64::from(value)))
}

/// The number the API publishes plus where it came from.
pub(crate) fn effective_score(derived: f32, manual: Option<f32>) -> (f32, ScoreSource) {
    match manual {
        Some(value) => (value, ScoreSource::Manual),
        None => (round_score(f64::from(derived)), ScoreSource::Derived),
    }
}

/// The badge the API publishes plus where it came from.
pub(crate) fn effective_status(
    derived: ObjectiveStatus,
    manual: Option<ObjectiveStatus>,
) -> (ObjectiveStatus, StatusSource) {
    match manual {
        Some(value) => (canonical(value), StatusSource::Manual),
        None => (canonical(derived), StatusSource::Derived),
    }
}

#[cfg(test)]
#[path = "grade_status_tests.rs"]
mod grade_status_tests;
