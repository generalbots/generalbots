//! Pace for a key result (#3216): where the number *should* be today.
//!
//! The goals dashboard used to count statuses a human typed. Comparing the
//! current value with a linear path between `start_value` and `target_value`
//! over the objective's period answers "are we on track?" from data, and keeps
//! the manual status as an override.

use super::*;

/// Value against the linear expectation for today.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pace {
    pub expected_value: f64,
    pub expected_progress: f32,
    pub actual_progress: f32,
    pub days_elapsed: i64,
    pub days_total: i64,
    pub status: PaceStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PaceStatus {
    OnTrack,
    AtRisk,
    OffTrack,
}

/// Point gap (in progress percentage) that still counts as on track.
const PACE_ON_TRACK_MARGIN: f32 = 5.0;
/// Point gap that still counts as merely at risk.
const PACE_AT_RISK_MARGIN: f32 = 15.0;

/// Linear pace: where the key result *should* be today, given the objective's
/// period. `None` when the objective has no usable period.
pub(crate) fn derive_pace(
    period_start: Option<NaiveDate>,
    period_end: Option<NaiveDate>,
    start_value: f64,
    target_value: f64,
    current_value: f64,
    today: NaiveDate,
) -> Option<Pace> {
    let (period_start, period_end) = (period_start?, period_end?);
    let days_total = period_end.signed_duration_since(period_start).num_days();
    if days_total <= 0 {
        return None;
    }
    let days_elapsed = today
        .signed_duration_since(period_start)
        .num_days()
        .clamp(0, days_total);
    let fraction = days_elapsed as f64 / days_total as f64;
    let expected_value = start_value + (target_value - start_value) * fraction;
    let expected_progress = (fraction * 100.0) as f32;
    let actual_progress = if (target_value - start_value).abs() < f64::EPSILON {
        100.0
    } else {
        (((current_value - start_value) / (target_value - start_value)) * 100.0) as f32
    }
    .clamp(0.0, 100.0);
    let gap = actual_progress - expected_progress;
    let status = if gap >= -PACE_ON_TRACK_MARGIN {
        PaceStatus::OnTrack
    } else if gap >= -PACE_AT_RISK_MARGIN {
        PaceStatus::AtRisk
    } else {
        PaceStatus::OffTrack
    };
    Some(Pace {
        expected_value,
        expected_progress,
        actual_progress,
        days_elapsed,
        days_total,
        status,
    })
}
