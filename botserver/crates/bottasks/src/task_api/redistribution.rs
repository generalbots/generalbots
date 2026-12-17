//! #4301/#4311 — redistribution evaluation for overdue human work.
//!
//! Selection is pure: a backup must be active in the same tenant, inside the
//! permitted team/project and backup pool, qualified, not on leave, not the
//! current or a recent owner inside cooldown, and have enough free capacity
//! for the remaining effort before the recovery deadline. Blocked work and
//! unknown facts preserve ownership and route the decision to the lead.

use chrono::{DateTime, Duration, Utc};
use std::collections::HashSet;
use uuid::Uuid;

pub use super::redistribution_helpers::{preview_redistribution, stale_plan_refusal};
use super::redistribution_helpers::{
    blocked_evaluation, candidate_free_before, has_required_skills, required_skills_for,
    rounded_hours, trigger_reason,
};
pub use super::redistribution_types::*;

/// Remaining human effort for a task, `None` when no estimate exists.
pub fn remaining_hours(estimated: Option<f64>, actual: Option<f64>) -> Option<f64> {
    let estimate = estimated?;
    if !estimate.is_finite() || estimate < 0.0 {
        return None;
    }
    let actual = actual.unwrap_or(0.0);
    let remaining = if actual.is_finite() {
        (estimate - actual).max(0.0)
    } else {
        estimate
    };
    Some((remaining * 10.0).round() / 10.0)
}

