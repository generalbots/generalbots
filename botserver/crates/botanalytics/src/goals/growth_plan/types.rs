//! Types of the Goals growth-plan flow (#4294-#4300).
//!
//! The flow turns one revenue-growth request into an editable, versioned
//! cross-department plan that can be reviewed, published and reconciled. Every
//! type here is serializable JSON so the same contract travels through HTTP,
//! the Goals UI, Chat deep links and durable publication records.

use super::*;
use chrono::{DateTime, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const GROWTH_PLAN_DRAFT_ACTIVITY: &str = "growth_plan_draft";
pub const GROWTH_PLAN_PUBLICATION_ACTIVITY: &str = "growth_plan_publication";
pub const GROWTH_PLAN_CONSENT_ACTIVITY: &str = "growth_plan_consent";
pub const GROWTH_PLAN_REVIEW_ACTIVITY: &str = "growth_plan_review";
pub const MAX_CASCADE_UNITS: usize = 64;
pub const MAX_PLAN_INITIATIVES: usize = 64;
pub const MAX_WORK_ITEMS: usize = 256;
pub const MAX_REVIEW_DIFF: usize = 500;
pub const MAX_PUBLICATION_ATTEMPTS: u32 = 8;
pub const DEFAULT_STALE_AFTER_HOURS: i64 = 24;

/// Machine-readable refusals of the growth-plan API.
#[derive(Debug)]
pub struct GrowthPlanError {
    pub status: axum::http::StatusCode,
    pub code: &'static str,
    pub details: serde_json::Value,
}

impl GrowthPlanError {
    pub fn new(
        status: axum::http::StatusCode,
        code: &'static str,
        details: serde_json::Value,
    ) -> Self {
        Self {
            status,
            code,
            details,
        }
    }

    pub fn validation(reason: &str, field: &str) -> Self {
        Self::new(
            axum::http::StatusCode::UNPROCESSABLE_ENTITY,
            "growth_plan_invalid",
            serde_json::json!({ "reason": reason, "field": field }),
        )
    }

    pub fn not_found(draft_id: Uuid) -> Self {
        Self::new(
            axum::http::StatusCode::NOT_FOUND,
            "growth_plan_not_found",
            serde_json::json!({ "draft_id": draft_id }),
        )
    }

    pub fn forbidden(reason: &str) -> Self {
        Self::new(
            axum::http::StatusCode::FORBIDDEN,
            "growth_plan_forbidden",
            serde_json::json!({ "reason": reason }),
        )
    }

    pub fn conflict(reason: &str, draft_id: Uuid) -> Self {
        Self::new(
            axum::http::StatusCode::CONFLICT,
            "growth_plan_conflict",
            serde_json::json!({ "reason": reason, "draft_id": draft_id }),
        )
    }

    pub fn database(error: impl std::fmt::Display) -> Self {
        log::error!("goals growth plan storage failure: {error}");
        Self::new(
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "growth_plan_storage_failed",
            serde_json::json!({ "reason": "storage_failed" }),
        )
    }
}

impl From<diesel::result::Error> for GrowthPlanError {
    fn from(error: diesel::result::Error) -> Self {
        Self::database(error)
    }
}

impl From<GoalsError> for GrowthPlanError {
    fn from(error: GoalsError) -> Self {
        match error {
            GoalsError::NotFound(reason) => Self::new(
                axum::http::StatusCode::NOT_FOUND,
                "growth_plan_not_found",
                serde_json::json!({ "reason": reason }),
            ),
            GoalsError::Forbidden(reason) => Self::forbidden(&reason),
            GoalsError::Unauthorized(reason) => Self::new(
                axum::http::StatusCode::UNAUTHORIZED,
                "growth_plan_unauthorized",
                serde_json::json!({ "reason": reason }),
            ),
            GoalsError::Validation(reason) => {
                Self::validation(&reason, "request")
            }
            other => Self::database(other),
        }
    }
}

impl std::fmt::Display for GrowthPlanError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.code)
    }
}

impl std::error::Error for GrowthPlanError {}

impl axum::response::IntoResponse for GrowthPlanError {
    fn into_response(self) -> axum::response::Response {
        let mut body = serde_json::json!({
            "error": self.code,
            "code": self.code,
            "status": self.status.as_u16(),
        });
        if let (Some(target), Some(source)) = (body.as_object_mut(), self.details.as_object()) {
            for (key, value) in source {
                target.insert(key.clone(), value.clone());
            }
        }
        (self.status, axum::Json(body)).into_response()
    }
}

