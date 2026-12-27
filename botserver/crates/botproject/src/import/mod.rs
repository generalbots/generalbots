pub(crate) use super::{
    baseline_slot_name, AssignmentMeta, BaselineApproval, BaselineAssignment, BaselineRevision,
    BaselineTask, CalendarDefinition, CalendarException, DailyActualWork, DependencyType, PreservedXmlElement, Project,
    ProjectBaselineSlot, ProjectSettings, ProjectStatus, ProjectTask, TimePhasedValue,
    Resource, ResourceAssignment, ResourceMeta, ResourceType, ScheduleDirection, SourceIdentity,
    TaskConstraintType, TaskDependency, TaskMeta, TaskMode, TaskPriority, TaskStatus, TaskType,
    Weekday, WorkingWindow, RESOURCE_UNITS_PERCENT_VERSION,
};
pub(crate) use chrono::Utc;
pub(crate) use serde::{Deserialize, Serialize};
pub(crate) use crate::resource_units::*;
pub(crate) use std::collections::HashMap;
pub(crate) use std::io::Read;
pub(crate) use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ImportFormat {
    MsProjectXml,
    MsProjectMpp,
    Csv,
    Json,
    Jira,
    Asana,
    Trello,
}

impl ImportFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::MsProjectXml => "ms_project_xml",
            Self::MsProjectMpp => "ms_project_mpp",
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Jira => "jira",
            Self::Asana => "asana",
            Self::Trello => "trello",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportOptions {
    pub format: ImportFormat,
    pub organization_id: Uuid,
    pub owner_id: Uuid,
    pub import_resources: bool,
    pub import_assignments: bool,
    pub import_dependencies: bool,
    pub import_custom_fields: bool,
    pub map_users: HashMap<String, Uuid>,
    pub default_resource_rate: f64,
    pub preserve_task_ids: bool,
    pub conflict_resolution: ConflictResolution,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConflictResolution {
    Skip,
    Overwrite,
    CreateNew,
    Merge,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportResult {
    pub project: Project,
    pub tasks: Vec<ProjectTask>,
    pub resources: Vec<Resource>,
    pub assignments: Vec<ResourceAssignment>,
    pub warnings: Vec<ImportWarning>,
    pub errors: Vec<ImportError>,
    pub stats: ImportStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportStats {
    pub tasks_imported: u32,
    pub tasks_skipped: u32,
    pub resources_imported: u32,
    pub dependencies_imported: u32,
    pub assignments_imported: u32,
    pub custom_fields_imported: u32,
    pub import_duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportWarning {
    pub code: String,
    pub message: String,
    pub source_element: Option<String>,
    pub suggested_action: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportError {
    pub code: String,
    pub message: String,
    pub source_element: Option<String>,
    pub fatal: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct MsProjectXml {
    /// #4275 — source plan lineage identity and typed unique ID. Older and
    /// hand-authored files may only carry one of these; both are kept so a
    /// revision preview can verify lineage instead of matching by row order.
    #[serde(rename = "GUID", default)]
    guid: Option<String>,
    #[serde(rename = "SourcePlanId", default)]
    source_plan_id: Option<String>,
    #[serde(rename = "SourcePlanUID", default)]
    source_plan_uid: Option<i64>,
    #[serde(rename = "UID", default)]
    uid: Option<i64>,
    #[serde(rename = "Name", default)]
    name: Option<String>,
    #[serde(rename = "Title", default)]
    title: Option<String>,
    #[serde(rename = "StartDate", default)]
    start_date: Option<String>,
    #[serde(rename = "FinishDate", default)]
    finish_date: Option<String>,
    /// #3726 — declared working hours per day and the project calendar.
    /// MS Project writes `MinutesPerDay`; `HoursPerDay` is accepted too so a
    /// hand-authored or previously exported file keeps its value.
    #[serde(rename = "HoursPerDay", default)]
    hours_per_day: Option<f32>,
    #[serde(rename = "MinutesPerDay", default)]
    minutes_per_day: Option<i32>,
    #[serde(rename = "CalendarUID", default)]
    calendar_uid: Option<i32>,
    #[serde(rename = "StatusDate", default)]
    status_date: Option<String>,
    /// #4276 — `1` (or absent) schedules from project start; `0` from finish.
    #[serde(rename = "ScheduleFromStart", default)]
    schedule_from_start: Option<bool>,
    #[serde(rename = "BaselineSlots", default)]
    baseline_slots: Option<MsProjectBaselineSlots>,
    #[serde(rename = "Calendars", default)]
    calendars: Option<MsProjectCalendars>,
    #[serde(rename = "Tasks", default)]
    tasks: Option<MsProjectTasks>,
    #[serde(rename = "Resources", default)]
    resources: Option<MsProjectResources>,
    #[serde(rename = "Assignments", default)]
    assignments: Option<MsProjectAssignments>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct MsProjectTasks {
    #[serde(rename = "Task", default)]
    task: Vec<MsProjectTask>,
}

#[derive(Debug, Clone, Deserialize)]
struct MsProjectBaselineSlots {
    #[serde(rename = "BaselineSlot", default)]
    baseline_slot: Vec<MsProjectBaselineSlot>,
}

#[derive(Debug, Clone, Deserialize)]
struct MsProjectBaselineSlot {
    #[serde(rename = "Number", default)]
    number: i32,
    #[serde(rename = "Name", default)]
    name: Option<String>,
    #[serde(rename = "Revision", default)]
    revision: Vec<MsProjectBaselineRevision>,
}

#[derive(Debug, Clone, Deserialize)]
struct MsProjectBaselineRevision {
    #[serde(rename = "Number", default)]
    number: i32,
    #[serde(rename = "Author", default)]
    author: Option<String>,
    #[serde(rename = "Reason", default)]
    reason: Option<String>,
    #[serde(rename = "ApprovedBy", default)]
    approved_by: Option<String>,
    #[serde(rename = "ApproverId", default)]
    approver_id: Option<String>,
    #[serde(rename = "ApprovedAt", default)]
    approved_at: Option<String>,
    #[serde(rename = "EffectiveAt", default)]
    effective_at: Option<String>,
    #[serde(rename = "CapturedAt", default)]
    captured_at: Option<String>,
    #[serde(rename = "ProjectStart", default)]
    project_start: Option<String>,
    #[serde(rename = "ProjectFinish", default)]
    project_finish: Option<String>,
    #[serde(rename = "Currency", default)]
    currency: Option<String>,
    #[serde(rename = "BaselineTask", default)]
    task: Vec<MsProjectBaselineTask>,
    #[serde(rename = "BaselineAssignment", default)]
    assignment: Vec<MsProjectBaselineAssignment>,
}

#[derive(Debug, Clone, Deserialize)]
struct MsProjectBaselineTask {
    #[serde(rename = "TaskUID", default)]
    task_uid: i32,
    #[serde(rename = "UID", default)]
    uid: Option<String>,
    #[serde(rename = "Name", default)]
    name: Option<String>,
    #[serde(rename = "WBS", default)]
    wbs: Option<String>,
    #[serde(rename = "OutlineLevel", default)]
    outline_level: Option<i32>,
    #[serde(rename = "Start", default)]
    start: Option<String>,
    #[serde(rename = "Finish", default)]
    finish: Option<String>,
    #[serde(rename = "Duration", default)]
    duration: Option<String>,
    #[serde(rename = "Work", default)]
    work: Option<String>,
    #[serde(rename = "ActualWork", default)]
    actual_work: Option<String>,
    #[serde(rename = "Cost", default)]
    cost: Option<f64>,
    #[serde(rename = "PercentComplete", default)]
    percent_complete: Option<i32>,
    #[serde(rename = "Summary", default)]
    summary: Option<bool>,
    #[serde(rename = "Milestone", default)]
    milestone: Option<bool>,
    #[serde(rename = "BaselineTimephasedData", default)]
    time_phased: Vec<MsProjectBaselineTimephased>,
}

#[derive(Debug, Clone, Deserialize)]
struct MsProjectBaselineTimephased {
    #[serde(rename = "Date", default)]
    date: Option<String>,
    #[serde(rename = "PlannedWork", default)]
    planned_work: Option<String>,
    #[serde(rename = "ActualWork", default)]
    actual_work: Option<String>,
    #[serde(rename = "PlannedCost", default)]
    planned_cost: Option<f64>,
    #[serde(rename = "ActualCost", default)]
    actual_cost: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
struct MsProjectBaselineAssignment {
    #[serde(rename = "TaskUID", default)]
    task_uid: i32,
    #[serde(rename = "ResourceUID", default)]
    resource_uid: i32,
    #[serde(rename = "ResourceName", default)]
    resource_name: Option<String>,
    #[serde(rename = "Units", default)]
    units: Option<f64>,
    #[serde(rename = "Work", default)]
    work: Option<String>,
    #[serde(rename = "Cost", default)]
    cost: Option<f64>,
    #[serde(rename = "Start", default)]
    start: Option<String>,
    #[serde(rename = "Finish", default)]
    finish: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct MsTaskActuals {
    #[serde(rename = "ActualWorkEntry", default)]
    actual_work_entry: Vec<MsActualWorkEntry>,
}

#[derive(Debug, Clone, Deserialize)]
struct MsActualWorkEntry {
    #[serde(rename = "Date", default)]
    date: Option<String>,
    #[serde(rename = "Hours", default)]
    hours: Option<f32>,
}

#[derive(Debug, Clone, Deserialize)]
struct MsTaskBaseline {
    #[serde(rename = "Number", default)]
    number: i32,
    #[serde(rename = "Start", default)]
    start: Option<String>,
    #[serde(rename = "Finish", default)]
    finish: Option<String>,
    #[serde(rename = "Work", default)]
    work: Option<String>,
    #[serde(rename = "ActualWork", default)]
    actual_work: Option<String>,
    #[serde(rename = "Cost", default)]
    cost: Option<f64>,
    #[serde(rename = "Duration", default)]
    duration: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct MsProjectTask {
    #[serde(rename = "UID", default)]
    uid: i32,
    #[serde(rename = "ParentUID", default)]
    parent_uid: Option<i32>,
    #[serde(rename = "Name", default)]
    name: Option<String>,
    #[serde(rename = "IsNull", default)]
    is_null: Option<bool>,
    #[serde(rename = "WBS", default)]
    wbs: Option<String>,
    #[serde(rename = "OutlineLevel", default)]
    outline_level: Option<i32>,
    #[serde(rename = "Priority", default)]
    priority: Option<i32>,
    #[serde(rename = "Start", default)]
    start: Option<String>,
    #[serde(rename = "Finish", default)]
    finish: Option<String>,
    #[serde(rename = "Duration", default)]
    duration: Option<String>,
    #[serde(rename = "Work", default)]
    work: Option<String>,
    #[serde(rename = "PercentComplete", default)]
    percent_complete: Option<i32>,
    #[serde(rename = "PercentWorkComplete", default)]
    percent_work_complete: Option<i32>,
    #[serde(rename = "PhysicalPercentComplete", default)]
    physical_percent_complete: Option<i32>,
    #[serde(rename = "ActualStart", default)]
    actual_start: Option<String>,
    #[serde(rename = "ActualFinish", default)]
    actual_finish: Option<String>,
    #[serde(rename = "RemainingDuration", default)]
    remaining_duration: Option<String>,
    #[serde(rename = "RemainingWork", default)]
    remaining_work: Option<String>,
    #[serde(rename = "ActualWork", default)]
    actual_work: Option<String>,
    #[serde(rename = "FixedCost", default)]
    fixed_cost: Option<f64>,
    #[serde(rename = "Cost", default)]
    cost: Option<f64>,
    #[serde(rename = "Milestone", default)]
    milestone: Option<bool>,
    #[serde(rename = "Summary", default)]
    summary: Option<bool>,
    #[serde(rename = "Critical", default)]
    critical: Option<bool>,
    #[serde(rename = "Manual", default)]
    manual: Option<bool>,
    #[serde(rename = "ConstraintType", default)]
    constraint_type: Option<i32>,
    #[serde(rename = "ConstraintDate", default)]
    constraint_date: Option<String>,
    #[serde(rename = "Deadline", default)]
    deadline: Option<String>,
    #[serde(rename = "ElapsedDuration", default)]
    elapsed_duration: Option<bool>,
    /// #4277 — source task calendar UID (inherits the project calendar when absent).
    #[serde(rename = "CalendarUID", default)]
    calendar_uid: Option<i32>,
    #[serde(rename = "Notes", default)]
    notes: Option<String>,
    #[serde(rename = "PredecessorLink", default)]
    predecessor_links: Vec<MsPredecessorLink>,
    #[serde(rename = "Actuals", default)]
    actuals: Option<MsTaskActuals>,
    #[serde(rename = "Baseline", default)]
    baseline: Vec<MsTaskBaseline>,
}

#[derive(Debug, Clone, Deserialize)]
struct MsPredecessorLink {
    #[serde(rename = "PredecessorUID", default)]
    predecessor_uid: i32,
    #[serde(rename = "Type", default)]
    link_type: Option<i32>,
    #[serde(rename = "LinkLag", default)]
    link_lag: Option<i32>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct MsProjectResources {
    #[serde(rename = "Resource", default)]
    resource: Vec<MsProjectResource>,
}

#[derive(Debug, Clone, Deserialize)]
struct MsProjectResource {
    #[serde(rename = "UID", default)]
    uid: i32,
    #[serde(rename = "Name", default)]
    name: Option<String>,
    #[serde(rename = "Type", default)]
    resource_type: Option<i32>,
    #[serde(rename = "IsNull", default)]
    is_null: Option<bool>,
    #[serde(rename = "MaxUnits", default)]
    max_units: Option<f64>,
    #[serde(rename = "StandardRate", default)]
    standard_rate: Option<f64>,
    #[serde(rename = "OvertimeRate", default)]
    overtime_rate: Option<f64>,
    #[serde(rename = "CostPerUse", default)]
    cost_per_use: Option<f64>,
    #[serde(rename = "EmailAddress", default)]
    email_address: Option<String>,
    /// #3726 — a resource calendar different from the project calendar is
    /// disclosed, not silently replaced by the project working week.
    #[serde(rename = "CalendarUID", default)]
    calendar_uid: Option<i32>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct MsProjectAssignments {
    #[serde(rename = "Assignment", default)]
    assignment: Vec<MsProjectAssignment>,
}

#[derive(Debug, Clone, Deserialize)]
struct MsProjectAssignment {
    #[serde(rename = "UID", default)]
    uid: i32,
    #[serde(rename = "TaskUID", default)]
    task_uid: i32,
    #[serde(rename = "ResourceUID", default)]
    resource_uid: i32,
    #[serde(rename = "Units", default)]
    units: Option<f64>,
    #[serde(rename = "Work", default)]
    work: Option<String>,
    #[serde(rename = "Start", default)]
    start: Option<String>,
    #[serde(rename = "Finish", default)]
    finish: Option<String>,
    #[serde(rename = "Cost", default)]
    cost: Option<f64>,
}

#[derive(Default)]
pub struct ProjectImportService;

mod import_options;
mod limits;
mod parse_ms_date;

pub use limits::{
    enforce_import_limits, preflight_ms_project_xml, ImportLimitError, MAX_IMPORT_ASSIGNMENTS,
    MAX_IMPORT_RESOURCES, MAX_IMPORT_TASKS, MAX_IMPORT_WARNINGS,
};
mod import;
mod import_csv;
mod import_ms_project_mpp;
mod mpp_plan;
mod mpp_support;
mod import_ms_project_xml;
mod mspdi_format;
mod import_xml_dependencies;
mod import_xml_fidelity;
mod ms_project_calendar;
mod preserved_xml;
mod parse_date_flexible;

use ms_project_calendar::*;
use parse_date_flexible::*;
use parse_ms_date::*;

#[cfg(test)]
#[path = "import_parsers_tests.rs"]
mod import_parsers_tests;
#[cfg(test)]
#[path = "import_xml_fidelity_tests.rs"]
mod import_xml_fidelity_tests;
#[cfg(test)]
#[path = "milestone_reference_tests.rs"]
mod milestone_reference_tests;
#[cfg(test)]
#[path = "calendar_preservation_tests.rs"]
mod calendar_preservation_tests;
#[cfg(test)]
#[path = "calendar_distinct_tests.rs"]
mod calendar_distinct_tests;
#[cfg(test)]
#[path = "project_xml_oracle.rs"]
mod project_xml_oracle;
#[cfg(test)]
#[path = "project_xml_oracle_tests.rs"]
mod project_xml_oracle_tests;
