use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::import::ImportWarning;
use crate::types::{Project, ProjectTask, Resource, ResourceAssignment};

/// #4275 — whether a source plan identity can be verified for revision
/// matching. Matching is by verified plan lineage and typed source UID, never
/// by row position or task name.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LineageStatus {
    Verified,
    Uncertain,
    Mismatch,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RevisionChangeSummary {
    pub added: usize,
    pub moved: usize,
    pub changed: usize,
    pub deleted: usize,
    pub conflicting: usize,
    pub unchanged: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevisionIssue {
    pub entity: String,
    pub source_uid: Option<i64>,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingDecision {
    pub code: String,
    pub subject_id: Option<Uuid>,
    pub entity: String,
    pub source_uid: Option<i64>,
    pub message: String,
    pub choices: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevisionRow {
    pub entity: String,
    pub source_uid: Option<i64>,
    pub current_id: Option<Uuid>,
    pub incoming_id: Option<Uuid>,
    pub current_name: Option<String>,
    pub incoming_name: Option<String>,
    pub wbs: Option<String>,
    /// `added`, `moved`, `changed`, `deleted`, `conflicting` or `unchanged`.
    pub kind: String,
    pub changed_fields: Vec<String>,
    pub dependency_effects: Vec<String>,
    pub milestone_effect: Option<String>,
    pub requires_decision: bool,
    /// #4267 — preview metadata for task rows: source parent UID, outline
    /// depth, milestone flag and dates so a new-project import can be reviewed
    /// before anything is committed.
    #[serde(default)]
    pub parent_source_uid: Option<i64>,
    #[serde(default)]
    pub outline_level: Option<u32>,
    #[serde(default)]
    pub is_milestone: bool,
    #[serde(default)]
    pub start_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    pub finish_date: Option<chrono::NaiveDate>,
}

/// P05 — one task in the expected affected set of a proposed revision, with
/// its direct change or downstream dependency impact and expected dates.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AffectedTask {
    pub source_uid: Option<i64>,
    pub name: String,
    /// `added`, `moved`, `changed`, `deleted`, `conflicting` or
    /// `dependency_impact`.
    pub kind: String,
    pub reason: String,
    pub expected_start_date: Option<chrono::NaiveDate>,
    pub expected_finish_date: Option<chrono::NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPreview {
    pub target_project_id: Option<Uuid>,
    /// P07 — current project revision this preview and its approval token are
    /// bound to. `None` for a new-project preview.
    #[serde(default)]
    pub base_revision: Option<u64>,
    pub source_plan_id: Option<String>,
    pub source_plan_uid: Option<i64>,
    /// P01/P08 — content-classified source kind and the exact output filename
    /// the exporter would use for a regenerated Project XML copy.
    #[serde(default)]
    pub source_kind: String,
    #[serde(default)]
    pub output_filename: String,
    /// P04/P08 — `minute` when exact times of day are stored, `date` when the
    /// plan only carries calendar dates.
    #[serde(default)]
    pub schedule_precision: String,
    /// P08 — `preview_only_not_saved` until committed; `already_applied` when
    /// this exact revision key was already saved.
    #[serde(default)]
    pub internal_save_status: String,
    /// P07 — approval token binding source bytes, current revision and the
    /// exact affected entity set; compare rejects a stale or altered approval.
    #[serde(default)]
    pub approval_token: String,
    /// P05 — expected affected task set (direct rows plus downstream links).
    #[serde(default)]
    pub affected_tasks: Vec<AffectedTask>,
    /// P05/P06 — conditions that block apply without any decision choice.
    #[serde(default)]
    pub blocking_issues: Vec<RevisionIssue>,
    /// #4267 — project-level dates and counts shown before committing either a
    /// new import or a revision.
    #[serde(default)]
    pub project_name: String,
    #[serde(default)]
    pub project_start_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    pub project_finish_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    pub project_start_datetime: Option<chrono::NaiveDateTime>,
    #[serde(default)]
    pub project_finish_datetime: Option<chrono::NaiveDateTime>,
    #[serde(default)]
    pub task_count: usize,
    #[serde(default)]
    pub resource_count: usize,
    #[serde(default)]
    pub assignment_count: usize,
    #[serde(default)]
    pub calendar_count: usize,
    pub lineage_status: LineageStatus,
    pub lineage_verified: bool,
    pub already_applied: bool,
    pub rows: Vec<RevisionRow>,
    pub pending_decisions: Vec<PendingDecision>,
    pub duplicate_uids: Vec<RevisionIssue>,
    pub unresolved_references: Vec<RevisionIssue>,
    pub warnings: Vec<ImportWarning>,
    pub changes: RevisionChangeSummary,
    pub can_apply_without_decisions: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevisionDecision {
    pub code: String,
    #[serde(default)]
    pub subject_id: Option<Uuid>,
    pub choice: String,
}

#[derive(Debug, Clone)]
pub struct RevisionApplyOutput {
    pub project: Project,
    pub tasks: Vec<ProjectTask>,
    pub resources: Vec<Resource>,
    pub assignments: Vec<ResourceAssignment>,
    pub applied_changes: RevisionChangeSummary,
    pub warnings: Vec<ImportWarning>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevisionApplyResult {
    pub project: Project,
    pub tasks: Vec<ProjectTask>,
    pub resources: Vec<Resource>,
    pub assignments: Vec<ResourceAssignment>,
    pub revision: u64,
    pub idempotent: bool,
    pub rollback_id: Option<Uuid>,
    pub applied_changes: RevisionChangeSummary,
    pub warnings: Vec<ImportWarning>,
}

#[derive(Debug, Clone)]
pub enum RevisionError {
    NotFound,
    LineageMismatch(String),
    MissingDecision(String),
    InvalidDecision(String),
    /// P05 — a cycle, missing predecessor or impossible constraint blocks the
    /// proposed schedule.
    ScheduleConflict(String),
    /// P06 — an unknown resource unit scaling version is refused.
    InvalidResourceUnits(String),
    /// P06 — unresolved task, resource or assignment references block apply.
    UnresolvedReferences(String),
}

impl std::fmt::Display for RevisionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(formatter, "project not found"),
            Self::LineageMismatch(message) => write!(formatter, "{message}"),
            Self::MissingDecision(message) => write!(formatter, "{message}"),
            Self::InvalidDecision(message) => write!(formatter, "{message}"),
            Self::ScheduleConflict(message) => write!(formatter, "{message}"),
            Self::InvalidResourceUnits(message) => write!(formatter, "{message}"),
            Self::UnresolvedReferences(message) => write!(formatter, "{message}"),
        }
    }
}

impl RevisionApplyOutput {
    pub fn from_result(result: crate::import::ImportResult, applied_changes: RevisionChangeSummary) -> Self {
        Self {
            project: result.project,
            tasks: result.tasks,
            resources: result.resources,
            assignments: result.assignments,
            applied_changes,
            warnings: result.warnings,
        }
    }
}
