//! #4270 — wire model for linking key results to engineering milestones.
//!
//! The link is evidence-only by default. Only an explicit `accepted` or
//! `committed` measurement choice moves the key result, and scheduled finish or
//! 100% work-complete never implies formal acceptance.

use super::*;
use chrono::DateTime;
use serde::{Deserialize, Serialize};

/// How linked milestones affect the key result's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeasurementMode {
    EvidenceOnly,
    Accepted,
    Committed,
}

impl Default for MeasurementMode {
    fn default() -> Self {
        Self::EvidenceOnly
    }
}

impl MeasurementMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::EvidenceOnly => "evidence_only",
            Self::Accepted => "accepted",
            Self::Committed => "committed",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "evidence_only" | "evidence" | "default" => Some(Self::EvidenceOnly),
            "accepted" | "accepted_milestones" => Some(Self::Accepted),
            "committed" | "committed_milestones" => Some(Self::Committed),
            _ => None,
        }
    }

    pub fn changes_tracking(self) -> bool {
        !matches!(self, Self::EvidenceOnly)
    }
}

/// Explicit gate decisions. The history is append-only: a rejection or a
/// reopening adds a row, it never erases an earlier acceptance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateEventType {
    Submitted,
    Accepted,
    Rejected,
    Reopened,
}

impl GateEventType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Submitted => "submitted",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::Reopened => "reopened",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "submitted" | "submit" | "awaiting_acceptance" => Some(Self::Submitted),
            "accepted" | "accept" | "sign" | "signed" => Some(Self::Accepted),
            "rejected" | "reject" => Some(Self::Rejected),
            "reopened" | "reopen" => Some(Self::Reopened),
            _ => None,
        }
    }
}

/// Derived display state of one milestone gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateState {
    Scheduled,
    WorkComplete,
    AwaitingAcceptance,
    Accepted,
    Rejected,
    Reopened,
}