/// One request asking Chat or Goals to plan growth.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GrowthPlanDraftRequest {
    #[serde(default, alias = "context", alias = "prompt")]
    pub intent: String,
    #[serde(default)]
    pub period: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub detail_unit: Option<String>,
    #[serde(default)]
    pub baseline: Option<RevenueBaselineInput>,
    #[serde(default)]
    pub revenue: Option<RevenueInput>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub automation_enabled: Option<bool>,
    #[serde(default)]
    pub ai_provider_available: Option<bool>,
    #[serde(default)]
    pub read_only: Option<bool>,
    #[serde(default)]
    pub scenario: Option<String>,
    #[serde(default)]
    pub existing_projects: Vec<ExistingProjectRef>,
    #[serde(default)]
    pub existing_objectives: Vec<ExistingObjectiveRef>,
    #[serde(default)]
    pub people: Vec<PersonInput>,
    #[serde(default)]
    pub bookings: Vec<BookingInput>,
    #[serde(default)]
    pub approvals: Vec<ApprovalInput>,
    #[serde(default)]
    pub plan_id: Option<Uuid>,
    #[serde(default)]
    pub expected_revision: Option<u32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RequestKind {
    GrowthPlan,
    ReadOnlyRevenueQuery,
    DetailOnly,
    SingleObjective,
    Cancel,
}

