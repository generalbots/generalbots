use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Missing patch fields preserve their values. Explicit null clears them.
fn deserialize_double_option<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub start_date: NaiveDate,
    pub end_date: Option<NaiveDate>,
    pub status: ProjectStatus,
    pub owner_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub settings: ProjectSettings,
    /// #4273 — monotonic per-project revision for optimistic concurrency and
    /// durable acknowledgement. Older snapshots deserialize at revision 0.
    #[serde(default)]
    pub revision: u64,
    /// #4278 — one project-wide status date used for actuals, remaining work
    /// and earned-value reporting.
    #[serde(default)]
    pub status_date: Option<NaiveDate>,
    /// #4278 — approved baseline slots (Baseline and Baseline1–Baseline10).
    #[serde(default)]
    pub baselines: Vec<ProjectBaselineSlot>,
    /// #4279 — published earned-value performance measures. Each entry keeps
    /// the project revision, reporting date and value it was computed from, so
    /// a later baseline change never rewrites a published figure.
    #[serde(default)]
    pub reporting_publications: Vec<crate::reporting::PublishedPerformanceMeasure>,
    /// #4275 — single-revision rollback records captured before an import
    /// revision replaced tasks, resources or assignments.
    #[serde(default)]
    pub revision_rollbacks: Vec<ProjectRevisionRollback>,
}

/// #4275 — previous state of a project revision so an applied contractor
/// schedule import can be rolled back as one atomic change.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectRevisionRollback {
    pub id: Uuid,
    pub created_at: DateTime<Utc>,
    pub applied_revision: u64,
    pub previous_revision: u64,
    pub source_plan_id: Option<String>,
    pub import_key: Option<String>,
    pub previous_project: Box<Project>,
    pub previous_tasks: Vec<ProjectTask>,
    pub previous_resources: Vec<Resource>,
    pub previous_assignments: Vec<ResourceAssignment>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProjectStatus {
    Planning,
    Active,
    OnHold,
    Completed,
    Cancelled,
}

/// P02 — an unrecognised source XML element kept verbatim so a save/export
/// never silently drops ExtendedAttribute, custom field, timephased or vendor
/// data. The raw XML slice is re-emitted unchanged inside the same parent
/// context (Project, Task, Resource or Assignment).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct PreservedXmlElement {
    #[serde(default)]
    pub element: String,
    #[serde(default)]
    pub xml: String,
    /// P02 — owning source context: `project`, `task`, `resource` or
    /// `assignment`. Empty on legacy snapshots means project root.
    #[serde(default)]
    pub parent_kind: String,
    /// P02 — source `<UID>` of the owning Task/Resource/Assignment, if any.
    #[serde(default)]
    pub parent_uid: Option<i64>,
}

pub const PRESERVED_PARENT_PROJECT: &str = "project";
pub const PRESERVED_PARENT_TASK: &str = "task";
pub const PRESERVED_PARENT_RESOURCE: &str = "resource";
pub const PRESERVED_PARENT_ASSIGNMENT: &str = "assignment";

impl PreservedXmlElement {
    /// Legacy records with no saved context are project-level, matching the
    /// pre-parent-aware exporter behavior.
    pub fn effective_parent_kind(&self) -> &str {
        let kind = self.parent_kind.trim();
        if kind.is_empty() {
            PRESERVED_PARENT_PROJECT
        } else {
            kind
        }
    }

