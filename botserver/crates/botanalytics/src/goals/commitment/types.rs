//! Wire types of the versioned approved commitment (#4280).

use super::super::*;
use chrono::DateTime;

/// The direction of a measurement definition. Stored as a stable label so a
/// lower-is-better engineering metric (p95 latency, defects) can never be
/// scored as if higher were better.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommitmentDirection {
    HigherIsBetter,
    LowerIsBetter,
}

impl CommitmentDirection {
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "higher_is_better" | "higher" | "increase" | "up" => Some(Self::HigherIsBetter),
            "lower_is_better" | "lower" | "decrease" | "down" => Some(Self::LowerIsBetter),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::HigherIsBetter => "higher_is_better",
            Self::LowerIsBetter => "lower_is_better",
        }
    }

    pub(crate) fn from_label(raw: &str) -> Self {
        Self::parse(raw).unwrap_or(Self::HigherIsBetter)
    }

    pub fn is_lower(self) -> bool {
        matches!(self, Self::LowerIsBetter)
    }
}

/// Every standard field frozen at approval. The same shape is used for
/// Original, Approved, Current and a proposed revision so comparisons never
/// drift between surfaces.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommitmentDefinition {
    pub baseline: f64,
    pub target_value: f64,
    pub unit: Option<String>,
    pub measurement_method: String,
    pub direction: CommitmentDirection,
    pub tolerance: f64,
    pub weight: f32,
    pub deadline: Option<NaiveDate>,
    pub owner_id: Uuid,
    pub evidence_source: Option<String>,
    pub project_revision: Option<String>,
}

/// One append-only revision row. Field order matches `botschema`/migration.
#[derive(Debug, Clone, Queryable, Selectable, Insertable, AsChangeset)]
#[diesel(table_name = okr_commitment_revisions)]
pub struct CommitmentRevisionRecord {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub branch_id: Uuid,
    pub objective_id: Uuid,
    pub key_result_id: Uuid,
    pub revision: i32,
    pub status: String,
    pub baseline: BigDecimal,
    pub target_value: BigDecimal,
    pub unit: Option<String>,
    pub measurement_method: String,
    pub direction: String,
    pub tolerance: BigDecimal,
    pub weight: BigDecimal,
    pub deadline: Option<NaiveDate>,
    pub owner_id: Uuid,
    pub evidence_source: Option<String>,
    pub project_revision: Option<String>,
    pub reason: Option<String>,
    pub evidence: Option<String>,
    pub proposed_by: Uuid,
    pub proposed_at: DateTime<Utc>,
    pub approved_by: Option<Uuid>,
    pub approved_at: Option<DateTime<Utc>>,
    pub rejected_by: Option<Uuid>,
    pub rejected_at: Option<DateTime<Utc>>,
    pub effective_at: Option<DateTime<Utc>>,
    pub base_revision: i32,
    pub previous_grade: serde_json::Value,
    pub impact_snapshot: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

/// A metric/link line carried into the preview.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MilestoneLinkPreview {
    pub kind: String,
    pub id: String,
    pub title: String,
}

/// Parent rollup before/after the proposed definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParentRollupPreview {
    pub parent_id: Uuid,
    pub parent_title: String,
    pub before_score: f32,
    pub after_score: f32,
    pub before_progress: f32,
    pub after_progress: f32,
}

/// Due-date impact of a proposal, with linked milestones kept separate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DueDateImpact {
    pub current_due_date: Option<NaiveDate>,
    pub proposed_due_date: Option<NaiveDate>,
    pub changed: bool,
    pub milestone_links: Vec<MilestoneLinkPreview>,
}

/// Historical report facts that an approval must preserve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportingImpact {
    pub period: String,
    pub period_closed: bool,
    pub grade_before: f32,
    pub grade_after: f32,
    pub historical_grade: Option<f32>,
    pub pinned_grade: Option<f32>,
    pub manual_override: Option<f32>,
    pub manual_override_reason: Option<String>,
    pub manual_override_preserved: bool,
    pub historical_report_preserved: bool,
}

/// Preview shown before a revision is accepted: both definitions, affected
/// parent rollup, due dates, milestone links and reporting impact.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommitmentPreview {
    pub original_definition: Option<CommitmentDefinition>,
    pub approved_definition: Option<CommitmentDefinition>,
    pub proposed_definition: CommitmentDefinition,
    pub original_score: f32,
    pub approved_score: f32,
    pub proposed_score: f32,
    pub target_change_effect: f32,
    /// Scope changes never count as measured improvement: zero until a new
    /// reading actually moves the original definition.
    pub measurement_improvement: f32,
    pub grade_under_original: f32,
    pub grade_under_proposed: f32,
    pub derived_under_original: f32,
    pub derived_under_proposed: f32,
    pub parent_rollup: Option<ParentRollupPreview>,
    pub due_dates: DueDateImpact,
    pub milestone_links: Vec<MilestoneLinkPreview>,
    pub reporting_impact: ReportingImpact,
}

