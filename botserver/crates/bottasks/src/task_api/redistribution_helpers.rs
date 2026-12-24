//! #4311 — pure redistribution helpers shared by preview and evaluation.

use chrono::{DateTime, Datelike, Duration, Utc};
use std::collections::HashSet;
use uuid::Uuid;

use super::redistribution_types::*;

pub(super) fn has_required_skills(required: &[String], candidate: &[String]) -> bool {
    if required.is_empty() {
        return true;
    }
    let normalized: Vec<String> = candidate
        .iter()
        .map(|skill| skill.trim().to_ascii_lowercase())
        .filter(|skill| !skill.is_empty())
        .collect();
    required.iter().all(|skill| {
        let wanted = skill.trim().to_ascii_lowercase();
        wanted.is_empty() || normalized.contains(&wanted)
    })
}

pub(super) fn rounded_hours(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn is_weekday(instant: DateTime<Utc>) -> bool {
    !matches!(instant.weekday().number_from_monday(), 6 | 7)
}

fn add_business_days(start: DateTime<Utc>, days: i64) -> DateTime<Utc> {
    let mut cursor = start;
    let mut remaining = days.max(0);
    while remaining > 0 {
        cursor += Duration::days(1);
        if is_weekday(cursor) {
            remaining -= 1;
        }
    }
    cursor
}

pub(super) fn required_skills_for(
    task: &RedistributionTask,
    policy: &RedistributionPolicy,
) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut required = Vec::new();
    for skill in task.required_skills.iter().chain(policy.required_skills.iter()) {
        let trimmed = skill.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = trimmed.to_ascii_lowercase();
        if seen.insert(key) {
            required.push(trimmed.to_string());
        }
    }
    required
}

pub(super) fn candidate_free_before(candidate: &RedistributionCandidateInput) -> Option<f64> {
    if candidate.active_work_unknown {
        return None;
    }
    if let Some(available) = candidate.available_hours {
        if available.is_finite() {
            return Some(available.max(0.0));
        }
        return None;
    }
    let weekly = candidate.weekly_hours?;
    if !weekly.is_finite() || weekly < 0.0 {
        return None;
    }
    let committed = candidate.committed_hours.unwrap_or(0.0);
    if !committed.is_finite() || committed < 0.0 {
        return None;
    }
    Some((weekly - committed).max(0.0))
}

pub(super) fn trigger_reason(
    task: &RedistributionTask,
    policy: &RedistributionPolicy,
    now: DateTime<Utc>,
) -> (bool, String) {
    let Some(due) = task.due_date else {
        return (false, "no_deadline".to_string());
    };
    let recovery_at = add_business_days(due, policy.grace_business_days.max(0));
    let trigger = policy.trigger.trim().to_ascii_lowercase();
    if trigger == "unanswered" {
        let answered_after_due = task
            .last_owner_response_at
            .is_some_and(|answered| answered > due);
        if answered_after_due {
            return (false, "owner_answered".to_string());
        }
        if now >= recovery_at {
            return (true, "owner_unanswered".to_string());
        }
        return (false, "graced".to_string());
    }
    if now >= recovery_at {
        (true, "overdue_beyond_grace".to_string())
    } else {
        (false, "within_grace".to_string())
    }
}

pub(super) fn blocked_evaluation(
    task: &RedistributionTask,
    policy: &RedistributionPolicy,
    remaining: Option<f64>,
    intervention_due: bool,
    trigger_reason: String,
    blocked_by: Vec<Uuid>,
    reason: &str,
    requires_review: bool,
) -> RedistributionEvaluation {
    let blocked_by_task_id = blocked_by.first().copied();
    RedistributionEvaluation {
        task_id: task.id,
        action: "blocked".to_string(),
        proposed_assignee_id: None,
        reason: reason.to_string(),
        requires_approval: true,
        requires_review,
        intervention_due,
        trigger_reason,
        last_owner_response_at: task.last_owner_response_at,
        original_due_at: task.due_date,
        blocked_by,
        blocked_by_task_id,
        remaining_hours: remaining,
        capacity_before: None,
        capacity_after: None,
        owner_capacity_before: None,
        eligible: Vec::new(),
        excluded: Vec::new(),
        candidates: Vec::new(),
        policy_mode: policy.normalized_mode().to_string(),
        policy_active: policy.active || !policy.automatic_requested(),
        moves_in_window: policy.moves_in_window,
        max_moves: policy.max_moves,
        cooldown_days: policy.cooldown_days,
    }
}