    pub fn belongs_to_parent(&self, parent_kind: &str, parent_uid: Option<i64>) -> bool {
        let actual = self.effective_parent_kind();
        let tracked = actual == PRESERVED_PARENT_TASK
            || actual == PRESERVED_PARENT_RESOURCE
            || actual == PRESERVED_PARENT_ASSIGNMENT;
        if parent_kind == PRESERVED_PARENT_PROJECT {
            actual == PRESERVED_PARENT_PROJECT || !tracked
        } else {
            (parent_kind == PRESERVED_PARENT_TASK
                || parent_kind == PRESERVED_PARENT_RESOURCE
                || parent_kind == PRESERVED_PARENT_ASSIGNMENT)
                && actual == parent_kind
                && self.parent_uid.is_some()
                && self.parent_uid == parent_uid
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSettings {
    pub working_days: Vec<Weekday>,
    /// #3745 — exception dates the project calendar is closed on. Empty when
    /// the plan only declares a working week; the client schedule and the
    /// server CPM both skip these dates exactly like a weekend.
    #[serde(default)]
    pub holidays: Vec<NaiveDate>,
    pub hours_per_day: f32,
    pub default_task_duration_days: u32,
    pub auto_schedule: bool,
    pub show_critical_path: bool,
    pub currency: String,
    /// #3726 — the source calendar identity (MS Project `CalendarUID`). Kept so
    /// an exported file points at the same calendar; `None` for projects that
    /// never carried one. Defaulted for snapshots written before this field.
    #[serde(default)]
    pub source_calendar_uid: Option<i32>,
    #[serde(default)]
    pub source_calendar_name: Option<String>,
    /// #4277 — explicit split shifts / working windows. Empty uses the
    /// derived hours-per-day day window.
    #[serde(default)]
    pub working_windows: Vec<WorkingWindow>,
    /// #4277 — date-specific shutdowns and exceptional working days
    /// (including inherited calendar exceptions).
    #[serde(default)]
    pub calendar_exceptions: Vec<CalendarException>,
    /// #4277 — all calendars carried by the source plan so task and resource
    /// calendar identities round-trip through save/export.
    #[serde(default)]
    pub calendars: Vec<CalendarDefinition>,
    /// #4277 — exact local project start/finish timestamps when the source
    /// carries times of day; dates alone stay the display span.
    #[serde(default)]
    pub project_start_datetime: Option<chrono::NaiveDateTime>,
    #[serde(default)]
    pub project_finish_datetime: Option<chrono::NaiveDateTime>,
    /// #4276 — forward (project start) or backward (project finish) scheduling.
    #[serde(default)]
    pub schedule_direction: ScheduleDirection,
    /// #4275 — source plan lineage identity and typed UID.
    #[serde(default)]
    pub source_plan_id: Option<String>,
    #[serde(default)]
    pub source_plan_uid: Option<i64>,
    /// #4274 — capacity/assignment unit provenance. 0 = legacy snapshot with
    /// unversioned percentage-point numbers (never guessed by magnitude);
    /// 1 = ratio where 1.0 is 100%; 2 = percentage points where 100 is one
    /// full-time resource.
    #[serde(default)]
    pub resource_units_version: u8,
    /// #4273 — idempotency key for a durable import retry.
    #[serde(default)]
    pub import_key: Option<String>,
    /// #4275 — including a second import of the same contractor revision
    /// returns the current project without creating another revision.
    #[serde(default)]
    pub applied_revision_keys: Vec<String>,
    /// #4272 — the milestone the contract commits to. Resource-load previews
    /// name this milestone (instead of guessing the latest one) so a planner
    /// sees the contractual impact of moving an overloaded assignment.
    #[serde(default)]
    pub contractual_milestone_id: Option<Uuid>,
    /// P01 — the source format the project was imported from, distinct from
    /// filename guessing. Stored so previews and exports report source kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_kind: Option<String>,
    /// P02 — unsupported source XML elements preserved verbatim. Empty for
    /// projects without such constructs; re-exported before `</Project>`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preserved_source_xml: Vec<PreservedXmlElement>,
}

/// #4274 — internal unit version for work resource capacity and assignment
/// units: percentage points where 100 = one full-time resource.
pub const RESOURCE_UNITS_PERCENT_VERSION: u8 = 2;
/// #4274 — legacy unversioned snapshots were already presented by the API and
/// UI as percentage points; convert them deterministically, never by magnitude.
pub const RESOURCE_UNITS_LEGACY_VERSION: u8 = 0;
/// #4274 — explicit ratio provenance (Microsoft Project XML: 1 = 100%).
pub const RESOURCE_UNITS_RATIO_VERSION: u8 = 1;
/// #4274 — material/cost quantities and rates are kept raw, not as capacity.
pub const RESOURCE_UNITS_RAW_VERSION: u8 = 3;

impl Default for ProjectSettings {
    fn default() -> Self {
        Self {
            working_days: vec![
                Weekday::Monday,
                Weekday::Tuesday,
                Weekday::Wednesday,
                Weekday::Thursday,
                Weekday::Friday,
            ],
            holidays: Vec::new(),
            hours_per_day: 8.0,
            default_task_duration_days: 1,
            auto_schedule: true,
            show_critical_path: true,
            currency: "USD".to_string(),
            source_calendar_uid: None,
            source_calendar_name: None,
            working_windows: Vec::new(),
            calendar_exceptions: Vec::new(),
            calendars: Vec::new(),
            project_start_datetime: None,
            project_finish_datetime: None,
            schedule_direction: ScheduleDirection::Forward,
            source_plan_id: None,
            source_plan_uid: None,
            resource_units_version: RESOURCE_UNITS_PERCENT_VERSION,
            import_key: None,
            applied_revision_keys: Vec::new(),
            contractual_milestone_id: None,
            source_kind: None,
            preserved_source_xml: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleDirection {
    Forward,
    Backward,
}

impl Default for ScheduleDirection {
    fn default() -> Self {
        Self::Forward
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkingWindow {
    pub weekday: Weekday,
    pub start_minute: u32,
    pub end_minute: u32,
}

/// #4277 — a date-specific calendar rule. `working = false` is a shutdown
/// (holiday); `working = true` opens a normally closed weekday or overrides
/// that date's working windows (for example an exceptional working Saturday).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CalendarException {
    pub date: NaiveDate,
    pub working: bool,
    #[serde(default)]
    pub windows: Vec<WorkingWindow>,
    #[serde(default)]
    pub name: Option<String>,
}

/// #4277 — one source calendar with its resolved working week, split/overnight
/// windows and exceptions. Stored beside the project calendar so task and
/// resource calendar references keep their rules and identity.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CalendarDefinition {
    pub uid: Option<i32>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub working_days: Vec<Weekday>,
    #[serde(default)]
    pub working_windows: Vec<WorkingWindow>,
    #[serde(default)]
    pub exceptions: Vec<CalendarException>,
    /// #4275 — source plan lineage, typed source UID and sibling order kept
    /// beside the legacy numeric calendar UID.
    #[serde(flatten)]
    pub source: SourceIdentity,
}

impl WorkingWindow {
    pub fn duration_minutes(&self) -> u32 {
        if self.end_minute > self.start_minute {
            self.end_minute - self.start_minute
        } else if self.end_minute == self.start_minute {
            0
        } else {
            self.end_minute + 1440 - self.start_minute
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskMode {
    Auto,
    Manual,
}

impl Default for TaskMode {
    fn default() -> Self {
        Self::Auto
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskConstraintType {
    AsSoonAsPossible,
    AsLateAsPossible,
    StartNoEarlierThan,
    StartNoLaterThan,
    FinishNoEarlierThan,
    FinishNoLaterThan,
    MustStartOn,
    MustFinishOn,
}

impl Default for TaskConstraintType {
    fn default() -> Self {
        Self::AsSoonAsPossible
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct SourceIdentity {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_plan_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_uid: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sibling_order: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TaskMeta {
    #[serde(flatten)]
    pub source: SourceIdentity,
    pub task_mode: Option<TaskMode>,
    pub constraint_type: Option<TaskConstraintType>,
    pub constraint_date: Option<NaiveDate>,
    pub deadline: Option<NaiveDate>,
    pub start_datetime: Option<chrono::NaiveDateTime>,
    pub end_datetime: Option<chrono::NaiveDateTime>,
    pub elapsed_duration: bool,
    /// #4277 — source task calendar UID when it differs from the project one.
    pub calendar_uid: Option<i32>,
    /// P04 — raw Duration text when the importer could not convert it, kept so
    /// export preserves the unsupported source value instead of discarding it.
    pub raw_source_duration: Option<String>,
    /// #4533 — explicit Tasks → Project activity links (history is appended).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timeclock_links: Vec<crate::timeclock_types::TimeclockSourceLink>,
    /// #4533 — durable per-allocation applied revisions for this activity.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timeclock_applied: Vec<crate::timeclock_types::TimeclockAppliedRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ResourceMeta {
    #[serde(flatten)]
    pub source: SourceIdentity,
    pub units_version: Option<u8>,
    /// #4277 — source resource calendar UID.
    pub calendar_uid: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AssignmentMeta {
    #[serde(flatten)]
    pub source: SourceIdentity,
    pub units_version: Option<u8>,
    /// #4274 — distinguish an explicit zero allocation from an assignment
    /// whose source carried no Units/Work information.
    pub units_present: Option<bool>,
    pub work_present: Option<bool>,
    pub start_datetime: Option<chrono::NaiveDateTime>,
    pub end_datetime: Option<chrono::NaiveDateTime>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectTask {
    pub id: Uuid,
    pub project_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub description: Option<String>,
    pub task_type: TaskType,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub duration_days: u32,
    /// #3726 — exact source duration in working minutes, kept beside the
    /// whole-day display value. `None` means "only `duration_days` is known"
    /// (every task created or edited in this app).
    #[serde(default)]
    pub duration_working_minutes: Option<u32>,
    pub percent_complete: u8,
    pub status: TaskStatus,
    pub priority: TaskPriority,
    pub assigned_to: Vec<Uuid>,
    pub dependencies: Vec<TaskDependency>,
    pub estimated_hours: Option<f32>,
    pub actual_hours: Option<f32>,
    pub cost: Option<f64>,
    pub notes: Option<String>,
    pub wbs: String,
    pub outline_level: u32,
    pub is_milestone: bool,
    pub is_summary: bool,
    pub is_critical: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// #4278 — actual execution and remaining-work fields kept separate from
    /// the planned/forecast dates above.
    #[serde(default)]
    pub actual_start: Option<NaiveDate>,
    #[serde(default)]
    pub actual_finish: Option<NaiveDate>,
    #[serde(default)]
    pub remaining_duration_days: Option<u32>,
    #[serde(default)]
    pub remaining_work_hours: Option<f32>,
    #[serde(default)]
    pub physical_percent_complete: Option<u8>,
    #[serde(default)]
    pub percent_work_complete: Option<u8>,
    #[serde(default)]
    pub actual_work: Vec<DailyActualWork>,
    #[serde(default)]
    pub fixed_cost: Option<f64>,
    #[serde(default)]
    pub is_manual: Option<bool>,
    #[serde(flatten)]
    pub meta: TaskMeta,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct DailyActualWork {
    pub date: NaiveDate,
    pub hours: f32,
    /// #4533 — when present this entry belongs to a Timeclock source
    /// allocation and is replaced by a newer revision instead of being counted
    /// again. Manual/imported entries leave these fields absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_allocation_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_task_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_revision: Option<u64>,
}

impl DailyActualWork {
    pub fn manual(date: NaiveDate, hours: f32) -> Self {
        Self {
            date,
            hours,
            source_allocation_id: None,
            source_task_id: None,
            source_revision: None,
        }
    }

    pub fn from_timeclock(
        date: NaiveDate,
        hours: f32,
        allocation_id: Uuid,
        source_task_id: Uuid,
        source_revision: u64,
    ) -> Self {
        Self {
            date,
            hours,
            source_allocation_id: Some(allocation_id),
            source_task_id: Some(source_task_id),
            source_revision: Some(source_revision),
        }
    }

    pub fn is_timeclock_source(&self) -> bool {
        self.source_allocation_id.is_some()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimePhasedValue {
    pub date: NaiveDate,
    #[serde(default)]
    pub planned_work_hours: f32,
    #[serde(default)]
    pub actual_work_hours: f32,
    #[serde(default)]
    pub planned_cost: f64,
    #[serde(default)]
    pub earned_cost: f64,
    #[serde(default)]
    pub actual_cost: f64,
}

/// #4278 — approval record for a baseline revision. Only a dated, explicit
/// approval can create or replace a slot; rescheduling never touches it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaselineApproval {
    pub approved: bool,
    pub approved_by: String,
    pub approver_id: Option<Uuid>,
    pub approved_at: DateTime<Utc>,
    pub effective_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaselineTask {
    pub task_id: Uuid,
    pub name: String,
    pub wbs: String,
    pub outline_level: u32,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub duration_days: u32,
    pub duration_working_minutes: Option<u32>,
    pub work_hours: f32,
    pub actual_hours: f32,
    pub cost: f64,
    pub percent_complete: u8,
    pub is_summary: bool,
    pub is_milestone: bool,
    pub time_phased: Vec<TimePhasedValue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaselineAssignment {
    pub assignment_id: Uuid,
    pub task_id: Uuid,
    pub resource_id: Uuid,
    pub resource_name: String,
    pub units: f32,
    pub work_hours: f32,
    pub cost: f64,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub standard_rate: Option<f64>,
    pub overtime_rate: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaselineRevision {
    pub id: Uuid,
    pub revision: u32,
    pub author: String,
    pub reason: String,
    pub approval: BaselineApproval,
    pub captured_at: DateTime<Utc>,
    pub project_start: NaiveDate,
    pub project_finish: Option<NaiveDate>,
    pub currency: String,
    pub tasks: Vec<BaselineTask>,
    pub assignments: Vec<BaselineAssignment>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProjectBaselineSlot {
    pub slot: u8,
    pub name: String,
    pub revisions: Vec<BaselineRevision>,
}

impl ProjectBaselineSlot {
    pub fn latest(&self) -> Option<&BaselineRevision> {
        self.revisions.iter().max_by_key(|revision| revision.revision)
    }

    pub fn previous(&self) -> Option<&BaselineRevision> {
        let latest = self.latest()?;
        self.revisions
            .iter()
            .filter(|revision| revision.revision < latest.revision)
            .max_by_key(|revision| revision.revision)
    }
}

/// MS Project slot naming: slot 0 is `Baseline`, 1–10 are `Baseline1`–`Baseline10`.
pub fn baseline_slot_name(slot: u8) -> String {
    match slot {
        0 => "Baseline".to_string(),
        n => format!("Baseline{}", n.min(10)),
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskType {
    Task,
    Milestone,
    Summary,
    Form,
    Site,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    NotStarted,
    InProgress,
    Completed,
    OnHold,
    Cancelled,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskPriority {
    Low,
    Normal,
    High,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskDependency {
    pub predecessor_id: Uuid,
    pub dependency_type: DependencyType,
    pub lag_days: i32,
    /// #3726 — exact source lag in working-time tenths of a minute (the unit
    /// of MS Project `LinkLag`). `None` means the whole-day `lag_days` is the
    /// only known value and the exporter converts it with the project calendar.
    #[serde(default)]
    pub lag_working_ticks: Option<i32>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DependencyType {
    FinishToStart,
    StartToStart,
    FinishToFinish,
    StartToFinish,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Resource {
    pub id: Uuid,
    pub project_id: Uuid,
    pub user_id: Option<Uuid>,
    pub name: String,
    pub resource_type: ResourceType,
    pub email: Option<String>,
    pub max_units: f32,
    pub standard_rate: Option<f64>,
    pub overtime_rate: Option<f64>,
    pub cost_per_use: Option<f64>,
    pub calendar_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    #[serde(flatten)]
    pub meta: ResourceMeta,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ResourceType {
    Work,
    Material,
    Cost,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceAssignment {
    pub id: Uuid,
    pub task_id: Uuid,
    pub resource_id: Uuid,
    pub units: f32,
    pub work_hours: f32,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub cost: f64,
    #[serde(flatten)]
    pub meta: AssignmentMeta,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GanttChartData {
    pub project: Project,
    pub tasks: Vec<GanttTask>,
    pub milestones: Vec<GanttMilestone>,
    pub critical_path: Vec<Uuid>,
    pub date_range: DateRange,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GanttTask {
    pub id: Uuid,
    pub name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub percent_complete: u8,
    pub is_critical: bool,
    pub is_summary: bool,
    pub outline_level: u32,
    pub dependencies: Vec<Uuid>,
    pub assigned_resources: Vec<String>,
    pub bar_color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GanttMilestone {
    pub id: Uuid,
    pub name: String,
    pub date: NaiveDate,
    pub is_completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DateRange {
    pub start: NaiveDate,
    pub end: NaiveDate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineView {
    pub project_id: Uuid,
    pub project_name: String,
    pub items: Vec<TimelineItem>,
    pub date_range: DateRange,
    /// Additive portable Gantt geometry computed from the calendar-aware CPM.
    /// Omitted when legacy fields are sufficient or geometry cannot be built.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gantt_geometry: Option<crate::gantt_adapter::TimelineGanttGeometry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineItem {
    pub id: Uuid,
    pub name: String,
    pub item_type: TimelineItemType,
    pub start_date: NaiveDate,
    pub end_date: Option<NaiveDate>,
    pub percent_complete: u8,
    pub color: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TimelineItemType {
    Task,
    Milestone,
    Phase,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CriticalPathAnalysis {
    pub project_id: Uuid,
    pub critical_path_tasks: Vec<Uuid>,
    /// #3745 — elapsed project span in civil days (first early start through
    /// last early finish, inclusive), not the sum of critical task durations.
    pub total_duration_days: u32,
    pub float_analysis: Vec<TaskFloat>,
    pub calculated_at: DateTime<Utc>,
    /// #4276 — infeasible constraints, negative slack and cycles with the
    /// conflicting task/source. Omitted when empty to keep legacy fixtures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<ScheduleConflict>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blockers: Vec<TaskBlocker>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleConflict {
    pub task_id: Uuid,
    pub task_name: String,
    pub code: String,
    pub message: String,
    pub required_date: Option<NaiveDate>,
    pub limit_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskBlocker {
    pub task_id: Uuid,
    pub predecessor_id: Uuid,
    pub dependency_type: DependencyType,
    /// `upcoming`, `satisfied` or `blocking`.
    pub state: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskFloat {
    pub task_id: Uuid,
    pub task_name: String,
    pub early_start: NaiveDate,
    pub early_finish: NaiveDate,
    pub late_start: NaiveDate,
    pub late_finish: NaiveDate,
    pub total_float_days: i32,
    pub free_float_days: i32,
    pub is_critical: bool,
}

// Request types

#[derive(Debug, Deserialize)]
pub struct CreateProjectRequest {
    pub name: String,
    pub description: Option<String>,
    pub start_date: NaiveDate,
    pub end_date: Option<NaiveDate>,
}

/// Partial update for a project (issue #873). `None` leaves a field unchanged;
/// for nullable fields, `Some(None)` clears the value.
#[derive(Debug, Deserialize)]
pub struct UpdateProjectRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub description: Option<Option<String>>,
    #[serde(default)]
    pub start_date: Option<NaiveDate>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub end_date: Option<Option<NaiveDate>>,
    #[serde(default)]
    pub status: Option<ProjectStatus>,
    /// #4276 — switch the project between start-driven and finish-driven
    /// scheduling without replacing the rest of the settings.
    #[serde(default)]
    pub schedule_direction: Option<ScheduleDirection>,
    /// #4272 — set or clear the milestone the contract commits to.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub contractual_milestone_id: Option<Option<Uuid>>,
    #[serde(default)]
    pub base_revision: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateProjectStatusRequest {
    pub status: ProjectStatus,
    /// #4273 — optional base revision; stale status changes are rejected.
    #[serde(default)]
    pub base_revision: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTaskRequest {
    pub name: String,
    pub description: Option<String>,
    pub task_type: Option<TaskType>,
    pub start_date: NaiveDate,
    /// #3745 — inclusive day count: Jan 5 through Jan 7 is `3`.
    pub duration_days: u32,
    pub parent_id: Option<Uuid>,
    pub priority: Option<TaskPriority>,
    pub is_milestone: Option<bool>,
    #[serde(default)]
    pub task_mode: Option<TaskMode>,
    #[serde(default)]
    pub constraint_type: Option<TaskConstraintType>,
    #[serde(default)]
    pub constraint_date: Option<NaiveDate>,
    #[serde(default)]
    pub deadline: Option<NaiveDate>,
    #[serde(default)]
    pub duration_working_minutes: Option<u32>,
    #[serde(default)]
    pub start_datetime: Option<chrono::NaiveDateTime>,
    #[serde(default)]
    pub end_datetime: Option<chrono::NaiveDateTime>,
    #[serde(default)]
    pub elapsed_duration: Option<bool>,
    /// #4277 — optional source/task calendar UID; defaults to the project one.
    #[serde(default)]
    pub calendar_uid: Option<i32>,
    #[serde(default)]
    pub wbs: Option<String>,
    #[serde(default)]
    pub outline_level: Option<u32>,
    /// #4273 — optional base revision; a stale insert is rejected.
    #[serde(default)]
    pub base_revision: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateProgressRequest {
    pub percent_complete: u8,
    /// #4273 — optional base revision; a stale progress edit is rejected.
    #[serde(default)]
    pub base_revision: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct AddDependencyRequest {
    pub predecessor_id: Uuid,
    pub dependency_type: DependencyType,
    pub lag_days: Option<i32>,
    /// #4281 — exact working-time lag from predecessor expressions such as
    /// `7FS+2d` or `12SS-4h` (tenths of a minute, the MS Project unit).
    #[serde(default)]
    pub lag_working_ticks: Option<i32>,
    /// #4273 — optional base revision; a stale dependency edit is rejected.
    #[serde(default)]
    pub base_revision: Option<u64>,
}

/// Partial task update (issue #872). `None` leaves a field unchanged; for
/// nullable fields, `Some(None)` clears the value.
#[derive(Debug, Deserialize)]
pub struct UpdateTaskRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub description: Option<Option<String>>,
    #[serde(default)]
    pub task_type: Option<TaskType>,
    #[serde(default)]
    pub start_date: Option<NaiveDate>,
    #[serde(default)]
    pub end_date: Option<NaiveDate>,
    #[serde(default)]
    pub duration_days: Option<u32>,
    #[serde(default)]
    pub status: Option<TaskStatus>,
    #[serde(default)]
    pub priority: Option<TaskPriority>,
    #[serde(default)]
    pub assigned_to: Option<Vec<Uuid>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub estimated_hours: Option<Option<f32>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub actual_hours: Option<Option<f32>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub cost: Option<Option<f64>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub notes: Option<Option<String>>,
    #[serde(default)]
    pub is_milestone: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub parent_id: Option<Option<Uuid>>,
    #[serde(default)]
    pub wbs: Option<String>,
    #[serde(default)]
    pub outline_level: Option<u32>,
    #[serde(default)]
    pub is_summary: Option<bool>,
    /// #4281 — task-sheet progress edits use the same project-scoped durable
    /// update as the rest of the sheet so base_revision conflicts are kept.
    #[serde(default)]
    pub percent_complete: Option<u8>,
    #[serde(default)]
    pub task_mode: Option<TaskMode>,
    #[serde(default)]
    pub constraint_type: Option<TaskConstraintType>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub constraint_date: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub deadline: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub duration_working_minutes: Option<Option<u32>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub start_datetime: Option<Option<chrono::NaiveDateTime>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub end_datetime: Option<Option<chrono::NaiveDateTime>>,
    #[serde(default)]
    pub elapsed_duration: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub calendar_uid: Option<Option<i32>>,
    /// #4273 — optional base revision; stale edits are rejected with 409.
    #[serde(default)]
    pub base_revision: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct RemoveDependencyRequest {
    pub predecessor_id: Uuid,
    /// #4273 — optional base revision; a stale removal is rejected.
    #[serde(default)]
    pub base_revision: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateResourceRequest {
    pub name: String,
    #[serde(default)]
    pub resource_type: Option<ResourceType>,
    #[serde(default)]
    pub user_id: Option<Uuid>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub max_units: Option<f32>,
    #[serde(default)]
    pub standard_rate: Option<f64>,
    #[serde(default)]
    pub overtime_rate: Option<f64>,
    #[serde(default)]
    pub cost_per_use: Option<f64>,
    /// #4273 — optional base revision; a stale resource insert is rejected.
    #[serde(default)]
    pub base_revision: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateResourceRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub resource_type: Option<ResourceType>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub email: Option<Option<String>>,
    #[serde(default)]
    pub max_units: Option<f32>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub standard_rate: Option<Option<f64>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub overtime_rate: Option<Option<f64>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub cost_per_use: Option<Option<f64>>,
    #[serde(default)]
    pub base_revision: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct AssignResourceRequest {
    pub resource_id: Uuid,
    pub units: f32,
    pub work_hours: f32,
    /// #4273 — optional base revision; a stale assignment is rejected.
    #[serde(default)]
    pub base_revision: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct RemoveAssignmentRequest {
    pub assignment_id: Uuid,
    #[serde(default)]
    pub base_revision: Option<u64>,
}

/// #4272 — viewer-scoped bulk assignment read with revision, coverage and
/// stable cursor pagination. Avoids one request per task and includes rows
/// even when the task's `assigned_to` display field is empty.
#[derive(Debug, Deserialize)]
pub struct AssignmentPageQuery {
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssignmentCoverage {
    pub complete: bool,
    pub project_id: Uuid,
    pub task_count: usize,
    pub assignment_count: usize,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectAssignmentsResponse {
    pub project_id: Uuid,
    pub revision: String,
    pub complete: bool,
    pub coverage: AssignmentCoverage,
    pub assignments: Vec<ResourceAssignment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// #4278 — create a new approved revision in a baseline slot. Replacing an
/// existing slot appends a revision instead of destroying the previous one.
#[derive(Debug, Deserialize)]
pub struct CreateBaselineRequest {
    #[serde(default)]
    pub slot: u8,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    pub reason: String,
    #[serde(default)]
    pub approved_by: Option<String>,
    #[serde(default)]
    pub approved: bool,
    #[serde(default)]
    pub effective_at: Option<DateTime<Utc>>,
    /// #4273 — optional base revision; a stale baseline approval is rejected.
    #[serde(default)]
    pub base_revision: Option<u64>,
}

/// #4278 — status-date actuals and remaining work for one task. `None` leaves
/// a field unchanged; nullable fields use `Some(None)` to clear.
#[derive(Debug, Deserialize)]
pub struct UpdateTaskTrackingRequest {
    #[serde(default)]
    pub status_date: Option<NaiveDate>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub actual_start: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub actual_finish: Option<Option<NaiveDate>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub remaining_duration_days: Option<Option<u32>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub remaining_work_hours: Option<Option<f32>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub physical_percent_complete: Option<Option<u8>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub percent_work_complete: Option<Option<u8>>,
    #[serde(default)]
    pub percent_complete: Option<u8>,
    #[serde(default)]
    pub actual_work: Option<Vec<DailyActualWork>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub fixed_cost: Option<Option<f64>>,
    /// #4273 — optional base revision; a stale actuals edit is rejected.
    #[serde(default)]
    pub base_revision: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct SetStatusDateRequest {
    pub status_date: Option<NaiveDate>,
    /// #4273 — optional base revision; a stale status-date edit is rejected.
    #[serde(default)]
    pub base_revision: Option<u64>,
}

/// #4273 — DELETE routes carry the last acknowledged project revision in the
/// query string so a stale deletion is rejected with a conflict comparison.
#[derive(Debug, Deserialize, Default)]
pub struct DeleteRevisionQuery {
    #[serde(default)]
    pub base_revision: Option<u64>,
}

#[derive(Debug, Deserialize)]
pub struct RescheduleRemainingRequest {
    #[serde(default)]
    pub status_date: Option<NaiveDate>,
    #[serde(default)]
    pub move_remaining_to: Option<NaiveDate>,
    /// #4273 — optional base revision; a stale reschedule is rejected.
    #[serde(default)]
    pub base_revision: Option<u64>,
}
