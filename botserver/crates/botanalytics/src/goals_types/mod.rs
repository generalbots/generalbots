pub(crate) use crate::schema::{okr_checkins, okr_key_results, okr_objectives, okr_templates};
// #3253 — `ScoringType` lives with the scoring rules; the template skeleton
// carries it, so the type is re-exported here for the wire model.
pub(crate) use crate::goals::ScoringType;
pub(crate) use bigdecimal::{BigDecimal, ToPrimitive};
pub(crate) use chrono::{DateTime, NaiveDate, Utc};
pub(crate) use diesel::prelude::*;
pub(crate) use serde::{Deserialize, Serialize};
pub(crate) use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Selectable, Insertable, AsChangeset)]
#[diesel(table_name = okr_objectives)]
pub struct ObjectiveRecord {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub owner_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub title: String,
    pub description: Option<String>,
    pub period: String,
    pub period_start: Option<NaiveDate>,
    pub period_end: Option<NaiveDate>,
    pub status: String,
    pub progress: BigDecimal,
    pub visibility: String,
    pub weight: BigDecimal,
    pub tags: Vec<Option<String>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub branch_id: Uuid,
    /// #3249 — `None` for a live objective; a timestamp once it is archived.
    /// Archiving sets only this column, so everything else stays intact.
    pub archived_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Selectable, Insertable, AsChangeset)]
#[diesel(table_name = okr_key_results)]
pub struct KeyResultRecord {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub objective_id: Uuid,
    pub owner_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub metric_type: String,
    pub start_value: BigDecimal,
    pub target_value: BigDecimal,
    pub current_value: BigDecimal,
    pub unit: Option<String>,
    pub weight: BigDecimal,
    pub status: String,
    pub due_date: Option<NaiveDate>,
    pub scoring_type: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub branch_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Selectable, Insertable)]
#[diesel(table_name = okr_checkins)]
pub struct CheckInRecord {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub key_result_id: Uuid,
    pub user_id: Uuid,
    pub previous_value: Option<BigDecimal>,
    pub new_value: BigDecimal,
    pub note: Option<String>,
    pub confidence: Option<String>,
    pub blockers: Option<String>,
    /// `manual` (a human), `import` or `auto`/`demo` from the goal runner.
    pub source: String,
    pub created_at: DateTime<Utc>,
    pub branch_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Selectable, Insertable)]
