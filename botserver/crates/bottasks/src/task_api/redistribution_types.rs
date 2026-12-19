//! #4311 — redistribution policy, candidate and evaluation contracts.
//!
//! These types are shared by the pure evaluator, the HTTP handlers and the
//! deadline worker. Capacity and identity are always re-read from storage by
//! the handler; the client only supplies policy intent and optional candidate
//! hints.

use chrono::{DateTime, Utc};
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

/// Every candidate exclusion carries a stable machine code so the UI and
/// lead-facing exception list can explain why someone was not selectable.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExclusionReason {
    TaskNotRiskEligible,
    TaskBlocked,
    BlockedByDependency,
    CircularHandoff,
    CurrentOwner,
    Inactive,
    OnLeave,
    OtherTenant,
    OutsideWorkspace,
    OutsideBackupPool,
    RecentOwner,
    MissingSkill,
    UnknownSkills,
    UnknownAvailability,
    InsufficientCapacity,
    MaxMovesReached,
    NotDue,
}

impl ExclusionReason {
    pub fn code(self) -> &'static str {
        match self {
            Self::TaskNotRiskEligible => "task_not_risk_eligible",
            Self::TaskBlocked => "task_blocked",
            Self::BlockedByDependency => "blocked_by_dependency",
            Self::CircularHandoff => "circular_handoff",
            Self::CurrentOwner => "current_owner",
            Self::Inactive => "inactive",
            Self::OnLeave => "on_leave",
            Self::OtherTenant => "other_tenant",
            Self::OutsideWorkspace => "outside_workspace",
            Self::OutsideBackupPool => "outside_backup_pool",
            Self::RecentOwner => "recent_owner",
            Self::MissingSkill => "missing_skill",
            Self::UnknownSkills => "unknown_skills",
            Self::UnknownAvailability => "unknown_availability",
            Self::InsufficientCapacity => "insufficient_capacity",
            Self::MaxMovesReached => "max_moves_reached",
            Self::NotDue => "not_due",
        }
    }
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
    #[serde(default)]
    pub before_deadline: bool,
    #[serde(default)]
    pub needs_review: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CandidatePreview {
    pub user_id: Uuid,
    pub eligible: bool,
    pub reason: Option<String>,
    pub free_before: Option<f64>,
    pub free_after: Option<f64>,
    pub skills: Vec<String>,
    pub before_deadline: bool,
    pub needs_review: bool,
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

fn default_policy_mode() -> String {
    "propose".to_string()
}

fn default_trigger() -> String {
    "overdue".to_string()
}

fn default_grace_business_days() -> i64 {
    1
}

fn default_max_moves() -> i64 {
    1
}

fn default_cooldown_days() -> i64 {
    7
}

fn default_min_remaining() -> f64 {
    0.0
}

fn default_true() -> bool {
    true
}

fn default_weekly_hours() -> Option<f64> {
    Some(40.0)
}

/// Policy submitted to the redistribution preview/execute endpoints (#4311).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RedistributionPolicy {
    #[serde(default = "default_policy_mode")]
    pub mode: String,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub authorized_by: Option<Uuid>,
    #[serde(default)]
    pub authorized_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
    #[serde(default = "default_trigger")]
    pub trigger: String,
    #[serde(default = "default_grace_business_days")]
    pub grace_business_days: i64,
    #[serde(default)]
    pub permitted_team_ids: Vec<Uuid>,
    #[serde(default)]
    pub permitted_project_ids: Vec<Uuid>,
    #[serde(default)]
    pub required_skills: Vec<String>,
    #[serde(default)]
    pub backup_pool: Vec<Uuid>,
    #[serde(default = "default_max_moves")]
    pub max_moves: i64,
    #[serde(default = "default_cooldown_days")]
    pub cooldown_days: i64,
    #[serde(default)]
    pub moves_in_window: i64,
    #[serde(default = "default_true")]
    pub require_skills: bool,
    #[serde(default = "default_min_remaining")]
    pub min_remaining_hours: f64,
    #[serde(default)]
    pub max_capacity_ratio: Option<f64>,
}