impl RequestKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GrowthPlan => "growth_plan",
            Self::ReadOnlyRevenueQuery => "read_only_revenue_query",
            Self::DetailOnly => "detail_only",
            Self::SingleObjective => "single_objective",
            Self::Cancel => "cancel",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntentInterpretation {
    pub kind: RequestKind,
    pub original_intent: String,
    pub metric: String,
    pub relative_change_percent: Option<String>,
    pub comparison_period: Option<String>,
    pub target_period: Option<String>,
    pub organizational_scope: String,
    pub detail_unit: Option<String>,
    pub scenario: Option<String>,
    pub language: String,
    pub read_only: bool,
    pub unresolved_inputs: Vec<UnresolvedInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UnresolvedInput {
    pub field: String,
    pub reason: String,
    pub material: bool,
    pub question: String,
    pub provisional_allowed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RevenueBaselineInput {
    #[serde(default)]
    pub amount: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub metric: Option<String>,
    #[serde(default)]
    pub source_kind: Option<String>,
    #[serde(default)]
    pub source_ref: Option<String>,
    #[serde(default)]
    pub source_revision: Option<String>,
    #[serde(default)]
    pub as_of: Option<DateTime<Utc>>,
    #[serde(default)]
    pub as_of_period_start: Option<NaiveDate>,
    #[serde(default)]
    pub as_of_period_end: Option<NaiveDate>,
    #[serde(default)]
    pub entity_scope: Option<String>,
    #[serde(default)]
    pub branch_filter: Option<Uuid>,
    #[serde(default)]
    pub gross_or_net: Option<String>,
    #[serde(default)]
    pub includes_cancellations: Option<bool>,
    #[serde(default)]
    pub includes_returns: Option<bool>,
    #[serde(default)]
    pub includes_taxes: Option<bool>,
    #[serde(default)]
    pub verified: Option<bool>,
    #[serde(default)]
    pub manual_provenance: Option<String>,
    #[serde(default)]
    pub period_complete: Option<bool>,
    #[serde(default)]
    pub seasonality_assumption: Option<String>,
    #[serde(default)]
    pub incomplete_import: Option<bool>,
    #[serde(default)]
    pub duplicate_import_rows: Option<u32>,
    #[serde(default)]
    pub exchange_rate: Option<String>,
    #[serde(default)]
    pub target_currency: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RevenueInput {
    #[serde(default)]
    pub baseline: Option<RevenueBaselineInput>,
    #[serde(default)]
    pub baseline_amount: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub metric: Option<String>,
    #[serde(default)]
    pub period: Option<String>,
    #[serde(default)]
    pub comparison_period: Option<String>,
    #[serde(default)]
    pub baseline_period_start: Option<NaiveDate>,
    #[serde(default)]
    pub baseline_period_end: Option<NaiveDate>,
    #[serde(default)]
    pub target_period_start: Option<NaiveDate>,
    #[serde(default)]
    pub target_period_end: Option<NaiveDate>,
    #[serde(default)]
    pub actual_amount: Option<String>,
    #[serde(default)]
    pub actual_period_start: Option<NaiveDate>,
    #[serde(default)]
    pub actual_period_end: Option<NaiveDate>,
    #[serde(default)]
    pub source_kind: Option<String>,
    #[serde(default)]
    pub source_ref: Option<String>,
    #[serde(default)]
    pub source_revision: Option<String>,
    #[serde(default)]
    pub as_of: Option<DateTime<Utc>>,
    #[serde(default)]
    pub stale_after_hours: Option<i64>,
    #[serde(default)]
    pub events: Vec<RevenueEvent>,
    #[serde(default)]
    pub restricted_finance_detail: Option<bool>,
    #[serde(default)]
    pub seasonality_assumption: Option<String>,
    #[serde(default)]
    pub partial_period: Option<bool>,
    #[serde(default)]
    pub annual_forecast: Option<String>,
    #[serde(default)]
    pub phased_plan: Vec<PhasePoint>,
    #[serde(default)]
    pub forecast: Option<RevenueForecastInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RevenueEventKind {
    Invoice,
    Refund,
    CreditNote,
    Reversal,
    Adjustment,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevenueEvent {
    pub id: String,
    pub kind: RevenueEventKind,
    pub amount: String,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub unit_id: Option<Uuid>,
    #[serde(default)]
    pub occurred_on: Option<NaiveDate>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhasePoint {
    pub label: String,
    pub expected_target: String,
    #[serde(default)]
    pub elapsed_fraction: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevenueForecastInput {
    pub forecast_amount: String,
    #[serde(default)]
    pub assumptions: Vec<String>,
    #[serde(default)]
    pub seasonal: bool,
    #[serde(default)]
    pub seasonal_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MoneyValue {
    pub amount: String,
    pub currency: String,
    pub minor_units: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevenueResolution {
    pub metric: String,
    pub metric_label: String,
    pub authoritative_source: String,
    pub source_kind: String,
    pub source_ref: Option<String>,
    pub source_revision: Option<String>,
    pub entity_scope: String,
    pub branch_filter: Option<Uuid>,
    pub baseline_window_start: Option<NaiveDate>,
    pub baseline_window_end: Option<NaiveDate>,
    pub target_window_start: Option<NaiveDate>,
    pub target_window_end: Option<NaiveDate>,
    pub currency: String,
    pub as_of: Option<DateTime<Utc>>,
    pub gross_or_net: String,
    pub includes_cancellations: bool,
    pub includes_returns: bool,
    pub includes_taxes: bool,
    pub rounding_scale: u32,
    pub baseline: Option<MoneyValue>,
    pub requested_relative_change: Option<String>,
    pub absolute_target: Option<MoneyValue>,
    pub incremental_delta: Option<MoneyValue>,
    pub calculation: String,
    pub provisional: bool,
    pub comparison_period: Option<String>,
    pub target_period: Option<String>,
    pub baseline_provenance: Option<String>,
    pub baseline_changed_from_approved: bool,
    pub historical_change_note: Option<String>,
    pub partial_period: bool,
    pub equivalent_prior_year_window: Option<String>,
    pub annual_forecast: Option<String>,
    pub seasonality_assumption: Option<String>,
    pub stale_source: bool,
    pub last_verified_at: Option<DateTime<Utc>>,
    pub finance_detail_restricted: bool,
    pub unresolved: Vec<UnresolvedInput>,
    pub source_warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OrgUnitSnapshot {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub kind: String,
    pub name: String,
    pub slug: String,
    pub lead_user_id: Option<Uuid>,
    pub lead_name: Option<String>,
    pub manager_missing: bool,
    pub included: bool,
    pub restricted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProposedKeyResult {
    pub item_key: String,
    pub title: String,
    pub metric_type: String,
    pub baseline: Option<String>,
    pub target: Option<String>,
    pub unit: Option<String>,
    pub owner_id: Option<Uuid>,
    pub cadence: String,
    pub attribution_rule: Option<String>,
    pub contribution_key: Option<String>,
    pub rationale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProposedObjective {
    pub item_key: String,
    pub id: Uuid,
    pub level: String,
    pub unit_id: Option<Uuid>,
    pub parent_key: Option<String>,
    pub title: String,
    pub rationale: String,
    pub owner_id: Option<Uuid>,
    pub owner_missing_reason: Option<String>,
    pub period: String,
    pub cadence: String,
    pub dependencies: Vec<String>,
    pub key_results: Vec<ProposedKeyResult>,
    pub reused_objective_id: Option<Uuid>,
    pub state: String,
    pub visibility: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ContributionKind {
    IncrementalRevenue,
    AvoidedLoss,
    Bookings,
    Pipeline,
    WorkCompleted,
    SupportingIndicator,
    MeasurementOwner,
}

impl ContributionKind {
    pub fn counts_toward_revenue(self) -> bool {
        matches!(self, Self::IncrementalRevenue)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::IncrementalRevenue => "incremental_revenue",
            Self::AvoidedLoss => "avoided_loss",
            Self::Bookings => "bookings",
            Self::Pipeline => "pipeline",
            Self::WorkCompleted => "work_completed",
            Self::SupportingIndicator => "supporting_indicator",
            Self::MeasurementOwner => "measurement_owner",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContributionComponent {
    pub item_key: String,
    pub unit_id: Uuid,
    pub unit_name: String,
    pub scope: String,
    pub attribution_rule: String,
    pub owner_id: Option<Uuid>,
    pub owner_missing: bool,
    pub amount: Option<String>,
    pub currency: String,
    pub kind: ContributionKind,
    pub mutually_exclusive_group: Option<String>,
    pub shared_initiative_key: Option<String>,
    pub contributor_unit_ids: Vec<Uuid>,
    pub evidence: Option<String>,
    pub rationale: String,
    pub editable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContributionGap {
    pub reason: String,
    pub amount: Option<String>,
    pub unit_ids: Vec<Uuid>,
    pub item_keys: Vec<String>,
    pub question: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContributionReconciliation {
    pub target_delta: String,
    pub approved_delta: String,
    pub allocated_incremental: String,
    pub uncovered: String,
    pub over_allocated: String,
    pub has_duplicate_coverage: bool,
    pub has_gap: bool,
    pub has_over_allocation: bool,
    pub duplicate_coverage: Vec<ContributionGap>,
    pub gaps: Vec<ContributionGap>,
    pub over_allocations: Vec<ContributionGap>,
    pub supporting_total: String,
    pub non_revenue_components: Vec<String>,
    pub supports_not_revenue: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExistingObjectiveRef {
    pub id: Uuid,
    pub title: String,
    pub period: String,
    #[serde(default)]
    pub unit_id: Option<Uuid>,
    #[serde(default)]
    pub parent_id: Option<Uuid>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExistingProjectRef {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub unit_ids: Vec<Uuid>,
    #[serde(default)]
    pub start_date: Option<NaiveDate>,
    #[serde(default)]
    pub end_date: Option<NaiveDate>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub supported_key_result_keys: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// Live date values observed when an initiative was matched to an existing
/// project. `Some` with empty dates means the project was explicitly undated;
/// `None` on the proposal identifies a legacy draft without a date baseline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExistingProjectDateSnapshot {
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Deliverable {
    pub item_key: String,
    pub name: String,
    pub expected_output: String,
    pub acceptance_criteria: Vec<String>,
    pub owner_id: Option<Uuid>,
    pub due_date: Option<NaiveDate>,
    pub milestone: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitiativeMilestone {
    pub item_key: String,
    pub name: String,
    pub due_date: Option<NaiveDate>,
    pub kind: String,
    pub realized_revenue: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GanttRow {
    pub item_key: String,
    pub name: String,
    pub start_date: Option<NaiveDate>,
    pub finish_date: Option<NaiveDate>,
    pub effort_hours: f64,
    pub owner_id: Option<Uuid>,
    pub dependency_keys: Vec<String>,
    pub milestone: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitiativeProposal {
    pub item_key: String,
    pub initiative_id: Uuid,
    pub title: String,
    pub why_needed: String,
    pub kind: String,
    pub existing_project_id: Option<Uuid>,
    #[serde(default)]
    pub existing_project_dates: Option<ExistingProjectDateSnapshot>,
    pub match_explanation: String,
    pub key_result_keys: Vec<String>,
    pub accountable_sponsor_id: Option<Uuid>,
    pub sponsor_missing: bool,
    pub expected_impact_low: Option<String>,
    pub expected_impact_high: Option<String>,
    pub assumptions: Vec<String>,
    pub scope: String,
    pub deliverables: Vec<Deliverable>,
    pub dependencies: Vec<String>,
    pub milestones: Vec<InitiativeMilestone>,
    pub budget: Option<String>,
    pub team_ids: Vec<Uuid>,
    pub start_date: Option<NaiveDate>,
    pub finish_date: Option<NaiveDate>,
    pub financial_attribution_key: Option<String>,
    pub attribution_once: bool,
    pub included: bool,
    pub pinned: bool,
    pub excluded_reason: Option<String>,
    pub infeasible_reason: Option<String>,
    pub wbs: Vec<GanttRow>,
    pub return_deep_link: String,
    pub project_deep_link: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PersonInput {
    pub user_id: Uuid,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub active: Option<bool>,
    #[serde(default)]
    pub in_scope: Option<bool>,
    #[serde(default)]
    pub role_eligible: Option<bool>,
    #[serde(default)]
    pub unit_ids: Vec<Uuid>,
    #[serde(default)]
    pub working_hours: Option<f64>,
    #[serde(default)]
    pub leave_hours: Option<f64>,
    #[serde(default)]
    pub timezone: Option<String>,
    #[serde(default)]
    pub skills: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BookingInput {
    pub source: String,
    pub source_id: String,
    #[serde(default)]
    pub task_id: Option<Uuid>,
    #[serde(default)]
    pub project_task_id: Option<Uuid>,
    #[serde(default)]
    pub project_activity_key: Option<String>,
    pub user_id: Uuid,
    pub hours: f64,
    #[serde(default)]
    pub week_key: Option<String>,
    #[serde(default)]
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonAvailability {
    /// Monday-keyed week for which this availability was resolved. Older saved
    /// previews omit it and are revalidated from live data before publication.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub week_key: Option<String>,
    pub user_id: Uuid,
    pub name: Option<String>,
    pub active: bool,
    pub in_scope: bool,
    pub role_eligible: bool,
    pub eligible: bool,
    pub weekly_hours: Option<f64>,
    pub booked_project_hours: f64,
    pub booked_task_hours: f64,
    pub booked_hours: f64,
    pub leave_hours: f64,
    pub locked_hours: f64,
    pub available_hours: Option<f64>,
    pub availability_known: bool,
    pub timezone: Option<String>,
    pub bookings_deduplicated: usize,
    pub exclusion_reason: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkAssignment {
    /// Monday-keyed week for this allocation. Missing on legacy saved drafts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub week_key: Option<String>,
    pub work_item_key: String,
    pub user_id: Uuid,
    pub hours: f64,
    pub reason: String,
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnassignedWork {
    pub work_item_key: String,
    pub unit_id: Option<Uuid>,
    pub hours: f64,
    pub reason: String,
    pub queue: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssignmentPreview {
    /// Hours after bookings and leave, before proposals. Older drafts lack this ledger.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub available_hours_by_unit: BTreeMap<Uuid, f64>,
    pub department_id: Option<Uuid>,
    pub rerun_department_id: Option<Uuid>,
    pub preserved_department_ids: Vec<Uuid>,
    pub people: Vec<PersonAvailability>,
    pub assignments: Vec<WorkAssignment>,
    pub unassigned: Vec<UnassignedWork>,
    pub uncovered_hours: f64,
    pub unknown_availability_user_ids: Vec<Uuid>,
    pub explanations: Vec<String>,
    pub unassigned_queue_id: Uuid,
    pub ownership_rule: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkItemProposal {
    pub item_key: String,
    pub stable_task_id: Uuid,
    pub title: String,
    pub accountable_owner_id: Option<Uuid>,
    pub contributor_ids: Vec<Uuid>,
    pub expected_output: String,
    pub acceptance_criteria: Vec<String>,
    pub required_skills: Vec<String>,
    pub effort_hours: f64,
    pub due_date: Option<NaiveDate>,
    pub predecessor_keys: Vec<String>,
    pub predecessor_task_ids: Vec<Uuid>,
    pub unit_id: Option<Uuid>,
    pub key_result_key: Option<String>,
    pub initiative_key: Option<String>,
    pub project_activity_key: Option<String>,
    pub standalone_allowed: bool,
    pub assignment: Option<WorkAssignment>,
    pub unassigned_reason: Option<String>,
    pub linked_task_id: Option<Uuid>,
    pub linked_project_task_id: Option<Uuid>,
    pub linked_goal_id: Option<Uuid>,
    pub completion_credits_revenue: bool,
    pub owner_of_assignment: String,
    pub owner_of_due_date: String,
    pub owner_of_completion: String,
    pub make_task_consent: bool,
    pub autotask_consent: bool,
    pub outreach_consent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssignmentRequest {
    #[serde(default)]
    pub department_id: Option<Uuid>,
    #[serde(default)]
    pub rerun_department_id: Option<Uuid>,
    #[serde(default)]
    pub preserve_department_ids: Vec<Uuid>,
    #[serde(default)]
    pub work_items: Vec<WorkItemProposal>,
    #[serde(default)]
    pub people: Vec<PersonInput>,
    #[serde(default)]
    pub bookings: Vec<BookingInput>,
    #[serde(default)]
    pub pinned: Vec<WorkAssignment>,
    #[serde(default)]
    pub locked_task_ids: Vec<Uuid>,
    #[serde(default)]
    pub week_key: Option<String>,
    #[serde(default)]
    pub due_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalInput {
    pub id: Uuid,
    pub approver_id: Uuid,
    pub approver_role: String,
    pub revision: u32,
    pub approved_at: DateTime<Utc>,
    pub decision: String,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub branch_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanApproval {
    pub bound_revision: u32,
    pub approver_id: Uuid,
    pub approver_role: String,
    pub approved_at: DateTime<Utc>,
    pub plan_hash: String,
    pub diff_hash: String,
    #[serde(default)]
    pub financial_source_revision: Option<String>,
    pub valid: bool,
    pub invalidated_reason: Option<String>,
    pub visible_diff: Vec<ReviewDiffRow>,
    pub responsible_approver_id: Option<Uuid>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewDiffRow {
    pub app: String,
    pub item_key: String,
    pub action: String,
    pub title: String,
    pub detail: String,
    pub linked_id: Option<Uuid>,
    pub drill_down: String,
    pub included: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationPreview {
    pub item_key: String,
    pub recipient_ids: Vec<Uuid>,
    pub recipient_names: Vec<String>,
    pub content_preview: String,
    pub separate_consent_required: bool,
    pub send_authorized: bool,
    pub outreach_authorized: bool,
    pub sent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsentRecord {
    pub id: Uuid,
    pub kind: String,
    pub actor_id: Uuid,
    pub actor_role: String,
    pub revision: u32,
    pub at: DateTime<Utc>,
    pub note: Option<String>,
    pub implies_consent: bool,
    pub payload_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanReview {
    pub draft_id: Uuid,
    pub revision: u32,
    pub plan_hash: String,
    pub financial_calculation: String,
    pub revenue: RevenueResolution,
    pub contribution_reconciliation: ContributionReconciliation,
    pub department_tree: Vec<OrgUnitSnapshot>,
    pub owners: Vec<OrgOwnerRow>,
    pub planned_projects: Vec<InitiativeProposal>,
    pub reused_work: Vec<ReviewDiffRow>,
    pub tasks: Vec<WorkItemProposal>,
    pub deadlines: Vec<DeadlineRow>,
    pub unfilled_capacity: Vec<UnassignedWork>,
    pub estimated_costs: Vec<CostEstimate>,
    pub diff: Vec<ReviewDiffRow>,
    pub diff_by_app: BTreeMap<String, Vec<ReviewDiffRow>>,
    pub notifications: Vec<NotificationPreview>,
    pub approval: Option<PlanApproval>,
    pub consent_history: Vec<ConsentRecord>,
    pub approver_id: Option<Uuid>,
    pub approver_role: Option<String>,
    #[serde(default)]
    pub can_edit_revenue: bool,
    pub can_edit: bool,
    pub restricted_finance: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrgOwnerRow {
    pub unit_id: Option<Uuid>,
    pub unit_name: String,
    pub owner_id: Option<Uuid>,
    pub owner_name: Option<String>,
    pub missing_accountability: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeadlineRow {
    pub item_key: String,
    pub title: String,
    pub due_date: Option<NaiveDate>,
    pub owner_id: Option<Uuid>,
    pub unit_id: Option<Uuid>,
    pub app: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostEstimate {
    pub item_key: String,
    pub label: String,
    pub amount: String,
    pub currency: String,
    pub assumption: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishedItem {
    pub item_key: String,
    pub app: String,
    pub stable_id: Uuid,
    pub title: String,
    pub status: String,
    pub created_id: Option<Uuid>,
    pub error: Option<String>,
    pub attempts: u32,
    pub owner_id: Option<Uuid>,
    pub linked_keys: Vec<String>,
    pub pre_existing: bool,
    pub skipped: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PublicationRecord {
    pub publication_id: Uuid,
    pub draft_id: Uuid,
    pub revision: u32,
    pub status: String,
    pub idempotency_key: String,
    pub approver_id: Option<Uuid>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub items: Vec<PublishedItem>,
    pub created_ids: BTreeMap<String, Uuid>,
    pub incomplete: bool,
    pub resumable_action: Option<String>,
    pub notifications_sent: usize,
    pub subset_keys: Option<Vec<String>>,
    pub consent_kind: Option<String>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanEditRequest {
    #[serde(default)]
    pub expected_revision: Option<u32>,
    #[serde(default)]
    pub contributions: Option<Vec<ContributionComponent>>,
    #[serde(default)]
    pub detail_unit: Option<String>,
    #[serde(default)]
    pub included_initiative_keys: Option<Vec<String>>,
    #[serde(default)]
    pub work_items: Option<Vec<WorkItemProposal>>,
    #[serde(default)]
    pub revenue: Option<RevenueInput>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub actor_role: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishRequest {
    pub expected_revision: u32,
    #[serde(default)]
    pub approver_id: Option<Uuid>,
    #[serde(default)]
    pub subset_keys: Option<Vec<String>>,
    #[serde(default)]
    pub include_subset_only: Option<bool>,
    #[serde(default)]
    pub consent: Option<bool>,
    #[serde(default)]
    pub autotask_consent: Option<bool>,
    #[serde(default)]
    pub outreach_consent: Option<bool>,
    /// Separate authorization for actual notification sends. AutoTask or
    /// outreach consent never implies notification-send consent.
    #[serde(default)]
    pub notification_send_consent: Option<bool>,
    #[serde(default)]
    pub notification_recipients: Vec<Uuid>,
    #[serde(default)]
    pub notification_preview: Option<String>,
    #[serde(default)]
    pub resume: Option<bool>,
    #[serde(default)]
    pub reject_branch_key: Option<String>,
    #[serde(default)]
    pub revalidate: Option<RevalidationInput>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RevalidationInput {
    #[serde(default)]
    pub role_valid: Option<bool>,
    #[serde(default)]
    pub unit_membership_valid: Option<bool>,
    #[serde(default)]
    pub financial_source_revision: Option<String>,
    #[serde(default)]
    pub project_dates_valid: Option<bool>,
    #[serde(default)]
    pub availability_valid: Option<bool>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishResponse {
    pub publication: PublicationRecord,
    pub draft_id: Uuid,
    pub revision: u32,
    pub created_ids: BTreeMap<String, Uuid>,
    pub incomplete: bool,
    pub resumable_action: Option<String>,
    pub duplicate_notifications: usize,
    pub live_records_before_consent: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockerHypothesis {
    pub id: String,
    pub unit_id: Option<Uuid>,
    pub unit_name: Option<String>,
    pub key_result_key: Option<String>,
    pub project_id: Option<Uuid>,
    pub task_id: Option<Uuid>,
    pub owner_id: Option<Uuid>,
    pub description: String,
    pub evidence: Vec<String>,
    pub is_hypothesis: bool,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorrectiveProposal {
    pub id: String,
    pub title: String,
    pub unit_id: Option<Uuid>,
    pub action: String,
    pub start_date: Option<NaiveDate>,
    pub deadline: Option<NaiveDate>,
    pub projected_benefit: String,
    pub cost: String,
    pub deadline_risk: String,
    pub new_workload_hours: f64,
    pub assumptions: Vec<String>,
    pub requires_approval: bool,
    pub reuses_existing_action_key: Option<String>,
    pub automatically_sends_reminders: bool,
    pub automatically_rewrites_targets: bool,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentActual {
    pub component_key: String,
    pub unit_id: Option<Uuid>,
    pub unit_name: Option<String>,
    pub amount: String,
    pub kind: ContributionKind,
    pub evidence_ids: Vec<String>,
    pub mutually_exclusive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentReconciliation {
    pub components: Vec<ComponentActual>,
    pub component_total: String,
    pub finance_total: String,
    pub unattributed_difference: String,
    pub unattributed_explanation: Option<String>,
    pub refunds: String,
    pub reversals: String,
    pub duplicate_events_ignored: Vec<String>,
    pub duplicate_events_count: usize,
    #[serde(default)]
    pub event_explanations: Vec<String>,
    pub supporting_indicators: Vec<SupportingIndicator>,
    pub mutually_exclusive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupportingIndicator {
    pub key: String,
    pub label: String,
    pub value: String,
    pub source: Option<String>,
    pub counts_toward_revenue: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioComparison {
    pub scenario: String,
    pub published_target: String,
    pub revised_target: String,
    pub published_delta: String,
    pub revised_delta: String,
    pub gap: String,
    pub preserved_commitment_ids: Vec<Uuid>,
    pub preserved_actuals: String,
    pub preserved_ongoing_work_keys: Vec<String>,
    pub infeasible: bool,
    pub unresolved_gaps: Vec<ContributionGap>,
    pub linked_review_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconcileReport {
    pub draft_id: Option<Uuid>,
    pub period: String,
    pub currency: String,
    pub actual_revenue: String,
    pub comparable_prior_period: String,
    pub growth_rate_percent: String,
    pub annual_target: String,
    pub incremental_ambition: String,
    pub incremental_reached: String,
    pub incremental_reached_percent: String,
    pub remaining_gap: String,
    pub progress_vs_phased_plan: Option<String>,
    pub phase_expected: Option<String>,
    pub source_fresh: bool,
    pub stale_warning: Option<String>,
    pub last_verified_at: Option<DateTime<Utc>>,
    pub forecast: Option<String>,
    pub forecast_assumptions: Vec<String>,
    pub partial_period: bool,
    pub elapsed_window_comparison: bool,
    pub component_reconciliation: ComponentReconciliation,
    pub blockers: Vec<BlockerHypothesis>,
    pub corrective_proposals: Vec<CorrectiveProposal>,
    #[serde(default)]
    pub accepted_changes: Vec<CorrectiveProposal>,
    pub scenario_comparison: Option<ScenarioComparison>,
    pub actuals_distinct_from_forecast: bool,
    pub tasks_completed_do_not_credit_revenue: bool,
    pub restricted_finance_hidden: bool,
    pub drill_downs: Vec<ReviewDiffRow>,
    pub generated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProposalDecision {
    pub id: String,
    pub status: String,
    pub report_generated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconcileRequest {
    #[serde(default)]
    pub proposal_decision: Option<ProposalDecision>,
    #[serde(default)]
    pub draft_id: Option<Uuid>,
    #[serde(default)]
    pub period: Option<String>,
    #[serde(default)]
    pub baseline: Option<String>,
    #[serde(default)]
    pub baseline_comparable: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub actual: Option<String>,
    #[serde(default)]
    pub previous_actual: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub partial_period: Option<bool>,
    #[serde(default)]
    pub elapsed_fraction: Option<String>,
    #[serde(default)]
    pub prior_year_comparable_amount: Option<String>,
    #[serde(default)]
    pub seasonal_quarter: Option<bool>,
    #[serde(default)]
    pub seasonality_assumption: Option<String>,
    #[serde(default)]
    pub source_as_of: Option<DateTime<Utc>>,
    #[serde(default)]
    pub stale_after_hours: Option<i64>,
    #[serde(default)]
    pub events: Vec<RevenueEvent>,
    #[serde(default)]
    pub actual_components: Vec<ComponentActual>,
    #[serde(default)]
    pub supporting_indicators: Vec<SupportingIndicator>,
    #[serde(default)]
    pub blockers: Vec<BlockerHypothesis>,
    #[serde(default)]
    pub corrective_proposals: Vec<CorrectiveProposal>,
    #[serde(default)]
    pub scenario: Option<String>,
    #[serde(default)]
    pub published_target: Option<String>,
    #[serde(default)]
    pub revised_target: Option<String>,
    #[serde(default)]
    pub preserved_commitment_ids: Vec<Uuid>,
    #[serde(default)]
    pub preserved_ongoing_work_keys: Vec<String>,
    #[serde(default)]
    pub phased_plan: Vec<PhasePoint>,
    #[serde(default)]
    pub forecast: Option<RevenueForecastInput>,
    #[serde(default)]
    pub tasks_completed: Option<u32>,
    #[serde(default)]
    pub tasks_total: Option<u32>,
    #[serde(default)]
    pub restricted_finance: Option<bool>,
    #[serde(default)]
    pub actor_role: Option<String>,
    #[serde(default)]
    pub drill_downs: Vec<ReviewDiffRow>,
}

/// One durable versioned draft. `plan` holds the editable cross-department
/// graph; revisions are append-only JSON records in `okr_activity_log`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrowthPlanDraft {
    pub draft_id: Uuid,
    pub revision: u32,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub created_by: Uuid,
    pub status: String,
    pub intent: IntentInterpretation,
    pub revenue: RevenueResolution,
    pub org_units: Vec<OrgUnitSnapshot>,
    pub objectives: Vec<ProposedObjective>,
    pub contributions: Vec<ContributionComponent>,
    pub contribution_reconciliation: ContributionReconciliation,
    pub initiatives: Vec<InitiativeProposal>,
    pub work_items: Vec<WorkItemProposal>,
    pub assignment_preview: AssignmentPreview,
    pub notifications: Vec<NotificationPreview>,
    pub approval: Option<PlanApproval>,
    pub publication: PublicationRecord,
    pub consent_history: Vec<ConsentRecord>,
    pub review: PlanReview,
    #[serde(default)]
    pub reconcile: Option<ReconcileReport>,
    pub unresolved_inputs: Vec<UnresolvedInput>,
    pub degraded: Option<DegradedNotice>,
    pub deep_link: String,
    pub period: String,
    pub currency: String,
    pub branch_key: String,
    pub edits_preserved: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DegradedNotice {
    pub reason: String,
    pub message: String,
    pub manual_fallback: bool,
    pub manual_url: String,
    pub automation_enabled: bool,
    pub ai_provider_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevenueQuery {
    pub question: Option<String>,
    pub period: Option<String>,
    pub currency: Option<String>,
    pub unit: Option<String>,
    pub baseline_amount: Option<String>,
    pub actual_amount: Option<String>,
    pub metric: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevenueReadResponse {
    pub read_only: bool,
    pub wrote_records: usize,
    pub question: String,
    pub metric: String,
    pub period: Option<String>,
    pub currency: Option<String>,
    pub baseline: Option<MoneyValue>,
    pub actual: Option<MoneyValue>,
    pub unresolved: Vec<UnresolvedInput>,
    pub deep_link: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewResponse {
    pub draft_id: Uuid,
    pub revision: u32,
    pub review: PlanReview,
    pub zero_live_records: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitiativePreviewRequest {
    #[serde(default)]
    pub rerun_unit_id: Option<Uuid>,
    #[serde(default)]
    pub pinned_item_keys: Vec<String>,
    #[serde(default)]
    pub excluded_item_keys: Vec<String>,
    #[serde(default)]
    pub existing_projects: Vec<ExistingProjectRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InitiativePreviewResponse {
    pub draft_id: Uuid,
    pub revision: u32,
    pub initiatives: Vec<InitiativeProposal>,
    pub work_items: Vec<WorkItemProposal>,
    pub project_preview_link: String,
    pub goals_return_link: String,
    pub zero_live_records: bool,
}
