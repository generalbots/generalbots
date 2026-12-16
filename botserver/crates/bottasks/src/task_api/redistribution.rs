//! #4301/#4311 — redistribution groundwork for overdue human work.
//!
//! Selection is pure: a backup must be active in the same tenant, have the
//! required skills when the policy asks for them, not be blocked, and have
//! enough free capacity for the remaining effort. Dependencies that still
//! block the task veto any transfer so a blocked owner is not penalized.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BackupCandidate {
    pub user_id: Uuid,
    pub active: bool,
    pub same_branch: bool,
    pub skills: Vec<String>,
    pub free_hours: f64,
    pub blocked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskContext {
    pub task_id: Uuid,
    pub current_assignee: Option<Uuid>,
    pub required_skills: Vec<String>,
    pub remaining_hours: Option<f64>,
    pub blocked_by_incomplete_dependency: bool,
    pub terminal: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExclusionReason {
    TerminalTask,
    BlockedDependency,
    SameOwner,
    Inactive,
    OtherTenant,
    Overloaded,
    MissingSkill,
    UnknownEffort,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExcludedCandidate {
    pub user_id: Uuid,
    pub reason: ExclusionReason,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EligibleCandidate {
    pub user_id: Uuid,
    pub free_before: f64,
    pub free_after: f64,
    pub skills: Vec<String>,
    pub impact_days: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RedistributionPreview {
    pub task_id: Uuid,
    pub proposed_assignee: Option<Uuid>,
    pub eligible: Vec<EligibleCandidate>,
    pub excluded: Vec<ExcludedCandidate>,
    pub requires_approval: bool,
    pub reason: Option<ExclusionReason>,
}

fn has_required_skills(required: &[String], candidate: &[String]) -> bool {
    if required.is_empty() {
        return true;
    }
    let normalized: Vec<String> = candidate
        .iter()
        .map(|skill| skill.trim().to_ascii_lowercase())
        .collect();
    required.iter().all(|skill| {
        let wanted = skill.trim().to_ascii_lowercase();
        wanted.is_empty() || normalized.contains(&wanted)
    })
}

fn rounded_hours(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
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
            reason: Some(ExclusionReason::TerminalTask),
        };
    }
    if task.blocked_by_incomplete_dependency {
        return RedistributionPreview {
            task_id: task.task_id,
            proposed_assignee: None,
            eligible: Vec::new(),
            excluded: Vec::new(),
            requires_approval,
            reason: Some(ExclusionReason::BlockedDependency),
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
                reason: Some(ExclusionReason::UnknownEffort),
            };
        }
    };

    let mut eligible = Vec::new();
    let mut excluded = Vec::new();
    for candidate in candidates {
        if Some(candidate.user_id) == task.current_assignee {
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason: ExclusionReason::SameOwner,
            });
            continue;
        }
        if !candidate.active {
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason: ExclusionReason::Inactive,
            });
            continue;
        }
        if !candidate.same_branch {
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason: ExclusionReason::OtherTenant,
            });
            continue;
        }
        if candidate.blocked {
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason: ExclusionReason::BlockedDependency,
            });
            continue;
        }
        if !has_required_skills(&task.required_skills, &candidate.skills) {
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason: ExclusionReason::MissingSkill,
            });
            continue;
        }
        if candidate.free_hours + 0.001 < remaining {
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason: ExclusionReason::Overloaded,
            });
            continue;
        }
        let free_before = rounded_hours(candidate.free_hours.max(0.0));
        let free_after = rounded_hours((candidate.free_hours - remaining).max(0.0));
        let overflow = candidate.free_hours.max(0.0) - remaining;
        let impact_days = if overflow >= 0.0 {
            0
        } else {
            (-overflow / 8.0).ceil() as i64
        };
        eligible.push(EligibleCandidate {
            user_id: candidate.user_id,
            free_before,
            free_after,
            skills: candidate.skills.clone(),
            impact_days,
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
        Some(ExclusionReason::Overloaded)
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

fn default_active() -> bool {
    true
}

fn default_weekly_hours() -> Option<f64> {
    Some(40.0)
}

/// Policy submitted to the redistribution preview/execute endpoints (#4311).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedistributionPolicy {
    #[serde(default = "default_policy_mode")]
    pub mode: String,
    #[serde(default)]
    pub authorized_by: Option<Uuid>,
    #[serde(default)]
    pub require_skills: bool,
    #[serde(default = "default_min_remaining")]
    pub min_remaining_hours: f64,
    #[serde(default)]
    pub max_capacity_ratio: Option<f64>,
}

fn default_policy_mode() -> String {
    "approval_required".to_string()
}

fn default_min_remaining() -> f64 {
    0.0
}

impl Default for RedistributionPolicy {
    fn default() -> Self {
        Self {
            mode: default_policy_mode(),
            authorized_by: None,
            require_skills: false,
            min_remaining_hours: default_min_remaining(),
            max_capacity_ratio: None,
        }
    }
}

/// Caller-supplied candidate attributes; capacity is recomputed from the
/// branch's live open tasks by the handler before evaluation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedistributionCandidateInput {
    pub user_id: Uuid,
    #[serde(default = "default_active")]
    pub active: bool,
    #[serde(default)]
    pub on_leave: bool,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default = "default_weekly_hours")]
    pub weekly_hours: Option<f64>,
    #[serde(default)]
    pub committed_hours: Option<f64>,
    #[serde(default)]
    pub active_work_unknown: bool,
    #[serde(default)]
    pub same_branch: Option<bool>,
    #[serde(default)]
    pub blocked: bool,
}