impl GateState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::WorkComplete => "work_complete",
            Self::AwaitingAcceptance => "awaiting_acceptance",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::Reopened => "reopened",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MilestoneBlocker {
    /// Predecessor task id.
    pub id: Uuid,
    pub predecessor_id: Uuid,
    pub name: String,
    pub dependency_type: String,
    pub state: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MilestoneInfo {
    pub id: Uuid,
    pub source_uid: Option<i64>,
    pub project_id: Uuid,
    pub project_name: String,
    pub project_revision: u64,
    pub name: String,
    pub wbs: String,
    pub outline_level: u32,
    pub scheduled_finish: Option<String>,
    pub baseline_finish: Option<String>,
    pub forecast_finish: Option<String>,
    pub owner: Option<String>,
    pub owner_ids: Vec<Uuid>,
    pub blockers: Vec<MilestoneBlocker>,
    pub driving_predecessor: Option<MilestoneBlocker>,
    pub work_complete: bool,
    pub committed: bool,
    pub state: GateState,
    pub measurement_mode: MeasurementMode,
    pub acceptance_criteria: Option<String>,
    pub approver_id: Option<Uuid>,
    pub approver_name: Option<String>,
    pub evidence_ref: Option<String>,
    pub evidence_at: Option<DateTime<Utc>>,
    pub accepted_at: Option<DateTime<Utc>>,
    pub accepted_revision: Option<u64>,
    pub review_state: Option<String>,
    pub review_reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MilestoneEventView {
    pub id: Uuid,
    pub link_id: Uuid,
    pub project_id: Uuid,
    pub milestone_id: Uuid,
    pub event_type: GateEventType,
    pub project_revision: u64,
    pub evidence_ref: Option<String>,
    pub note: Option<String>,
    pub actor_id: Uuid,
    pub actor_name: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MilestoneLinkView {
    pub id: Uuid,
    pub key_result_id: Uuid,
    pub project_id: Uuid,
    pub milestone_id: Uuid,
    pub resolved_milestone_id: Option<Uuid>,
    pub project_name: Option<String>,
    pub milestone_name: Option<String>,
    pub wbs: Option<String>,
    pub baseline_finish: Option<String>,
    pub forecast_finish: Option<String>,
    pub owner: Option<String>,
    pub blockers: Vec<MilestoneBlocker>,
    pub driving_predecessor: Option<MilestoneBlocker>,
    pub work_complete: bool,
    pub committed: bool,
    pub state: GateState,
    pub measurement_mode: MeasurementMode,
    pub acceptance_criteria: Option<String>,
    pub approver_id: Option<Uuid>,
    pub approver_name: Option<String>,
    pub active: bool,
    pub evidence_ref: Option<String>,
    pub evidence_at: Option<DateTime<Utc>>,
    pub accepted_at: Option<DateTime<Utc>>,
    pub accepted_revision: Option<u64>,
    pub project_revision: Option<u64>,
    pub review_state: Option<String>,
    pub review_reasons: Vec<String>,
    pub events: Vec<MilestoneEventView>,
}

/// Preview of the effect the chosen measurement would have on existing
/// tracking, including conflicts with live metric sources or AutoTask runs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackingEffect {
    pub measurement_mode: MeasurementMode,
    pub tracks_key_result: bool,
    pub numerator: u32,
    pub denominator: u32,
    pub ratio: f64,
    pub start_value: f64,
    pub current_value: f64,
    pub target_value: f64,
    pub measured_value: Option<f64>,
    pub would_change: bool,
    pub acceptance_criteria: Option<String>,
    pub approver_id: Option<Uuid>,
    pub approver_name: Option<String>,
    pub existing_source_kind: Option<String>,
    pub existing_source_is_manual: bool,
    pub active_autotask_run: bool,
    pub conflicts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MilestoneLinksResponse {
    pub key_result_id: Uuid,
    pub project_id: Option<Uuid>,
    pub project_revision: Option<u64>,
    pub measurement_mode: MeasurementMode,
    pub numerator: u32,
    pub denominator: u32,
    pub ratio: f64,
    pub preview: TrackingEffect,
    pub links: Vec<MilestoneLinkView>,
    pub events: Vec<MilestoneEventView>,
    pub change_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MilestoneGateEventResponse {
    #[serde(flatten)]
    pub snapshot: MilestoneLinksResponse,
    pub event: MilestoneEventView,
    pub replayed: bool,
    pub changed: bool,
    pub check_in_id: Option<Uuid>,
    pub previous_value: Option<f64>,
    pub new_value: Option<f64>,
}

/// One project milestone candidate in the shared picker.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMilestoneLinkView {
    pub link_id: Uuid,
    pub key_result_id: Uuid,
    pub key_result_title: String,
    pub objective_id: Uuid,
    pub objective_title: String,
    pub state: GateState,
    pub measurement_mode: MeasurementMode,
    pub evidence_ref: Option<String>,
    pub accepted_at: Option<DateTime<Utc>>,
    pub accepted_revision: Option<u64>,
    pub review_state: Option<String>,
    pub review_reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMilestonesResponse {
    pub project_id: Uuid,
    pub project_name: String,
    pub project_revision: u64,
    pub milestones: Vec<MilestoneInfo>,
    pub links: Vec<ProjectMilestoneLinkView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewMilestoneGate {
    pub key_result_id: Uuid,
    pub key_result_title: String,
    pub objective_id: Uuid,
    pub objective_title: String,
    pub period: String,
    pub owner_id: Uuid,
    pub owner_name: Option<String>,
    pub project_id: Uuid,
    pub project_name: Option<String>,
    pub project_revision: Option<u64>,
    pub milestone_id: Uuid,
    pub milestone_name: String,
    pub wbs: String,
    pub state: GateState,
    pub measurement_mode: MeasurementMode,
    pub accepted_by_measurement: bool,
    pub missed: bool,
    pub blocked: bool,
    pub driving_predecessor: Option<MilestoneBlocker>,
    pub review_state: Option<String>,
    pub review_reasons: Vec<String>,
    pub evidence_ref: Option<String>,
    pub numerator: u32,
    pub denominator: u32,
}

// ------------------------------------------------------------------ requests

#[derive(Debug, Clone, Deserialize, Default)]
pub struct MilestoneLinkBody {
    pub project_id: Option<Uuid>,
    #[serde(default)]
    pub milestone_ids: Option<Vec<Uuid>>,
    #[serde(default)]
    pub milestone_id: Option<Uuid>,
    #[serde(default, alias = "measurement")]
    pub measurement_mode: Option<String>,
    #[serde(default)]
    pub acceptance_criteria: Option<String>,
    #[serde(default)]
    pub approver_id: Option<Uuid>,
    #[serde(
        default,
        alias = "expected_project_revision",
        alias = "base_revision",
        alias = "revision"
    )]
    pub project_revision: Option<u64>,
    #[serde(default, alias = "evidence_reference")]
    pub evidence_ref: Option<String>,
}
