//! #4222 — pure rules for recovery follow-ups and impact verification.
//!
//! Assigning or completing a task is never proof of impact. Only a trusted
//! reading recorded after the task's completion and meeting the expected
//! measurable change verifies the outcome.

use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

pub(crate) const FOLLOWUP_TAG: &str = "goal-followup";
pub(crate) const EXPECTED_PREFIX: &str = "expected:";
pub(crate) const BASELINE_PREFIX: &str = "baseline:";
pub(crate) const DIRECTION_PREFIX: &str = "direction:";
pub(crate) const RETURN_PREFIX: &str = "return:";

/// Stable UUIDv5 namespace for deterministic recovery-task ids (#4222).
pub(crate) const FOLLOWUP_NAMESPACE: Uuid = Uuid::from_bytes([
    0x8f, 0x2a, 0x7c, 0x41, 0x9d, 0x55, 0x4b, 0x63,
    0xa1, 0x7e, 0x2f, 0x0c, 0x6d, 0x48, 0x93, 0xb2,
]);

/// The fallback idempotency key used when the client does not send one.
pub(crate) fn fallback_idempotency_key(
    key_result_id: Uuid,
    assignee_id: Uuid,
    expected_value: f64,
    due_date: Option<NaiveDate>,
    action: &str,
    expected_change: Option<&str>,
) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}",
        key_result_id,
        assignee_id,
        expected_value,
        due_date.map(|date| date.to_string()).unwrap_or_default(),
        action,
        expected_change.unwrap_or("")
    )
}

/// An explicit idempotency key wins after trimming; an empty one falls back.
pub(crate) fn resolve_idempotency_key(requested: Option<&str>, fallback: String) -> String {
    requested
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or(fallback)
}

/// Deterministic task id for one `(org, branch, key result, idempotency key)`
/// tuple, so retries land on the same row even across concurrent requests.
pub(crate) fn followup_task_id(
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
    key_source: &str,
) -> Uuid {
    Uuid::new_v5(
        &FOLLOWUP_NAMESPACE,
        format!("{org_id}:{branch_id}:{key_result_id}:{key_source}").as_bytes(),
    )
}

/// Assignee eligibility check shared by assignment and reassignment.
pub(crate) fn assignee_allowed(
    is_active: bool,
    has_orgs: bool,
    in_org: bool,
    contact_in_branch: bool,
) -> Result<(), &'static str> {
    if !is_active {
        return Err("assignee_inactive");
    }
    if has_orgs && !in_org && !contact_in_branch {
        return Err("assignee_not_in_branch");
    }
    Ok(())
}

/// Whether a follow-up commitment may still be reassigned.
pub(crate) fn is_open_task_status(status: &str) -> bool {
    !matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "done" | "completed" | "cancelled"
    )
}

/// Owner-or-unit-lead management rule, kept pure for offline tests.
pub(crate) fn manages_followup(
    is_admin: bool,
    is_owner: bool,
    leads_unit: bool,
    archived: bool,
) -> bool {
    !archived && (is_admin || is_owner || leads_unit)
}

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
    if !value.is_finite() || !target.is_finite() || !baseline.is_finite() {
        return Err("invalid_expected_value");
    }
    let span = target - baseline;
    if span.abs() < f64::EPSILON {
        if (value - target).abs() > f64::EPSILON {
            return Err("invalid_expected_value");
        }
    } else if span > 0.0 {
        if value <= baseline {
            return Err("invalid_expected_value");
        }
    } else if value >= baseline {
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
        .filter(|reading| {
            reading.created_at > completed_at
                && is_trusted_source(&reading.source)
                && reading.value.is_finite()
        })
        .collect::<Vec<_>>();
    trusted_after.sort_by(|left, right| left.created_at.cmp(&right.created_at));
    let matching = if expected_value.is_finite() {
        trusted_after.iter().copied().find(|reading| match direction {
            "decrease" => reading.value <= expected_value + 1e-9,
            "increase" => reading.value >= expected_value - 1e-9,
            _ => false,
        })
    } else {
        None
    };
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