impl Default for RedistributionPolicy {
    fn default() -> Self {
        Self {
            mode: default_policy_mode(),
            active: false,
            authorized_by: None,
            authorized_at: None,
            expires_at: None,
            trigger: default_trigger(),
            grace_business_days: default_grace_business_days(),
            permitted_team_ids: Vec::new(),
            permitted_project_ids: Vec::new(),
            required_skills: Vec::new(),
            backup_pool: Vec::new(),
            max_moves: default_max_moves(),
            cooldown_days: default_cooldown_days(),
            moves_in_window: 0,
            require_skills: true,
            min_remaining_hours: default_min_remaining(),
            max_capacity_ratio: None,
        }
    }
}

impl RedistributionPolicy {
    pub fn normalized_mode(&self) -> &'static str {
        let mode = self.mode.trim().to_ascii_lowercase();
        if mode == "automatic" || mode == "delegated_transfer" || mode == "delegated" {
            "automatic"
        } else {
            "propose"
        }
    }

    pub fn automatic_requested(&self) -> bool {
        self.normalized_mode() == "automatic"
    }

    /// Automatic handoff is allowed only with an explicit, active,
    /// unexpired delegation containing every required fact. Anything missing
    /// downgrades the move to a proposal for lead review.
    pub fn has_automatic_facts(&self) -> bool {
        self.normalized_mode() == "automatic"
            && self.active
            && self.authorized_by.is_some()
            && self.authorized_at.is_some()
            && !self.trigger.trim().is_empty()
            && self.grace_business_days >= 0
            && self.max_moves >= 1
            && self.cooldown_days >= 0
    }

    pub fn is_automatic_authorized(&self, now: DateTime<Utc>) -> bool {
        self.has_automatic_facts() && self.expires_at.map_or(true, |expires| expires > now)
    }
}

/// Caller-supplied candidate hints; the handler overwrites identity, leave,
/// skills, team/project membership and workload from authoritative storage.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RedistributionCandidateInput {
    pub user_id: Uuid,
    #[serde(default = "default_true")]
    pub active: bool,
    #[serde(default)]
    pub on_leave: bool,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default = "default_true")]
    pub skills_known: bool,
    #[serde(default)]
    pub team_id: Option<Uuid>,
    #[serde(default)]
    pub project_ids: Vec<Uuid>,
    #[serde(default = "default_weekly_hours")]
    pub weekly_hours: Option<f64>,
    #[serde(default)]
    pub committed_hours: Option<f64>,
    #[serde(default)]
    pub available_hours: Option<f64>,
    #[serde(default)]
    pub hours_before_deadline: Option<f64>,
    #[serde(default)]
    pub active_work_unknown: bool,
    #[serde(default)]
    pub same_branch: Option<bool>,
    #[serde(default)]
    pub blocked: bool,
    #[serde(default)]
    pub circular_handoff: bool,
}

/// Authoritative task snapshot used by redistribution evaluation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RedistributionTask {
    pub id: Uuid,
    pub status: String,
    pub assignee_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub due_date: Option<DateTime<Utc>>,
    pub estimated_hours: Option<f64>,
    pub actual_hours: Option<f64>,
    pub required_skills: Vec<String>,
    pub dependency_ids: Vec<Uuid>,
    pub dependency_statuses: Vec<(Uuid, String)>,
    pub dependency_assignee_ids: Vec<Uuid>,
    pub last_owner_response_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RedistributionEvaluation {
    pub task_id: Uuid,
    pub action: String,
    pub proposed_assignee_id: Option<Uuid>,
    pub reason: String,
    pub requires_approval: bool,
    pub requires_review: bool,
    pub intervention_due: bool,
    pub trigger_reason: String,
    pub last_owner_response_at: Option<DateTime<Utc>>,
    pub original_due_at: Option<DateTime<Utc>>,
    pub blocked_by: Vec<Uuid>,
    pub blocked_by_task_id: Option<Uuid>,
    pub remaining_hours: Option<f64>,
    pub capacity_before: Option<f64>,
    pub capacity_after: Option<f64>,
    pub owner_capacity_before: Option<f64>,
    pub eligible: Vec<EligibleCandidate>,
    pub excluded: Vec<ExcludedCandidate>,
    pub candidates: Vec<CandidatePreview>,
    pub policy_mode: String,
    pub policy_active: bool,
    pub moves_in_window: i64,
    pub max_moves: i64,
    pub cooldown_days: i64,
}
