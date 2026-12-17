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
    /// #3251 — `company` / `department` / `team` / `individual`. The column is
    /// `NOT NULL DEFAULT 'individual'`, so a row that predates the hierarchy
    /// reads as an owner-based individual objective.
    pub level: String,
    /// Department a `department`/`team` objective belongs to.
    pub department_id: Option<Uuid>,
    /// Team a `team` objective belongs to.
    pub team_id: Option<Uuid>,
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
    /// #4280 — approved commitment revision that scored this reading.
    pub commitment_revision: i32,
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
    /// #4271 — persisted scoring mode (`linear`, `percentage`, `inverse`,
    /// `binary`). The client edits this field; the grade reads use it.
    #[serde(default = "default_scoring_type")]
    pub scoring_type: ScoringType,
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

fn default_scoring_type() -> ScoringType {
    ScoringType::Linear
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
    /// #4280 — approved measurement-definition revision; 0 for legacy rows.
    pub commitment_revision: i32,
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

/// #3251 — the alignment forest split by the level of each root. Every level is
/// present (empty when nothing is rooted there), so a client renders the four
/// sections without guessing which one is missing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlignmentLevelGroup {
    pub level: HierarchyLevel,
    /// Roots of this level, each with its (already nested and rolled-up)
    /// subtree.
    pub objectives: Vec<AlignmentNode>,
}

/// `GET /api/goals/alignment/by-level` — the tree grouped by level.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlignmentHierarchy {
    pub levels: Vec<AlignmentLevelGroup>,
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
    /// #4221 — cadence counts from the same evaluator as alerts/review.
    pub stale_key_results: i64,
    pub missed_deadline_key_results: i64,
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

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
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
    /// #3251 — the hierarchy contract refused a level or an alignment edge.
    /// `reason` is a machine label (`unknown_level`, `unit_required`,
    /// `unit_not_allowed`, `self_parent`, `cross_level`, `cross_department`,
    /// `cross_team`, `cross_owner`) and the ids name the edge, so the client
    /// localizes without server prose. Answered as a typed 422.
    #[error("Illegal hierarchy: {reason}")]
    IllegalHierarchy {
        reason: &'static str,
        objective_id: Option<Uuid>,
        parent_id: Option<Uuid>,
    },
    /// #3255 — an export request outside the caller's permission. The scope
    /// names what was refused (`organization` for a non-admin asking for the
    /// whole workspace) and is answered as the typed `export_forbidden` code.
    #[error("Export forbidden for scope: {scope}")]
    ExportForbidden { scope: String },
    /// #3250 — a custom period field the contract refuses. `code` is a machine
    /// label (`key_required`, `key_charset`, `label_required`, `range_inverted`,
    /// `timezone_invalid`, `rule_invalid`, `dates_not_allowed_on_rolling`) and
    /// `field` names the offending payload field, so the client can render a
    /// field-level error without parsing prose. Answered as a typed 422.
    #[error("Invalid period field {field}: {code}")]
    InvalidPeriod {
        code: &'static str,
        field: &'static str,
    },
    /// #3250 — the new range covers an existing period of the same workspace.
    /// Typed 409 carrying the blocking key.
    #[error("Period overlaps existing period {key}")]
    PeriodOverlap { key: String },
    /// #3250 — `key` identifies a period forever; a rename is refused.
    #[error("Period key is immutable: {key}")]
    PeriodKeyImmutable { key: String },
    /// #3250 — no registered period carries this key.
    #[error("Period not found: {key}")]
    PeriodNotFound { key: String },
    /// #3250 — a period with this key already exists in the workspace.
    #[error("Period already exists: {key}")]
    PeriodExists { key: String },
    /// #3250 — the rollover itself was refused (for example rolling a rolling
    /// window, whose bucket is time-derived and must not be copied).
    #[error("Period roll refused: {code}")]
    RollRefused { code: &'static str },
    /// #3251 — a payload that cannot be stored as an organization unit. The
    /// refusal names the machine reason and the offending field, never server
    /// prose, and is answered as a typed 422.
    #[error("Invalid org unit field {field}: {reason}")]
    OrgUnitInvalid {
        reason: &'static str,
        field: &'static str,
    },
    /// #3251 — the unit cannot be written because another unit already owns
    /// the identity (slug/company root) or because children/objectives still
    /// reference it. Answered as a typed 409 carrying the blocking unit ids.
    #[error("Org unit conflict: {reason}")]
    OrgUnitConflict {
        reason: &'static str,
        blockers: Vec<Uuid>,
    },
    /// #3251 — the caller is outside the unit subtree the action needs. The
    /// machine reason (`outside_unit_subtree`, `company_admin_required`,
    /// `unit_lead_required`) lets the client explain without server prose;
    /// answered as a typed 403.
    #[error("Org unit forbidden: {reason}")]
    OrgUnitForbidden { reason: &'static str },
    /// #4280 — an approved key result cannot be edited directly: a change to
    /// its definition must go through a reasoned revision and approval.
    #[error("Approved commitment is locked: {key_result_id}")]
    CommitmentLocked { key_result_id: Uuid },
    /// #4280 — the caller's base revision no longer matches the latest
    /// approved revision. The two numbers let the UI reload without prose.
    #[error("Commitment revision conflict: {key_result_id} {expected_revision} != {current_revision}")]
    CommitmentConflict {
        key_result_id: Uuid,
        expected_revision: i32,
        current_revision: i32,
    },
    /// #4280 — the caller is not a permitted commitment approver/rejector.
    #[error("Commitment forbidden: {reason}")]
    CommitmentForbidden { reason: &'static str },
    /// #4280 — approving/rejecting a revision that is already decided in a
    /// different terminal state is refused with its current status.
    #[error("Commitment revision {revision} is {status}")]
    CommitmentNotPending {
        key_result_id: Uuid,
        revision: i32,
        status: String,
    },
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
mod hierarchy_level;
pub(crate) mod into_response;
mod krstatus;
mod metric_type;
mod objective;
mod period;
mod record_to_objective;
mod requests;
mod to_str;

pub use hierarchy_level::*;
pub use objective::*;
pub use period::*;
pub(crate) use record_to_objective::*;
pub use requests::*;

#[cfg(test)]
#[path = "goals_types_tests.rs"]
mod label_tests;