/// Authoritative task snapshot used by redistribution evaluation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedistributionTask {
    pub id: Uuid,
    pub status: String,
    pub assignee_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub due_date: Option<chrono::DateTime<chrono::Utc>>,
    pub estimated_hours: Option<f64>,
    pub actual_hours: Option<f64>,
    pub required_skills: Vec<String>,
    pub dependency_ids: Vec<Uuid>,
    pub dependency_statuses: Vec<(Uuid, String)>,
    pub dependency_assignee_ids: Vec<Uuid>,
    pub last_owner_response_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedistributionEvaluation {
    pub task_id: Uuid,
    pub action: String,
    pub proposed_assignee_id: Option<Uuid>,
    pub reason: String,
    pub remaining_hours: Option<f64>,
    pub capacity_before: Option<f64>,
    pub capacity_after: Option<f64>,
    pub eligible: Vec<EligibleCandidate>,
    pub excluded: Vec<ExcludedCandidate>,
}

fn task_is_ready(status: &str) -> bool {
    !matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "done" | "complete" | "completed" | "resolved" | "canceled" | "cancelled" | "paused"
            | "on_hold"
    )
}

/// Evaluates transfer eligibility for the reviewed plan. Blocked dependencies,
/// terminal/paused work, missing skills, leave/overload and unknown capacity
/// all exclude candidates with explicit reasons; ownership stays intact when
/// no feasible backup exists.
pub fn evaluate_redistribution(
    task: &RedistributionTask,
    candidates: &[RedistributionCandidateInput],
    policy: &RedistributionPolicy,
    recent_owners: &[(Uuid, chrono::DateTime<chrono::Utc>)],
    now: chrono::DateTime<chrono::Utc>,
) -> RedistributionEvaluation {
    let remaining = remaining_hours(task.estimated_hours, task.actual_hours);
    if !task_is_ready(&task.status) {
        return RedistributionEvaluation {
            task_id: task.id,
            action: "blocked".to_string(),
            proposed_assignee_id: None,
            reason: "task_not_risk_eligible".to_string(),
            remaining_hours: remaining,
            capacity_before: None,
            capacity_after: None,
            eligible: Vec::new(),
            excluded: Vec::new(),
        };
    }
    let blocked_dependency = task.dependency_statuses.iter().any(|(dependency_id, status)| {
        task.dependency_ids.contains(dependency_id) && !task_is_ready(status)
    });
    if blocked_dependency {
        return RedistributionEvaluation {
            task_id: task.id,
            action: "blocked".to_string(),
            proposed_assignee_id: None,
            reason: "blocked_dependency".to_string(),
            remaining_hours: remaining,
            capacity_before: None,
            capacity_after: None,
            eligible: Vec::new(),
            excluded: Vec::new(),
        };
    }
    let Some(required_hours) = remaining else {
        return RedistributionEvaluation {
            task_id: task.id,
            action: "blocked".to_string(),
            proposed_assignee_id: None,
            reason: "unknown_effort".to_string(),
            remaining_hours: remaining,
            capacity_before: None,
            capacity_after: None,
            eligible: Vec::new(),
            excluded: Vec::new(),
        };
    };
    if required_hours < policy.min_remaining_hours.max(0.0) {
        return RedistributionEvaluation {
            task_id: task.id,
            action: "blocked".to_string(),
            proposed_assignee_id: None,
            reason: "below_minimum_remaining".to_string(),
            remaining_hours: remaining,
            capacity_before: None,
            capacity_after: None,
            eligible: Vec::new(),
            excluded: Vec::new(),
        };
    }
    let cooldown_cutoff = now - chrono::Duration::hours(24);
    let recent: Vec<Uuid> = recent_owners
        .iter()
        .filter(|(_, at)| *at >= cooldown_cutoff)
        .map(|(id, _)| *id)
        .collect();
    let current_free = task.assignee_id.and_then(|owner| {
        candidates
            .iter()
            .find(|candidate| candidate.user_id == owner)
            .and_then(|candidate| {
                candidate.weekly_hours.map(|weekly| {
                    (weekly - candidate.committed_hours.unwrap_or(0.0)).max(0.0)
                })
            })
    });
    let mut eligible = Vec::new();
    let mut excluded = Vec::new();
    for candidate in candidates {
        if Some(candidate.user_id) == task.assignee_id {
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason: ExclusionReason::SameOwner,
            });
            continue;
        }
        if !candidate.active {
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason: ExclusionReason::Inactive,
            });
            continue;
        }
        if candidate.same_branch == Some(false) {
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason: ExclusionReason::OtherTenant,
            });
            continue;
        }
        if candidate.on_leave || candidate.blocked || recent.contains(&candidate.user_id) {
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason: if candidate.blocked {
                    ExclusionReason::BlockedDependency
                } else {
                    ExclusionReason::Inactive
                },
            });
            continue;
        }
        if policy.require_skills && !has_required_skills(&task.required_skills, &candidate.skills) {
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason: ExclusionReason::MissingSkill,
            });
            continue;
        }
        if candidate.active_work_unknown {
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason: ExclusionReason::UnknownEffort,
            });
            continue;
        }
        let weekly = candidate.weekly_hours.unwrap_or(40.0).max(0.0);
        let committed = candidate.committed_hours.unwrap_or(0.0).max(0.0);
        let free_before = (weekly - committed).max(0.0);
        let limit = policy
            .max_capacity_ratio
            .map(|ratio| weekly * ratio.clamp(0.0, 1.0))
            .unwrap_or(weekly);
        if free_before + 0.001 < required_hours || free_before > limit + 0.001 && free_before < required_hours {
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason: ExclusionReason::Overloaded,
            });
            continue;
        }
        if free_before + 0.001 < required_hours {
            excluded.push(ExcludedCandidate {
                user_id: candidate.user_id,
                reason: ExclusionReason::Overloaded,
            });
            continue;
        }
        let free_after = (free_before - required_hours).max(0.0);
        eligible.push(EligibleCandidate {
            user_id: candidate.user_id,
            free_before: rounded_hours(free_before),
            free_after: rounded_hours(free_after),
            skills: candidate.skills.clone(),
            impact_days: 0,
        });
    }
    eligible.sort_by(|left, right| {
        right
            .free_after
            .partial_cmp(&left.free_after)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.user_id.cmp(&right.user_id))
    });
    let proposed = eligible.first().map(|candidate| candidate.user_id);
    let capacity_after = eligible.first().map(|candidate| candidate.free_after);
    let action = if proposed.is_none() {
        "blocked"
    } else if policy.mode.eq_ignore_ascii_case("automatic") {
        "automatic"
    } else {
        "propose"
    };
    let reason = if proposed.is_none() {
        "no_eligible_backup".to_string()
    } else {
        "eligible_backup".to_string()
    };
    RedistributionEvaluation {
        task_id: task.id,
        action: action.to_string(),
        proposed_assignee_id: proposed,
        reason,
        remaining_hours: remaining,
        capacity_before: current_free.map(rounded_hours),
        capacity_after,
        eligible,
        excluded,
    }
}

/// Localized-free reason code for a rejected manual transfer.
pub fn stale_plan_refusal(current_updated_at: Option<chrono::DateTime<chrono::Utc>>, expected: Option<chrono::DateTime<chrono::Utc>>) -> bool {
    match (current_updated_at, expected) {
        (Some(current), Some(expected)) => current != expected,
        _ => false,
    }
}