#[diesel(table_name = okr_templates)]
pub struct TemplateRecord {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub objective_template: serde_json::Value,
    pub key_result_templates: serde_json::Value,
    pub is_system: bool,
    pub usage_count: i32,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub branch_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    Private,
    Team,
    Organization,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyResult {
    pub id: Uuid,
    pub objective_id: Uuid,
    pub owner_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub metric_type: MetricType,
    pub start_value: f64,
    pub target_value: f64,
    pub current_value: f64,
    pub unit: Option<String>,
    pub weight: f32,
    pub due_date: Option<NaiveDate>,
    pub status: KRStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MetricType {
    Percentage,
    Number,
    Currency,
    Boolean,
}

/// #3253 — the period a template is meant to be applied to. The gallery uses
/// it to derive a default period (`q4-2026`, `annual-2026`, …) when the caller
/// does not name one, and the apply endpoint validates it like any other
/// period label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeriodKind {
    Month,
    Quarter,
    Half,
    Annual,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KRStatus {
    NotStarted,
    InProgress,
    AtRisk,
    Completed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckIn {
    pub id: Uuid,
    pub key_result_id: Uuid,
    pub user_id: Uuid,
    pub previous_value: f64,
    pub new_value: f64,
    pub note: String,
    pub confidence: Confidence,
    pub blockers: Option<String>,
    /// `manual`, `import`, `auto` or `demo`.
    pub source: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GoalTemplate {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub objective_template: ObjectiveTemplate,
    pub key_result_templates: Vec<KeyResultTemplate>,
    pub is_system: bool,
    pub created_at: DateTime<Utc>,
    /// #3253 — the skeleton's intended cadence, tags and bookkeeping. All of
    /// them travel with the template so the gallery can preview an apply
    /// without a second read.
    pub period_kind: PeriodKind,
    pub tags: Vec<String>,
    pub usage_count: i32,
    pub created_by: Option<Uuid>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ObjectiveTemplate {
    pub title: String,
    #[serde(default)]
    pub description: String,
}

/// One key result in a template's skeleton. The first three fields are the
/// original shape (still what `AI suggest` publishes); the rest were added for
/// the template library (#3253) so an apply reproduces the full key result —
/// start value, weight and scoring type — not just a title and a target.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct KeyResultTemplate {
    pub title: String,
    pub metric_type: MetricType,
    pub suggested_target: Option<f64>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub start_value: Option<f64>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub weight: Option<f32>,
    #[serde(default)]
    pub scoring_type: Option<ScoringType>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlignmentNode {
    pub objective: Objective,
    pub key_results: Vec<KeyResult>,
    pub children: Vec<AlignmentNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalsDashboard {
    pub total_objectives: i64,
    pub completed_objectives: i64,
    pub at_risk_objectives: i64,
    pub total_key_results: i64,
    pub at_risk_key_results: i64,
    pub average_progress: f32,
    /// 0–1 mean of the stored objective scores (#3248). `progress` is the last
    /// recomputed score in percent, so the two always agree.
    pub average_score: f32,
    pub upcoming_check_ins: Vec<UpcomingCheckIn>,
    pub recent_activity: Vec<GoalActivity>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpcomingCheckIn {
    pub key_result_id: Uuid,
    pub key_result_title: String,
    pub objective_title: String,
    pub due_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalActivity {
    pub id: Uuid,
    pub activity_type: GoalActivityType,
    pub user_id: Uuid,
    pub user_name: String,
    pub objective_id: Option<Uuid>,
    pub key_result_id: Option<Uuid>,
    pub description: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalActivityType {
    ObjectiveCreated,
    ObjectiveUpdated,
    ObjectiveCompleted,
    KeyResultCreated,
    KeyResultUpdated,
    CheckInRecorded,
    ProgressChanged,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ListObjectivesQuery {
    pub owner_id: Option<Uuid>,
    pub status: Option<String>,
    pub period: Option<String>,
    pub parent_id: Option<Uuid>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    /// #3249 — archived objectives are hidden unless this is `true`.
    #[serde(default)]
    pub include_archived: Option<bool>,
    /// #3249 — the Archived view: only archived rows, regardless of the pair.
    #[serde(default)]
    pub archived_only: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateObjectiveRequest {
    pub title: String,
    pub description: Option<String>,
    pub period: String,
    pub period_start: Option<NaiveDate>,
    pub period_end: Option<NaiveDate>,
    pub parent_id: Option<Uuid>,
    pub visibility: Option<Visibility>,
    /// Share of the parent's progress this objective carries (#3220). Must be
    /// positive; absent means `1`.
    #[serde(default)]
    pub weight: Option<f32>,
    pub tags: Option<Vec<String>>,
    pub owner_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateObjectiveRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: Option<ObjectiveStatus>,
    pub visibility: Option<Visibility>,
    /// Re-parent the objective. Absent leaves the alignment untouched; the
    /// edge is validated against cycles before it is stored (#3220).
    #[serde(default)]
    pub parent_id: Option<Uuid>,
    /// Share of the parent's progress this objective carries (#3220). Must be
    /// positive; absent keeps the stored weight.
    #[serde(default)]
    pub weight: Option<f32>,
    /// Own progress of a leaf objective, 0–100 (#3220). A parent's progress is
    /// recomputed from its children when the alignment tree is read.
    #[serde(default)]
    pub progress: Option<f32>,
    pub period_start: Option<NaiveDate>,
    pub period_end: Option<NaiveDate>,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateKeyResultRequest {
    pub title: String,
    pub description: Option<String>,
    pub metric_type: MetricType,
    pub start_value: Option<f64>,
    pub target_value: f64,
    pub unit: Option<String>,
    pub weight: Option<f32>,
    pub due_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateKeyResultRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub target_value: Option<f64>,
    pub current_value: Option<f64>,
    pub weight: Option<f32>,
    pub due_date: Option<NaiveDate>,
    pub status: Option<KRStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateCheckInRequest {
    pub new_value: f64,
    pub note: Option<String>,
    pub confidence: Option<Confidence>,
    pub blockers: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AISuggestRequest {
    pub context: String,
    pub role: Option<String>,
    pub department: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AISuggestion {
    pub objective: ObjectiveTemplate,
    pub key_results: Vec<KeyResultTemplate>,
    pub rationale: String,
}

#[derive(Debug, thiserror::Error)]
pub enum GoalsError {
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("Unauthorized: {0}")]
    Unauthorized(String),
    #[error("Forbidden: {0}")]
    Forbidden(String),
    #[error("Validation error: {0}")]
    Validation(String),
    /// A status change the lifecycle does not allow (#3248). Answered as a
    /// typed 400 carrying both ends, so a client can explain the refusal.
    #[error("Illegal status transition: {from} -> {to}")]
    InvalidTransition { from: String, to: String },
    /// #3249 — an archived objective is read-only. Every write path (edit,
    /// key result, check-in, grade) refuses with this typed 409.
    #[error("Objective is archived: {objective_id}")]
    ArchivedReadOnly { objective_id: Uuid },
    /// #3249 — archiving a parent while an active child still aligns to it
    /// would leave an active objective under an archived one. The refusal names
    /// the blocking children.
    #[error("Objective has active aligned children: {objective_id}")]
    ActiveChildren {
        objective_id: Uuid,
        children: Vec<Uuid>,
    },
    /// #3249 — restoring a child whose parent is archived would recreate the
    /// same illegal state.
    #[error("Parent objective {parent_id} of {objective_id} is archived")]
    ArchivedParent { objective_id: Uuid, parent_id: Uuid },
    /// #3249 — archive and restore are owner-or-admin operations.
    #[error("Caller is not the objective owner: {objective_id}")]
    NotOwner { objective_id: Uuid },
    /// #3255 — an export request outside the caller's permission. The scope
    /// names what was refused (`organization` for a non-admin asking for the
    /// whole workspace) and is answered as the typed `export_forbidden` code.
    #[error("Export forbidden for scope: {scope}")]
    ExportForbidden { scope: String },
    #[error("Database error: {0}")]
    Database(String),
}

/// Lets `?` on a `diesel::result::Error` inside a transaction roll back the
/// mutation while keeping the `GoalsError` the handlers already return.
impl From<diesel::result::Error> for GoalsError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Database(error.to_string())
    }
}

mod confidence;
mod from_label;
pub(crate) mod into_response;
mod krstatus;
mod metric_type;
mod objective;
mod record_to_objective;
mod to_str;

pub use objective::*;
pub(crate) use record_to_objective::*;

#[cfg(test)]
#[path = "goals_types_tests.rs"]
mod label_tests;
