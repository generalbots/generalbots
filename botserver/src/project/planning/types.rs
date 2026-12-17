//! #4287–#4293 — typed Project planning draft model. Kept outside the core
//! `types.rs` so the planning flow can evolve without touching persisted
//! project records; nothing here is stored in `projects` until the explicit
//! publish operation succeeds.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::project::{DependencyType, ProjectSettings};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DraftStatus {
    Draft,
    Published,
    Cancelled,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PlanningTaskKind {
    Work,
    Milestone,
    Summary,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EstimateProvenance {
    User,
    Template,
    ModelInferred,
    Illustrative,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EstimateRange {
    pub low_hours: f32,
    pub high_hours: f32,
    pub confidence: f32,
    pub provenance: EstimateProvenance,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlanningDependency {
    pub predecessor_id: Uuid,
    pub dependency_type: DependencyType,
    pub lag_days: i32,
    #[serde(default = "default_true")]
    pub hard: bool,
    #[serde(default)]
    pub allow_overlap: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RoleDemand {
    pub discipline: String,
    pub headcount: u32,
    pub hours: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlanningTask {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub sibling_order: u32,
    pub wbs: String,
    pub outline_level: u32,
    pub name: String,
    pub description: Option<String>,
    pub deliverable: Option<String>,
    pub acceptance_criteria: Vec<String>,
    pub kind: PlanningTaskKind,
    pub effort: Option<EstimateRange>,
    pub required_disciplines: Vec<String>,
    pub required_qualifications: Vec<String>,
    pub resource_demand: Vec<RoleDemand>,
    pub duration_days: Option<u32>,
    pub lead_time_days: u32,
    pub dependencies: Vec<PlanningDependency>,
    pub source_uid: Option<String>,
    pub owner_id: Option<Uuid>,
    pub milestone_owner: Option<Uuid>,
    pub goal_id: Option<Uuid>,
    pub is_approval_gate: bool,
    pub illustrative_gate: bool,
    pub locked: bool,
    pub manual: bool,
    pub pinned: bool,
    pub allow_overlap: bool,
    pub start_constraint: Option<NaiveDate>,
    pub actual_start: Option<NaiveDate>,
    pub actual_finish: Option<NaiveDate>,
    pub percent_complete: u8,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AvailabilityInterval {
    pub start: NaiveDate,
    pub end: NaiveDate,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExistingBooking {
    pub project_id: Option<Uuid>,
    pub task_id: Option<Uuid>,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub hours_per_day: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RosterMember {
    pub id: Uuid,
    pub name: String,
    pub role: String,
    pub skills: Vec<String>,
    pub qualifications: Vec<String>,
    pub availability: Vec<AvailabilityInterval>,
    pub shifts: Vec<String>,
    pub absences: Vec<AvailabilityInterval>,
    /// 100 = full time. 50 = half-time (four hours on an eight-hour day).
    pub capacity_percent: f32,
    pub hours_per_day: Option<f32>,
    pub existing_bookings: Vec<ExistingBooking>,
    pub locked: bool,
    pub excluded: bool,
    pub private_calendar: bool,
    pub cost_rate: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RosterSnapshot {
    pub id: String,
    pub revision: String,
    pub captured_at: DateTime<Utc>,
    pub permission_scope: String,
    #[serde(default)]
    pub stale: bool,
    pub members: Vec<RosterMember>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AllocationInterval {
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub hours_per_day: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProposedAssignment {
    pub id: Uuid,
    pub task_id: Uuid,
    pub resource_id: Uuid,
    pub owner: bool,
    pub hours: f32,
    pub units: f32,
    pub intervals: Vec<AllocationInterval>,
    pub reason: String,
    pub alternatives: Vec<Uuid>,
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UnfilledWork {
    pub task_id: Uuid,
    pub role_or_skill: String,
    pub hours: f32,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct AllocationPlan {
    pub revision: u32,
    pub assignments: Vec<ProposedAssignment>,
    pub unfilled: Vec<UnfilledWork>,
    pub vacancies: Vec<UnfilledWork>,
    pub capacity: Vec<CapacityCell>,
    pub total_assigned_hours: f32,
    pub total_unfilled_hours: f32,
    pub eligible_headcount: u32,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CapacityCell {
    pub resource_id: Uuid,
    pub discipline: String,
    pub week_start: NaiveDate,
    pub capacity_hours: f32,
    pub booked_hours: f32,
    pub remaining_hours: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskScheduleEntry {
    pub task_id: Uuid,
    pub name: String,
    pub wbs: String,
    pub early_start: NaiveDate,
    pub early_finish: NaiveDate,
    pub late_start: NaiveDate,
    pub late_finish: NaiveDate,
    pub total_float_days: i64,
    pub free_float_days: i64,
    pub is_critical: bool,
    pub is_near_critical: bool,
    pub is_milestone: bool,
    pub duration_days: u32,
    pub work_hours: f32,
    pub resource_constrained_start: Option<NaiveDate>,
    pub resource_constrained_finish: Option<NaiveDate>,
    pub driving_predecessors: Vec<Uuid>,
    pub flagged: Option<String>,
    /// #4288 — keep computed dates distinct from a source constraint and a
    /// user lock/pin/manual flag on the same draft task.
    #[serde(default)]
    pub source_start_constraint: Option<NaiveDate>,
    #[serde(default)]
    pub user_locked: bool,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub manual: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DisciplineEffort {
    pub discipline: String,
    pub hours: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CostSummary {
    pub currency: String,
    pub known_cost: f64,
    pub unrated_hours: f32,
    pub unstaffed_hours: f32,
    pub total_hours: f32,
    pub partial: bool,
    pub low_cost: f64,
    pub high_cost: f64,
    pub summary_rows_excluded: bool,
    pub approved_baseline: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeliveryForecast {
    pub finish: NaiveDate,
    pub target: Option<NaiveDate>,
    pub shortfall_working_days: i64,
    pub meets_target: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ScheduleOutput {
    pub version: u32,
    pub project_start: NaiveDate,
    pub project_finish: NaiveDate,
    pub target_finish: Option<NaiveDate>,
    pub shortfall_working_days: i64,
    pub meets_target: bool,
    pub resource_constrained_finish: Option<NaiveDate>,
    pub tasks: Vec<TaskScheduleEntry>,
    pub critical_path: Vec<Uuid>,
    pub near_critical_path: Vec<Uuid>,
    pub cycles: Vec<Uuid>,
    pub unsupported_constraints: Vec<String>,
    pub effort_by_discipline: Vec<DisciplineEffort>,
    pub unstaffed_effort: Vec<DisciplineEffort>,
    pub cost: CostSummary,
    pub resource_overload_hours: f32,
    pub milestone_traces: Vec<MilestoneTrace>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MilestoneTrace {
    pub milestone_id: Uuid,
    pub milestone_name: String,
    pub date: NaiveDate,
    pub chain: Vec<Uuid>,
    pub explanation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct WbsValidation {
    pub valid: bool,
    pub errors: Vec<WbsValidationError>,
    pub unresolved_questions: Vec<String>,
    pub batch_size: u32,
    pub resumable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WbsValidationError {
    pub code: String,
    pub message: String,
    pub task_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct WbsChangePreview {
    pub scope: String,
    pub added: Vec<Uuid>,
    pub updated: Vec<Uuid>,
    pub preserved: Vec<Uuid>,
    pub removed: Vec<Uuid>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LevelingMove {
    pub id: Uuid,
    pub task_id: Uuid,
    pub task_name: String,
    pub resource_id: Uuid,
    pub resource_name: String,
    pub original_start: NaiveDate,
    pub proposed_start: NaiveDate,
    pub original_finish: NaiveDate,
    pub proposed_finish: NaiveDate,
    pub daily_hours_before: f32,
    pub daily_hours_after: f32,
    pub float_before_days: i64,
    pub float_after_days: i64,
    pub reason: String,
    pub accepted: bool,
    pub pinned: bool,
    pub rejected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Bottleneck {
    pub resource_id: Option<Uuid>,
    pub resource_name: String,
    pub scarce_role: String,
    pub date_start: NaiveDate,
    pub date_end: NaiveDate,
    pub deficit_hours: f32,
    pub affected_gate_id: Option<Uuid>,
    pub affected_gate_name: Option<String>,
    pub reason: String,
    pub alternatives: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct LevelingResult {
    pub revision: u32,
    pub scope: String,
    pub moves: Vec<LevelingMove>,
    pub unresolved: Vec<Bottleneck>,
    pub overloaded_hours_before: f32,
    pub overloaded_hours_after: f32,
    pub affected_milestones: Vec<Uuid>,
    pub proven_infeasible: bool,
    pub stopped_at_time_limit: bool,
    pub explanation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SimulationAlternative {
    pub id: String,
    pub label: String,
    pub feasible: bool,
    pub finish_date: NaiveDate,
    pub gap_months: f32,
    pub gap_days: i64,
    pub moved_people: Vec<Uuid>,
    pub peak_load: f32,
    pub cost_delta: f64,
    pub driving_path: Vec<Uuid>,
    pub controlling_activities: Vec<String>,
    pub bottleneck: Option<Bottleneck>,
    pub residual_risks: Vec<String>,
    pub assumptions: Vec<String>,
    pub goals_effects: Vec<GoalEffect>,
    pub explanation: String,
    #[serde(skip)]
    pub proposed_tasks: Vec<PlanningTask>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GoalEffect {
    pub milestone_id: Uuid,
    pub goal_id: Uuid,
    pub original_date: NaiveDate,
    pub proposed_date: NaiveDate,
    pub delta_days: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SimulationResult {
    pub revision: u32,
    pub input_hash: String,
    pub original_finish: NaiveDate,
    pub requested_target: NaiveDate,
    pub months_earlier: i32,
    pub baseline_preserved: bool,
    pub roster_headcount: u32,
    pub alternatives: Vec<SimulationAlternative>,
    pub selected_alternative_id: Option<String>,
    pub explanation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DownstreamAction {
    pub kind: String,
    pub target: String,
    pub status: String,
    pub attempts: u32,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PublishReceipt {
    pub idempotency_key: String,
    pub draft_id: Uuid,
    pub draft_revision: u32,
    pub project_id: Uuid,
    pub task_ids: Vec<Uuid>,
    pub assignment_ids: Vec<Uuid>,
    pub resource_ids: Vec<Uuid>,
    pub revision_id: String,
    pub committed_at: DateTime<Utc>,
    pub reconciliation_state: String,
    pub downstream: Vec<DownstreamAction>,
    pub goals_links: Vec<PublishedGoalLink>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PublishedGoalLink {
    pub milestone_id: Uuid,
    pub goal_id: Uuid,
    pub projection_date: NaiveDate,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ExportCapabilities {
    pub xml: bool,
    pub mpp: bool,
    pub mpp_label: String,
    pub source_uids_preserved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlannerQuestion {
    pub field: String,
    pub question: String,
    pub changes_outcome: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct PlanningInputs {
    pub domain: String,
    pub language: String,
    pub start_date: Option<NaiveDate>,
    pub target_finish: Option<NaiveDate>,
    pub horizon_months: Option<u32>,
    pub headcount_ceiling: Option<u32>,
    pub headcount_floor: u32,
    pub budget: Option<f64>,
    pub currency: String,
    pub site_calendar: Option<String>,
    pub roster_supplied: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ComparisonSummary {
    pub project_id: Option<Uuid>,
    pub before_finish: Option<NaiveDate>,
    pub after_finish: Option<NaiveDate>,
    pub before_cost: f64,
    pub after_cost: f64,
    pub added_tasks: usize,
    pub removed_tasks: usize,
    pub changed_tasks: usize,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanningDraft {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub owner_id: Uuid,
    pub name: String,
    pub brief: String,
    pub inputs: PlanningInputs,
    pub status: DraftStatus,
    pub revision: u32,
    pub active_project_id: Option<Uuid>,
    pub source_revision: Option<i64>,
    pub calendar: ProjectSettings,
    pub assumptions: Vec<String>,
    pub missing_questions: Vec<PlannerQuestion>,
    pub tasks: Vec<PlanningTask>,
    pub roster: Option<RosterSnapshot>,
    pub allocations: AllocationPlan,
    pub schedule: Option<ScheduleOutput>,
    #[serde(default)]
    pub comparison: Option<ComparisonSummary>,
    pub leveling: Option<LevelingResult>,
    pub simulation: Option<SimulationResult>,
    pub change_preview: Option<WbsChangePreview>,
    pub validation: WbsValidation,
    pub availability_snapshot_id: Option<String>,
    pub export_capabilities: ExportCapabilities,
    pub published_project_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanningDraftSummary {
    pub id: Uuid,
    pub name: String,
    pub status: DraftStatus,
    pub revision: u32,
    pub domain: String,
    pub task_count: usize,
    pub missing_question_count: usize,
    pub published_project_id: Option<Uuid>,
}

impl PlanningDraft {
    pub fn summary(&self) -> PlanningDraftSummary {
        PlanningDraftSummary {
            id: self.id,
            name: self.name.clone(),
            status: self.status,
            revision: self.revision,
            domain: self.inputs.domain.clone(),
            task_count: self.tasks.len(),
            missing_question_count: self.missing_questions.len(),
            published_project_id: self.published_project_id,
        }
    }
}

// Request types

#[derive(Debug, Clone, Deserialize)]
pub struct CreatePlanningDraftRequest {
    #[serde(default)]
    pub brief: Option<String>,
    #[serde(default)]
    pub request: Option<String>,
    #[serde(default)]
    pub start_date: Option<NaiveDate>,
    #[serde(default)]
    pub horizon_months: Option<u32>,
    #[serde(default)]
    pub headcount_ceiling: Option<u32>,
    #[serde(default)]
    pub budget: Option<f64>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub target_finish: Option<NaiveDate>,
    #[serde(default)]
    pub active_project_id: Option<Uuid>,
    #[serde(default)]
    pub roster: Option<RosterSnapshot>,
    #[serde(default)]
    pub calendar: Option<ProjectSettings>,
    #[serde(default)]
    pub automation_enabled: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlanningTurnRequest {
    #[serde(default)]
    pub draft_id: Option<Uuid>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub brief: Option<String>,
    #[serde(default)]
    pub operation: Option<String>,
    #[serde(default)]
    pub active_project_id: Option<Uuid>,
    #[serde(default)]
    pub project_id: Option<Uuid>,
    #[serde(default)]
    pub roster: Option<RosterSnapshot>,
    #[serde(default)]
    pub automation_enabled: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct UpdateDraftRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub start_date: Option<NaiveDate>,
    #[serde(default)]
    pub target_finish: Option<NaiveDate>,
    #[serde(default)]
    pub horizon_months: Option<u32>,
    #[serde(default)]
    pub headcount_ceiling: Option<u32>,
    #[serde(default)]
    pub budget: Option<f64>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub calendar: Option<ProjectSettings>,
    #[serde(default)]
    pub roster: Option<RosterSnapshot>,
    #[serde(default)]
    pub site_calendar: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct TaskEditRequest {
    #[serde(default)]
    pub task_id: Option<Uuid>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub duration_days: Option<u32>,
    #[serde(default)]
    pub effort_low_hours: Option<f32>,
    #[serde(default)]
    pub effort_high_hours: Option<f32>,
    #[serde(default)]
    pub owner_id: Option<Uuid>,
    #[serde(default)]
    pub start_constraint: Option<NaiveDate>,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub locked: Option<bool>,
    #[serde(default)]
    pub remove_dependency: Option<Uuid>,
    #[serde(default)]
    pub add_predecessor: Option<Uuid>,
    #[serde(default)]
    pub dependency_type: Option<DependencyType>,
    #[serde(default)]
    pub lag_days: Option<i32>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct AllocateRosterRequest {
    #[serde(default)]
    pub roster: Option<RosterSnapshot>,
    #[serde(default)]
    pub excluded_resource_ids: Vec<Uuid>,
    #[serde(default)]
    pub pinned_assignments: Vec<ProposedAssignment>,
    #[serde(default)]
    pub rerun_task_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct LevelRequest {
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub package_id: Option<Uuid>,
    #[serde(default)]
    pub interval_start: Option<NaiveDate>,
    #[serde(default)]
    pub interval_end: Option<NaiveDate>,
    #[serde(default)]
    pub allow_overtime: Option<bool>,
    #[serde(default)]
    pub allow_reassignment: Option<bool>,
    #[serde(default)]
    pub allow_splitting: Option<bool>,
    #[serde(default)]
    pub preserve_deadlines: Option<bool>,
    #[serde(default)]
    pub locked_task_ids: Vec<Uuid>,
    #[serde(default)]
    pub rejected_move_ids: Vec<Uuid>,
    #[serde(default)]
    pub pinned_move_ids: Vec<Uuid>,
    #[serde(default)]
    pub apply: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct SimulateEarlierRequest {
    #[serde(default)]
    pub months: Option<i32>,
    #[serde(default)]
    pub roster: Option<RosterSnapshot>,
    #[serde(default)]
    pub reporting_date: Option<NaiveDate>,
    #[serde(default)]
    pub reject_all: Option<bool>,
    #[serde(default)]
    pub selected_alternative_id: Option<String>,
    #[serde(default)]
    pub pinned_task_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PublishPlanningRequest {
    #[serde(default)]
    pub revision: Option<u32>,
    #[serde(default)]
    pub active_project_id: Option<Uuid>,
    #[serde(default)]
    pub source_revision: Option<i64>,
    #[serde(default)]
    pub availability_snapshot_id: Option<String>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
    #[serde(default)]
    pub selected_goal_milestones: Vec<GoalLinkSelection>,
    #[serde(default)]
    pub notify_recipients: Vec<NotifyRecipient>,
    #[serde(default)]
    pub confirm_external_communication: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct GoalLinkSelection {
    pub milestone_id: Uuid,
    pub goal_id: Uuid,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct NotifyRecipient {
    pub name: String,
    pub email: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct QuestionRequest {
    #[serde(default)]
    pub question: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
}
