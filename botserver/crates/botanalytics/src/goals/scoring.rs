//! OKR scoring (#3248) — the number behind an objective.
//!
//! `scoring_type` was written as `linear` and never read; an objective carried
//! a `progress` value that check-ins never recomputed. This module is the
//! single place that turns key-result values into a 0–1 score:
//!
//! * **linear** — `(current - start) / (target - start)`;
//! * **percentage** — `current / target`, for a metric already expressed as a
//!   share of its goal (the start value is not used);
//! * **inverse** — lower is better, `(start - current) / (start - target)`;
//! * **binary** — 1 when the target is reached, 0 otherwise.
//!
//! The objective score is the **weighted mean** of its key-result scores
//! (`okr_key_results.weight`). A key result with a non-positive or non-finite
//! weight contributes nothing; when no key result contributes, the score is
//! `0.0` rather than an invented number. Every score is clamped to `0.0..=1.0`
//! and rounded to four decimals, so the API and the database
//! agree on the exact value (the old code stored raw unrounded floats).
//!
//! Before the period starts the score is `0.0`: nothing has been earned yet,
//! even if a check-in was filed early.

use super::*;

/// The multiplier that keeps four decimal places: every published score is
/// `round(value * SCORE_SCALE) / SCORE_SCALE`.
const SCORE_SCALE: f64 = 10_000.0;
/// Smallest absolute span treated as a usable one (`target - start`). Below it
/// the goal cannot be interpolated and is scored as reached/not reached.
const MIN_SPAN: f64 = 1e-9;

/// How a key result turns its value into a score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScoringType {
    Linear,
    Percentage,
    Inverse,
    Binary,
}

impl ScoringType {
    pub fn from_label(label: &str) -> Self {
        match label {
            "percentage" => Self::Percentage,
            "inverse" => Self::Inverse,
            "binary" => Self::Binary,
            _ => Self::Linear,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Percentage => "percentage",
            Self::Inverse => "inverse",
            Self::Binary => "binary",
        }
    }
}

/// Everything the score of one key result needs. Values are the same `f64`s
/// the API publishes, so the computation is testable without a database.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyResultScoreInput {
    pub scoring_type: ScoringType,
    pub start_value: f64,
    pub target_value: f64,
    pub current_value: f64,
    pub weight: f64,
}

impl KeyResultScoreInput {
    pub(crate) fn new(
        scoring_type: ScoringType,
        start_value: f64,
        target_value: f64,
        current_value: f64,
        weight: f64,
    ) -> Self {
        Self {
            scoring_type,
            start_value,
            target_value,
            current_value,
            weight,
        }
    }

    /// Build the input from a stored key-result row.
    pub(crate) fn from_record(record: &KeyResultRecord) -> Self {
        Self {
            scoring_type: ScoringType::from_label(&record.scoring_type),
            start_value: record.start_value.to_f64().unwrap_or(0.0),
            target_value: record.target_value.to_f64().unwrap_or(0.0),
            current_value: record.current_value.to_f64().unwrap_or(0.0),
            weight: record.weight.to_f64().unwrap_or(1.0),
        }
    }
}

/// The score of an objective, plus the accounting behind it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObjectiveScore {
    /// Weighted mean, 0–1, rounded.
    pub score: f32,
    /// Key results with a usable weight that entered the mean.
    pub scored: usize,
    /// Sum of the weights that entered the mean.
    pub total_weight: f64,
}

impl ObjectiveScore {
    pub(crate) const ZERO: Self = Self {
        score: 0.0,
        scored: 0,
        total_weight: 0.0,
    };
}

/// Clamp to `0.0..=1.0` and round to four decimals, mapping a `NaN` or an
/// infinity to `0.0` so a broken metric can never poison an objective.
pub(crate) fn round_score(value: f64) -> f32 {
    let clamped = if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((clamped * SCORE_SCALE).round() / SCORE_SCALE) as f32
}

/// The stored objective progress (0–100) as a 0–1 score.
pub(crate) fn score_from_progress(progress: f32) -> f32 {
    round_score(f64::from(progress) / 100.0)
}

