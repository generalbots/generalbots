//! #4222 — pure rules for recovery follow-ups and impact verification.
//!
//! Assigning or completing a task is never proof of impact. Only a trusted
//! reading recorded after the task's completion and meeting the expected
//! measurable change verifies the outcome.

use chrono::{DateTime, Utc};
use uuid::Uuid;

pub(crate) const FOLLOWUP_TAG: &str = "goal-followup";
pub(crate) const EXPECTED_PREFIX: &str = "expected:";
pub(crate) const BASELINE_PREFIX: &str = "baseline:";
pub(crate) const DIRECTION_PREFIX: &str = "direction:";
pub(crate) const RETURN_PREFIX: &str = "return:";

/// Sources that count as an independent/trusted reading. Manual entries and
/// demo data never verify a recovery task by themselves.
pub(crate) fn is_trusted_source(source: &str) -> bool {
    matches!(
        source.trim().to_ascii_lowercase().as_str(),
        "auto" | "review" | "review_correction" | "import" | "metric_source"
    )
}

/// Direction of the expected measurable improvement.
pub(crate) fn expected_direction(baseline: f64, target: f64) -> &'static str {
    if target >= baseline {
        "increase"
    } else {
        "decrease"
    }
}

/// The value the follow-up promises to reach: the key result target unless a
/// valid explicit expected value was supplied.
pub(crate) fn resolve_expected_value(
    target: f64,
    baseline: f64,
    requested: Option<f64>,
) -> Result<f64, &'static str> {
    let value = match requested {
        Some(value) => value,
        None => target,
    };
    if !value.is_finite() {
        return Err("invalid_expected_value");
    }
    if (target - baseline).abs() < f64::EPSILON && (value - target).abs() > f64::EPSILON {
        return Err("invalid_expected_value");
    }
    Ok(value)
}

#[derive(Debug, Clone)]
pub(crate) struct FollowUpReading {
    pub id: Uuid,
    pub value: f64,
    pub source: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FollowUpVerification {
    pub status: &'static str,
    pub verified: bool,
    pub verified_at: Option<DateTime<Utc>>,
    pub check_in_id: Option<Uuid>,
    pub observed_value: Option<f64>,
    pub source: Option<String>,
}

/// A trusted reading recorded after completion, on the right side of the
/// expected value, verifies the task. A completion alone leaves it pending.
pub(crate) fn verify_impact(
    completed_at: Option<DateTime<Utc>>,
    expected_value: f64,
    direction: &str,
    readings: &[FollowUpReading],
) -> FollowUpVerification {
    let Some(completed_at) = completed_at else {
        return FollowUpVerification {
            status: "in_progress",
            verified: false,
            verified_at: None,
            check_in_id: None,
            observed_value: None,
            source: None,
        };
    };
    let mut trusted_after = readings
        .iter()
        .filter(|reading| reading.created_at > completed_at && is_trusted_source(&reading.source))
        .collect::<Vec<_>>();
    trusted_after.sort_by(|left, right| left.created_at.cmp(&right.created_at));
    let matching = trusted_after.iter().find(|reading| {
        reading.value.is_finite()
            && match direction {
                "decrease" => reading.value <= expected_value + 1e-9,
                _ => reading.value >= expected_value - 1e-9,
            }
    });
    if let Some(reading) = matching {
        return FollowUpVerification {
            status: "verified",
            verified: true,
            verified_at: Some(reading.created_at),
            check_in_id: Some(reading.id),
            observed_value: Some(reading.value),
            source: Some(reading.source.clone()),
        };
    }
    let latest = trusted_after.last();
    FollowUpVerification {
        status: if latest.is_some() {
            "not_verified"
        } else {
            "pending_reading"
        },
        verified: false,
        verified_at: None,
        check_in_id: latest.map(|reading| reading.id),
        observed_value: latest.map(|reading| reading.value),
        source: latest.map(|reading| reading.source.clone()),
    }
}

pub(crate) fn parse_tag_value(tags: &[String], prefix: &str) -> Option<String> {
    tags.iter()
        .find_map(|tag| tag.strip_prefix(prefix).map(str::to_string))
}

#[cfg(test)]
#[path = "followup_rules_tests.rs"]
mod followup_rules_tests;