/// Chooses eligible backups ranked by the most free capacity after taking the
/// task. `requires_approval` is true unless the caller explicitly passes an
/// already authorized delegated-transfer rule.
pub fn preview_redistribution(
    task: &TaskContext,
    candidates: &[BackupCandidate],
    requires_approval: bool,
) -> RedistributionPreview {
    if task.terminal {
        return RedistributionPreview {
            task_id: task.task_id,
            proposed_assignee: None,
            eligible: Vec::new(),
            excluded: Vec::new(),
            requires_approval,
            reason: Some(ExclusionReason::TaskNotRiskEligible),
        };
    }
    if task.blocked_by_incomplete_dependency {
        return RedistributionPreview {
            task_id: task.task_id,
            proposed_assignee: None,
            eligible: Vec::new(),
            excluded: Vec::new(),
            requires_approval,
            reason: Some(ExclusionReason::BlockedByDependency),
        };
    }
    let remaining = match task.remaining_hours {
        Some(hours) if hours.is_finite() && hours >= 0.0 => hours,
        _ => {
            return RedistributionPreview {
                task_id: task.task_id,
                proposed_assignee: None,
                eligible: Vec::new(),
                excluded: Vec::new(),
                requires_approval,
                reason: Some(ExclusionReason::UnknownAvailability),
            };
        }
    };
    let mut eligible = Vec::new();
    let mut excluded = Vec::new();
    for candidate in candidates {
        let free_hours = candidate
            .free_hours
            .filter(|value| value.is_finite())
            .map(|value| value.max(0.0));
        let reason = if Some(candidate.user_id) == task.current_assignee {
            Some(ExclusionReason::CurrentOwner)
        } else if !candidate.active {
            Some(ExclusionReason::Inactive)
        } else if !candidate.same_branch {
            Some(ExclusionReason::OtherTenant)
        } else if candidate.on_leave {
            Some(ExclusionReason::OnLeave)
        } else if candidate.blocked {
            Some(ExclusionReason::BlockedByDependency)
        } else if !has_required_skills(&task.required_skills, &candidate.skills) {
            Some(ExclusionReason::MissingSkill)
        } else if free_hours.is_none() {
            Some(ExclusionReason::UnknownAvailability)
        } else if free_hours.is_some_and(|hours| hours + 0.001 < remaining) {
            Some(ExclusionReason::InsufficientCapacity)
        } else {
            None
        };
        if let Some(reason) = reason {
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason,
            });
            continue;
        }
        let free = free_hours.unwrap_or(0.0);
        let free_before = rounded_hours(free);
        let free_after = rounded_hours((free - remaining).max(0.0));
        eligible.push(EligibleCandidate {
            user_id: candidate.user_id,
            free_before,
            free_after,
            skills: candidate.skills.clone(),
            impact_days: 0,
            before_deadline: true,
            needs_review: false,
        });
    }
    eligible.sort_by(|left, right| {
        right
            .free_after
            .partial_cmp(&left.free_after)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.user_id.cmp(&right.user_id))
    });
    let proposed_assignee = eligible.first().map(|candidate| candidate.user_id);
    let reason = if proposed_assignee.is_none() {
        Some(ExclusionReason::InsufficientCapacity)
    } else {
        None
    };
    RedistributionPreview {
        task_id: task.task_id,
        proposed_assignee,
        eligible,
        excluded,
        requires_approval,
        reason,
    }
}

/// Localized-free reason code for a rejected manual transfer.
pub fn stale_plan_refusal(
    current_updated_at: Option<DateTime<Utc>>,
    expected: Option<DateTime<Utc>>,
) -> bool {
    match (current_updated_at, expected) {
        (Some(current), Some(expected)) => current != expected,
        _ => false,
    }
}