/// Unrounded attainment of one key result: `1.0` means the target is met.
///
/// Kept separate from [`key_result_score`] so lifecycle decisions (stopping a
/// run, a key-result badge) use the exact ratio, not the four-decimal value the
/// API publishes. A value such as `99.99999` of `100` rounds to `1.0` for
/// display but has not reached the target.
pub(crate) fn raw_attainment(input: &KeyResultScoreInput) -> f64 {
    match input.scoring_type {
        ScoringType::Linear => interpolated(
            input.start_value,
            input.target_value,
            input.current_value,
            Direction::Higher,
        ),
        ScoringType::Percentage => {
            if input.target_value.abs() > MIN_SPAN {
                input.current_value / input.target_value
            } else {
                reached(input.current_value, input.target_value, Direction::Higher)
            }
        }
        ScoringType::Inverse => interpolated(
            input.start_value,
            input.target_value,
            input.current_value,
            Direction::Lower,
        ),
        ScoringType::Binary => {
            let direction = if input.target_value < input.start_value {
                Direction::Lower
            } else {
                Direction::Higher
            };
            reached(input.current_value, input.target_value, direction)
        }
    }
}

/// Shared unrounded attainment for any metric source, program outcome,
/// check-in or run. Mirrors [`ScoringType`] rules; `NaN` stays non-finite.
pub fn key_result_attainment(
    scoring_type: ScoringType,
    start_value: f64,
    target_value: f64,
    current_value: f64,
) -> f64 {
    raw_attainment(&KeyResultScoreInput::new(
        scoring_type,
        start_value,
        target_value,
        current_value,
        1.0,
    ))
}

/// True when the measured value has reached its target under the key result's
/// scoring semantics. Uses the unrounded attainment, so rounding near the
/// threshold can never complete a goal halfway.
pub fn key_result_reached(
    scoring_type: ScoringType,
    start_value: f64,
    target_value: f64,
    current_value: f64,
) -> bool {
    let attainment = key_result_attainment(scoring_type, start_value, target_value, current_value);
    attainment.is_finite() && attainment >= 1.0
}

/// Display progress (0–100) under the same scoring semantics as the score.
pub fn key_result_progress_percent(
    scoring_type: ScoringType,
    start_value: f64,
    target_value: f64,
    current_value: f64,
) -> u8 {
    let attainment = key_result_attainment(scoring_type, start_value, target_value, current_value);
    if !attainment.is_finite() {
        return 0;
    }
    let percent = (attainment.clamp(0.0, 1.0) * 100.0).round();
    u8::try_from(percent as i64).unwrap_or(100)
}

/// One key result on the 0–1 scale.
pub(crate) fn key_result_score(input: &KeyResultScoreInput) -> f32 {
    round_score(raw_attainment(input))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Higher,
    Lower,
}

/// `1.0` when the target has been reached, `0.0` otherwise.
fn reached(current: f64, target: f64, direction: Direction) -> f64 {
    let done = match direction {
        Direction::Higher => current >= target,
        Direction::Lower => current <= target,
    };
    if done {
        1.0
    } else {
        0.0
    }
}

/// Linear interpolation between `start` and `target`, honouring the direction
/// the goal moves in. A zero span falls back to reached/not reached.
fn interpolated(start: f64, target: f64, current: f64, direction: Direction) -> f64 {
    let span = match direction {
        Direction::Higher => target - start,
        Direction::Lower => start - target,
    };
    if span.abs() < MIN_SPAN {
        return reached(current, target, direction);
    }
    let travelled = match direction {
        Direction::Higher => current - start,
        Direction::Lower => start - current,
    };
    travelled / span
}

/// Weighted mean of the key-result scores; `0.0` before the period starts.
pub(crate) fn objective_score(
    key_results: &[KeyResultScoreInput],
    period_start: Option<NaiveDate>,
    today: NaiveDate,
) -> ObjectiveScore {
    let mut weighted = 0.0;
    let mut total_weight = 0.0;
    let mut scored = 0;
    for input in key_results {
        if !input.weight.is_finite() || input.weight <= 0.0 {
            continue;
        }
        weighted += f64::from(key_result_score(input)) * input.weight;
        total_weight += input.weight;
        scored += 1;
    }
    if total_weight <= 0.0 {
        return ObjectiveScore::ZERO;
    }
    let score = match period_start {
        Some(start) if today < start => 0.0,
        _ => weighted / total_weight,
    };
    ObjectiveScore {
        score: round_score(score),
        scored,
        total_weight,
    }
}

#[cfg(test)]
#[path = "scoring_tests.rs"]
mod scoring_tests;