/// Evaluates transfer eligibility for the reviewed plan. Every fact is
/// inspected before ownership changes; excluded candidates carry an explicit
/// reason, unknown facts require review, and no feasible backup preserves the
/// current owner.
pub fn evaluate_redistribution(
    task: &RedistributionTask,
    candidates: &[RedistributionCandidateInput],
    policy: &RedistributionPolicy,
    recent_owners: &[(Uuid, DateTime<Utc>)],
    now: DateTime<Utc>,
) -> RedistributionEvaluation {
    let remaining = remaining_hours(task.estimated_hours, task.actual_hours);
    let (intervention_due, trigger_reason) = trigger_reason(task, policy, now);
    let status = task.status.trim().to_ascii_lowercase();
    if matches!(
        status.as_str(),
        "done" | "complete" | "completed" | "resolved" | "canceled" | "cancelled" | "paused" | "on_hold"
    ) {
        return blocked_evaluation(
            task,
            policy,
            remaining,
            intervention_due,
            trigger_reason,
            Vec::new(),
            ExclusionReason::TaskNotRiskEligible.code(),
            false,
        );
    }
    if matches!(
        status.as_str(),
        "blocked" | "awaiting" | "waiting" | "pending_approval"
    ) {
        return blocked_evaluation(
            task,
            policy,
            remaining,
            intervention_due,
            trigger_reason,
            Vec::new(),
            ExclusionReason::TaskBlocked.code(),
            false,
        );
    }
    let mut blocked_by = Vec::new();
    for dependency_id in &task.dependency_ids {
        let status = task
            .dependency_statuses
            .iter()
            .find(|(id, _)| id == dependency_id)
            .map(|(_, status)| status.as_str());
        if status.map_or(true, |value| !task_is_ready_status(value)) {
            blocked_by.push(*dependency_id);
        }
    }
    if !blocked_by.is_empty() {
        return blocked_evaluation(
            task,
            policy,
            remaining,
            intervention_due,
            trigger_reason,
            blocked_by,
            ExclusionReason::BlockedByDependency.code(),
            false,
        );
    }
    let Some(required_hours) = remaining else {
        return blocked_evaluation(
            task,
            policy,
            remaining,
            intervention_due,
            trigger_reason,
            Vec::new(),
            "unknown_effort",
            true,
        );
    };
    if required_hours < policy.min_remaining_hours.max(0.0) {
        return blocked_evaluation(
            task,
            policy,
            remaining,
            intervention_due,
            trigger_reason,
            Vec::new(),
            "below_minimum_remaining",
            false,
        );
    }
    if policy.max_moves >= 1 && policy.moves_in_window >= policy.max_moves {
        return blocked_evaluation(
            task,
            policy,
            remaining,
            intervention_due,
            trigger_reason,
            Vec::new(),
            ExclusionReason::MaxMovesReached.code(),
            false,
        );
    }
    let cooldown_cutoff = now - Duration::days(policy.cooldown_days.max(0));
    let recent: HashSet<Uuid> = recent_owners
        .iter()
        .filter(|(_, at)| *at >= cooldown_cutoff)
        .map(|(id, _)| *id)
        .collect();
    let required_skills = required_skills_for(task, policy);
    let owner_capacity_before = task.assignee_id.and_then(|owner| {
        candidates
            .iter()
            .find(|candidate| candidate.user_id == owner)
            .and_then(candidate_free_before)
            .map(rounded_hours)
    });
    let mut eligible = Vec::new();
    let mut excluded = Vec::new();
    let mut previews = Vec::new();
    let mut review_needed = false;
    for candidate in candidates {
        let free_before = candidate_free_before(candidate);
        let free_after = free_before.map(|free| (free - required_hours).max(0.0));
        let before_deadline = match (
            task.due_date,
            candidate.hours_before_deadline,
            free_before,
        ) {
            (Some(_), Some(hours), Some(_)) => hours.is_finite() && hours + 0.001 >= required_hours,
            (Some(_), None, _) => false,
            (None, _, _) => true,
            (Some(_), Some(_), None) => false,
        };
        let skills_unknown = !required_skills.is_empty() && !candidate.skills_known;
        let skills_missing = !required_skills.is_empty()
            && candidate.skills_known
            && !has_required_skills(&required_skills, &candidate.skills);
        let outside_team = !policy.permitted_team_ids.is_empty()
            && !candidate
                .team_id
                .is_some_and(|team| policy.permitted_team_ids.contains(&team));
        let outside_project = !policy.permitted_project_ids.is_empty()
            && !candidate
                .project_ids
                .iter()
                .any(|project| policy.permitted_project_ids.contains(project));
        let outside_pool = !policy.backup_pool.is_empty()
            && !policy.backup_pool.contains(&candidate.user_id);
        let reason = if Some(candidate.user_id) == task.assignee_id {
            Some(ExclusionReason::CurrentOwner)
        } else if !candidate.active {
            Some(ExclusionReason::Inactive)
        } else if candidate.same_branch == Some(false) {
            Some(ExclusionReason::OtherTenant)
        } else if outside_team || outside_project {
            Some(ExclusionReason::OutsideWorkspace)
        } else if outside_pool {
            Some(ExclusionReason::OutsideBackupPool)
        } else if candidate.on_leave {
            Some(ExclusionReason::OnLeave)
        } else if candidate.blocked {
            Some(ExclusionReason::BlockedByDependency)
        } else if candidate.circular_handoff {
            Some(ExclusionReason::CircularHandoff)
        } else if recent.contains(&candidate.user_id) {
            Some(ExclusionReason::RecentOwner)
        } else if skills_unknown {
            Some(ExclusionReason::UnknownSkills)
        } else if skills_missing {
            Some(ExclusionReason::MissingSkill)
        } else if free_before.is_none() {
            Some(ExclusionReason::UnknownAvailability)
        } else {
            let weekly = candidate.weekly_hours.unwrap_or(0.0).max(0.0);
            let committed = candidate.committed_hours.unwrap_or(0.0).max(0.0);
            let exceeds_ratio = policy.max_capacity_ratio.is_some_and(|ratio| {
                committed + required_hours > weekly * ratio.clamp(0.0, 1.0) + 0.001
            });
            let free = free_before.unwrap_or(0.0);
            if free + 0.001 < required_hours || exceeds_ratio {
                Some(ExclusionReason::InsufficientCapacity)
            } else {
                None
            }
        };
        if let Some(reason) = reason {
            if matches!(
                reason,
                ExclusionReason::UnknownSkills | ExclusionReason::UnknownAvailability
            ) {
                review_needed = true;
            }
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason,
            });
            previews.push(CandidatePreview {
                user_id: candidate.user_id,
                eligible: false,
                reason: Some(reason.code().to_string()),
                free_before: free_before.map(rounded_hours),
                free_after: free_after.map(rounded_hours),
                skills: candidate.skills.clone(),
                before_deadline,
                needs_review: matches!(
                    reason,
                    ExclusionReason::UnknownSkills | ExclusionReason::UnknownAvailability
                ),
            });
            continue;
        }
        let before = rounded_hours(free_before.unwrap_or(0.0));
        let after = rounded_hours(free_after.unwrap_or(0.0));
        eligible.push(EligibleCandidate {
            user_id: candidate.user_id,
            free_before: before,
            free_after: after,
            skills: candidate.skills.clone(),
            impact_days: 0,
            before_deadline,
            needs_review: false,
        });
        previews.push(CandidatePreview {
            user_id: candidate.user_id,
            eligible: true,
            reason: None,
            free_before: Some(before),
            free_after: Some(after),
            skills: candidate.skills.clone(),
            before_deadline,
            needs_review: false,
        });
    }
    eligible.sort_by(|left, right| {
        right
            .before_deadline
            .cmp(&left.before_deadline)
            .then_with(|| {
                right
                    .free_after
                    .partial_cmp(&left.free_after)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| left.impact_days.cmp(&right.impact_days))
            .then_with(|| left.user_id.cmp(&right.user_id))
    });
    let proposed = eligible.first();
    let automatic = policy.is_automatic_authorized(now) && !review_needed;
    let action = if proposed.is_none() {
        "blocked"
    } else if automatic {
        "automatic"
    } else {
        "propose"
    };
    let reason = if proposed.is_none() {
        "no_eligible_backup".to_string()
    } else if automatic {
        "eligible_backup".to_string()
    } else if policy.automatic_requested() {
        if review_needed {
            "review_required".to_string()
        } else {
            "delegation_inactive".to_string()
        }
    } else if review_needed {
        "review_required".to_string()
    } else {
        "eligible_backup".to_string()
    };
    RedistributionEvaluation {
        task_id: task.id,
        action: action.to_string(),
        proposed_assignee_id: proposed.map(|candidate| candidate.user_id),
        reason,
        requires_approval: action != "automatic",
        requires_review: review_needed || !intervention_due && policy.automatic_requested(),
        intervention_due,
        trigger_reason,
        last_owner_response_at: task.last_owner_response_at,
        original_due_at: task.due_date,
        blocked_by: Vec::new(),
        blocked_by_task_id: None,
        remaining_hours: remaining,
        capacity_before: proposed.map(|candidate| candidate.free_before),
        capacity_after: proposed.map(|candidate| candidate.free_after),
        owner_capacity_before,
        eligible,
        excluded,
        candidates: previews,
        policy_mode: policy.normalized_mode().to_string(),
        policy_active: policy.is_automatic_authorized(now) || !policy.automatic_requested(),
        moves_in_window: policy.moves_in_window,
        max_moves: policy.max_moves,
        cooldown_days: policy.cooldown_days,
    }
}

fn task_is_ready_status(status: &str) -> bool {
    !matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "done"
            | "complete"
            | "completed"
            | "resolved"
            | "canceled"
            | "cancelled"
            | "paused"
            | "on_hold"
            | "blocked"
            | "awaiting"
            | "waiting"
            | "pending_approval"
    )
}