/// One revision as the API publishes it. Reason and evidence are only present
/// for a permitted viewer; everyone else sees the redaction flag.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RevisionView {
    pub id: Uuid,
    pub revision: i32,
    pub status: String,
    pub definition: CommitmentDefinition,
    pub reason: Option<String>,
    pub evidence: Option<String>,
    pub sensitive_restricted: bool,
    pub proposed_by: Uuid,
    pub proposed_at: DateTime<Utc>,
    pub approved_by: Option<Uuid>,
    pub approved_at: Option<DateTime<Utc>>,
    pub rejected_by: Option<Uuid>,
    pub rejected_at: Option<DateTime<Utc>>,
    pub effective_at: Option<DateTime<Utc>>,
    pub base_revision: i32,
    pub target_changed: bool,
    pub changed_fields: Vec<String>,
    pub preview: Option<CommitmentPreview>,
    pub historical_report: Option<serde_json::Value>,
    pub can_decide: bool,
}

/// Compact Original / Approved / Current state for one key result.
#[derive(Debug, Clone, Serialize)]
pub struct CommitmentState {
    pub key_result_id: Uuid,
    pub objective_id: Uuid,
    pub archived: bool,
    pub read_only: bool,
    pub current_value: f64,
    pub original: Option<CommitmentDefinition>,
    pub approved: Option<CommitmentDefinition>,
    pub current: CommitmentDefinition,
    pub original_score: f32,
    pub approved_score: f32,
    pub current_score: f32,
    pub measurement_improvement: f32,
    pub target_change_effect: f32,
    pub grade: Option<f32>,
    pub pinned_grade: Option<f32>,
    pub manual_override: Option<f32>,
    pub manual_override_reason: Option<String>,
    pub period_closed: bool,
    pub can_approve: bool,
    pub can_view_sensitive: bool,
    pub revisions: Vec<RevisionView>,
    pub changed: bool,
    pub code: String,
}

/// `null` clears the deadline; a date sets it; absent leaves it unchanged.
pub(crate) fn nullable_date<'de, D>(deserializer: D) -> Result<Option<Option<NaiveDate>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<NaiveDate>::deserialize(deserializer).map(Some)
}

/// Body of `POST .../commitment/approve` (initial freeze). Every definition
/// field is optional: absent values come from the current key result.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct ApproveCommitmentRequest {
    pub baseline: Option<f64>,
    pub target_value: Option<f64>,
    pub unit: Option<String>,
    pub measurement_method: Option<String>,
    pub direction: Option<String>,
    pub tolerance: Option<f64>,
    pub weight: Option<f32>,
    #[serde(default, alias = "due_date", deserialize_with = "nullable_date")]
    pub deadline: Option<Option<NaiveDate>>,
    pub owner_id: Option<Uuid>,
    pub evidence_source: Option<String>,
    pub project_revision: Option<String>,
    pub effective_at: Option<DateTime<Utc>>,
    pub reason: Option<String>,
    pub evidence: Option<String>,
}

/// Body of `POST .../commitment/revisions`.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct ProposeCommitmentRequest {
    pub baseline: Option<f64>,
    pub target_value: Option<f64>,
    pub unit: Option<String>,
    pub measurement_method: Option<String>,
    pub direction: Option<String>,
    pub tolerance: Option<f64>,
    pub weight: Option<f32>,
    #[serde(default, alias = "due_date", deserialize_with = "nullable_date")]
    pub deadline: Option<Option<NaiveDate>>,
    pub owner_id: Option<Uuid>,
    pub evidence_source: Option<String>,
    pub project_revision: Option<String>,
    #[serde(default, alias = "base_revision")]
    pub expected_revision: Option<i32>,
    pub reason: Option<String>,
    pub evidence: Option<String>,
}

/// Body shared by approve/reject revision commands.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct CommitDecisionRequest {
    pub effective_at: Option<DateTime<Utc>>,
    pub reason: Option<String>,
}

/// One target-change event included in Weekly Review.
#[derive(Debug, Clone, Serialize)]
pub struct TargetChangeEvent {
    pub key_result_id: Uuid,
    pub objective_id: Uuid,
    pub objective_title: String,
    pub key_result_title: String,
    pub revision: i32,
    pub status: String,
    pub target_changed: bool,
    pub changed_fields: Vec<String>,
    pub previous_target: Option<f64>,
    pub new_target: f64,
    pub previous_deadline: Option<NaiveDate>,
    pub new_deadline: Option<NaiveDate>,
    pub reason: Option<String>,
    pub evidence: Option<String>,
    pub sensitive_restricted: bool,
    pub decided_at: Option<DateTime<Utc>>,
    pub effective_at: Option<DateTime<Utc>>,
}
