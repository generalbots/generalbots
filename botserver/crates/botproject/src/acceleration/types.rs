//! #4293 — request/response types for the earlier-delivery simulator.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AccelerationRequest {
    pub months: Option<u32>,
    pub base_revision: Option<u64>,
    pub reporting_date: Option<NaiveDate>,
    pub baseline_slot: Option<u8>,
    pub pinned_task_ids: Vec<Uuid>,
    pub rejected_candidate_ids: Vec<String>,
    pub linked_goals: Vec<LinkedGoalMilestone>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkedGoalMilestone {
    pub goal_id: String,
    pub title: String,
    #[serde(default)]
    pub milestone_task_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GoalMilestoneImpact {
    pub goal_id: String,
    pub title: String,
    pub milestone_task_id: Option<Uuid>,
    pub baseline_date: Option<NaiveDate>,
    pub projected_date: Option<NaiveDate>,
    pub shift_working_days: i64,
    pub at_risk: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccelerationMove {
    pub kind: String,
    pub task_id: Uuid,
    pub task_name: String,
    pub from_resource_id: Option<Uuid>,
    pub from_resource_name: Option<String>,
    pub to_resource_id: Option<Uuid>,
    pub to_resource_name: Option<String>,
    pub from_date: Option<NaiveDate>,
    pub to_date: Option<NaiveDate>,
    pub hours: f32,
    pub cost_delta: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeakLoad {
    pub before_hours: f64,
    pub before_capacity: f64,
    pub after_hours: f64,
    pub after_capacity: f64,
    pub overload_hours: f64,
    pub resource_id: Option<Uuid>,
    pub resource_name: Option<String>,
    pub date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccelerationBottleneck {
    pub kind: String,
    pub task_id: Option<Uuid>,
    pub task_name: Option<String>,
    pub resource_id: Option<Uuid>,
    pub resource_name: Option<String>,
    pub date: Option<NaiveDate>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControllingActivity {
    pub task_id: Uuid,
    pub name: String,
    pub start_date: NaiveDate,
    pub finish_date: NaiveDate,
    pub duration_days: u32,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccelerationTaskUpdate {
    pub task_id: Uuid,
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccelerationAssignmentUpdate {
    pub assignment_id: Uuid,
    pub task_id: Uuid,
    pub resource_id: Uuid,
    pub resource_name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub units: f32,
    pub work_hours: f32,
    pub cost: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccelerationCandidate {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub description: String,
    pub finish_date: NaiveDate,
    pub feasible: bool,
    pub meets_target: bool,
    pub gap_working_days: i64,
    pub roster_increase: u32,
    pub new_commitments: u32,
    pub moves: Vec<AccelerationMove>,
    pub driving_path_ids: Vec<Uuid>,
    pub driving_path: Vec<String>,
    pub bottleneck: Option<AccelerationBottleneck>,
    pub peak_load: PeakLoad,
    pub cost_delta: f64,
    pub residual_risks: Vec<String>,
    pub assumptions: Vec<String>,
    pub goal_milestones: Vec<GoalMilestoneImpact>,
    pub pinned: bool,
    pub rejected: bool,
    pub approved: bool,
    pub task_updates: Vec<AccelerationTaskUpdate>,
    pub assignment_updates: Vec<AccelerationAssignmentUpdate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccelerationSimulation {
    pub project_id: Uuid,
    pub project_name: String,
    pub revision: u64,
    pub revision_bound: bool,
    pub baseline_preserved: bool,
    pub actuals_preserved: bool,
    pub scope_preserved: bool,
    pub roster_count: usize,
    pub reporting_date: Option<NaiveDate>,
    pub baseline_slot: u8,
    pub baseline_name: Option<String>,
    pub baseline_revision: Option<u32>,
    pub baseline_finish: Option<NaiveDate>,
    pub original_finish: NaiveDate,
    pub requested_finish: NaiveDate,
    /// Aliases kept alongside finish names for clients that label them dates.
    pub original_date: NaiveDate,
    pub requested_date: NaiveDate,
    pub months_requested: u32,
    pub month_end_rule: String,
    pub feasible: bool,
    pub earliest_feasible_finish: NaiveDate,
    pub gap_working_days: i64,
    pub gap_months: i64,
    pub why_not_earlier: Vec<String>,
    pub controlling_activities: Vec<ControllingActivity>,
    pub candidates: Vec<AccelerationCandidate>,
    pub assumptions: Vec<String>,
    pub evidence_assumptions: Vec<String>,
    pub linked_goals: Vec<GoalMilestoneImpact>,
    pub residual_risks: Vec<String>,
    pub approval_required: bool,
    pub proposed_change: bool,
}
