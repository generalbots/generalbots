//! Export a project (with tasks, resources, assignments) to MS Project XML,
//! CSV, or JSON. The XML shape mirrors [`crate::import`]'s parser so an
//! exported file round-trips through import.

use std::collections::{HashMap, HashSet};
use chrono::NaiveDate;
use uuid::Uuid;

use crate::resource_units::*;
use crate::types::*;

pub mod mpp;
pub mod mpp_compat;
pub mod mpp_host;
pub mod mpp_writer;
pub(crate) mod mpp_writer_custom;
pub mod mpp_roundtrip;
pub use mpp::*;
pub use mpp_host::*;
pub use mpp_roundtrip::*;

/// P06 — export-boundary refusal. An unknown resource unit scaling version
/// must never be silently converted as if it were percentage points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportError {
    ResourceUnits {
        entity: String,
        source_uid: Option<i64>,
        name: Option<String>,
        error: ResourceUnitsError,
    },
}

impl ExportError {
    fn resource_units(
        entity: &str,
        source_uid: Option<i64>,
        name: Option<&str>,
        error: ResourceUnitsError,
    ) -> Self {
        Self::ResourceUnits {
            entity: entity.to_string(),
            source_uid,
            name: name.map(str::to_string),
            error,
        }
    }

    /// Stable API error code shared with the revision write guard.
    pub fn code(&self) -> &'static str {
        match self {
            Self::ResourceUnits { .. } => "resource_units_unknown",
        }
    }

    pub fn entity(&self) -> &str {
        match self {
            Self::ResourceUnits { entity, .. } => entity,
        }
    }

    pub fn source_uid(&self) -> Option<i64> {
        match self {
            Self::ResourceUnits { source_uid, .. } => *source_uid,
        }
    }

    pub fn name(&self) -> Option<&str> {
        match self {
            Self::ResourceUnits { name, .. } => name.as_deref(),
        }
    }

    pub fn units_error(&self) -> &ResourceUnitsError {
        match self {
            Self::ResourceUnits { error, .. } => error,
        }
    }
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ResourceUnits {
                entity,
                source_uid,
                name,
                error,
            } => {
                write!(formatter, "{entity}")?;
                if let Some(name) = name {
                    write!(formatter, " '{name}'")?;
                }
                if let Some(uid) = source_uid {
                    write!(formatter, " (source UID {uid})")?;
                }
                write!(formatter, ": {error}")
            }
        }
    }
}

impl std::error::Error for ExportError {}

fn validate_export_units(
    project: &Project,
    resources: &[Resource],
    assignments: &[ResourceAssignment],
) -> Result<(), ExportError> {
    let project_version = project.settings.resource_units_version;
    validate_units_version(None, project_version).map_err(|error| {
        ExportError::resource_units(
            "project",
            project.settings.source_plan_uid,
            Some(&project.name),
            error,
        )
    })?;
    for resource in resources {
        validate_units_version(resource.meta.units_version, project_version).map_err(|error| {
            ExportError::resource_units(
                "resource",
                resource.meta.source.source_uid,
                Some(&resource.name),
                error,
            )
        })?;
    }
    for assignment in assignments {
        validate_units_version(assignment.meta.units_version, project_version).map_err(|error| {
            ExportError::resource_units(
                "assignment",
                assignment.meta.source.source_uid,
                None,
                error,
            )
        })?;
    }
    Ok(())
}

/// Map a task dependency type to the MS Project `PredecessorLink` `Type`
/// integer. See the reverse mapping in [`crate::import`]: 0=FF, 1=FS, 2=SF,
/// 3=SS.
fn dependency_type_code(dep: DependencyType) -> i32 {
    match dep {
        DependencyType::FinishToFinish => 0,
        DependencyType::FinishToStart => 1,
        DependencyType::StartToFinish => 2,
        DependencyType::StartToStart => 3,
    }
}

/// #4276 — Microsoft Project `ConstraintType` codes. Reverse mapping lives in
/// `import/import_ms_project_xml.rs`; 0=ASAP, 1=ALAP, 2=MSO, 3=MFO, 4=SNET,
/// 5=SNLT, 6=FNET, 7=FNLT.
fn constraint_type_code(constraint: TaskConstraintType) -> i32 {
    match constraint {
        TaskConstraintType::AsSoonAsPossible => 0,
        TaskConstraintType::AsLateAsPossible => 1,
        TaskConstraintType::MustStartOn => 2,
        TaskConstraintType::MustFinishOn => 3,
        TaskConstraintType::StartNoEarlierThan => 4,
        TaskConstraintType::StartNoLaterThan => 5,
        TaskConstraintType::FinishNoEarlierThan => 6,
        TaskConstraintType::FinishNoLaterThan => 7,
    }
}

fn task_is_manual(task: &ProjectTask) -> bool {
    task.meta.task_mode == Some(TaskMode::Manual)
        || (task.meta.task_mode.is_none() && task.is_manual == Some(true))
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// `chrono::NaiveDate` as an MS Project `Start`/`Finish` string
/// (`YYYY-MM-DDT00:00:00`), which [`crate::import::parse_ms_date`] accepts.
fn ms_date(d: NaiveDate) -> String {
    format!("{}T00:00:00", d.format("%Y-%m-%d"))
}

/// #4277 — exact local timestamp for task, project and assignment boundaries.
fn ms_datetime(value: chrono::NaiveDateTime) -> String {
    value.format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn midnight(date: NaiveDate) -> chrono::NaiveDateTime {
    date.and_hms_opt(0, 0, 0).unwrap_or_else(|| {
        NaiveDate::from_ymd_opt(1970, 1, 1)
            .unwrap_or(date)
            .and_hms_opt(0, 0, 0)
            .unwrap_or_default()
    })
}

fn timestamp_or_midnight(
    date: NaiveDate,
    value: Option<chrono::NaiveDateTime>,
) -> chrono::NaiveDateTime {
    value.filter(|at| at.date() == date).unwrap_or_else(|| midnight(date))
}

fn clock_text(minute: u32) -> String {
    format!("{:02}:{:02}:00", (minute / 60) % 24, minute % 60)
}

/// Exact working minutes as an MS Project duration. #3726 — a four-hour task
/// must export as `PT4H`, not the eight hours its whole-day display implies.
fn ms_duration_minutes(minutes: u32) -> String {
    let hours = minutes / 60;
    let rest = minutes % 60;
    if rest == 0 {
        format!("PT{hours}H")
    } else {
        format!("PT{hours}H{rest}M")
    }
}

fn ms_duration_days(days: u32, hours_per_day: f32) -> String {
    let minutes = f64::from(days) * f64::from(hours_per_day.max(0.1)) * 60.0;
    ms_duration_minutes(minutes.round().clamp(0.0, u32::MAX as f64) as u32)
}

fn ms_hours(hours: f32) -> String {
    let minutes = (f64::from(hours.max(0.0)) * 60.0).round();
    ms_duration_minutes(minutes.clamp(0.0, u32::MAX as f64) as u32)
}

/// Working-time tenths of a minute for a dependency. Imported edges carry the
/// exact source value; edges created in this app convert whole days with the
/// project calendar instead of a hard-coded eight-hour day.
fn link_lag_ticks(dep: &TaskDependency, hours_per_day: f32) -> i64 {
    if let Some(ticks) = dep.lag_working_ticks {
        return i64::from(ticks);
    }
    let ticks = f64::from(dep.lag_days) * f64::from(hours_per_day.max(0.1)) * 600.0;
    ticks.round().clamp(i64::MIN as f64, i64::MAX as f64) as i64
}

/// #4275 — compare dotted WBS segments numerically, keeping coded WBS
/// separate from row position so 1.2 precedes 1.10 in exports.
fn compare_wbs_codes(left: &str, right: &str) -> std::cmp::Ordering {
    let mut left_parts = left.split('.');
    let mut right_parts = right.split('.');
    loop {
        match (left_parts.next(), right_parts.next()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(left_part), Some(right_part)) => {
                let order = match (left_part.parse::<u64>(), right_part.parse::<u64>()) {
                    (Ok(left_number), Ok(right_number)) => left_number
                        .cmp(&right_number)
                        .then_with(|| left_part.cmp(right_part)),
                    (Ok(_), Err(_)) => std::cmp::Ordering::Less,
                    (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
                    (Err(_), Err(_)) => left_part.cmp(right_part),
                };
                if order != std::cmp::Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

/// #4275 — emit tasks in explicit parent/sibling preorder, falling back to
/// numeric WBS and original position. This keeps hierarchy and sibling order
/// stable across repeated exports even when coded WBS labels are custom.
fn ordered_tasks_for_export(tasks: &[ProjectTask]) -> Vec<&ProjectTask> {
    let ids: HashSet<Uuid> = tasks.iter().map(|task| task.id).collect();
    let mut children: HashMap<Option<Uuid>, Vec<(usize, &ProjectTask)>> = HashMap::new();
    for (index, task) in tasks.iter().enumerate() {
        let parent = task
            .parent_id
            .filter(|parent| *parent != task.id && ids.contains(parent));
        children.entry(parent).or_default().push((index, task));
    }
    for siblings in children.values_mut() {
        siblings.sort_by(|(left_index, left), (right_index, right)| {
            left.meta
                .source
                .sibling_order
                .unwrap_or(u32::MAX)
                .cmp(&right.meta.source.sibling_order.unwrap_or(u32::MAX))
                .then_with(|| compare_wbs_codes(left.wbs.as_str(), right.wbs.as_str()))
                .then_with(|| left_index.cmp(right_index))
        });
    }
    let mut ordered: Vec<&ProjectTask> = Vec::with_capacity(tasks.len());
    let mut stack: Vec<(usize, &ProjectTask)> = children
        .get(&None)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .rev()
        .collect();
    let mut visited: HashSet<Uuid> = HashSet::new();
    while let Some((_, task)) = stack.pop() {
        if !visited.insert(task.id) {
            continue;
        }
        ordered.push(task);
        if let Some(kids) = children.get(&Some(task.id)) {
            for kid in kids.iter().rev() {
                stack.push(*kid);
            }
        }
    }
    if ordered.len() < tasks.len() {
        for task in tasks {
            if visited.insert(task.id) {
                ordered.push(task);
            }
        }
    }
    ordered
}

/// #4275 — preserve a typed source UID when it is positive and unique,
/// assigning fresh positive UIDs only to rows that have none.
fn build_source_uid_map<T, I, U>(items: &[T], id_of: I, source_uid_of: U) -> HashMap<Uuid, i32>
where
    I: Fn(&T) -> Uuid,
    U: Fn(&T) -> Option<i64>,
{
    let mut used: HashSet<i32> = HashSet::new();
    let mut map: HashMap<Uuid, i32> = HashMap::new();
    let mut pending: Vec<Uuid> = Vec::new();
    for item in items {
        let id = id_of(item);
        if let Some(uid) = source_uid_of(item) {
            if uid > 0 && uid <= i64::from(i32::MAX) {
                let typed = uid as i32;
                if used.insert(typed) {
                    map.insert(id, typed);
                    continue;
                }
            }
        }
        pending.push(id);
    }
    let mut next = 1_i32;
    for id in pending {
        while used.contains(&next) {
            next = next.saturating_add(1);
        }
        used.insert(next);
        map.insert(id, next);
        next = next.saturating_add(1);
    }
    map
}

/// P08 — one filename rule shared by the export handler and import preview so
/// the displayed output filename is exactly the server download name.
pub fn sanitize_filename(name: &str) -> String {
    if name.trim().is_empty() {
        return "project".to_string();
    }
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "project".to_string()
    } else {
        cleaned
    }
}

pub fn export_filename(project_name: &str, extension: &str) -> String {
    format!(
        "{}.{}",
        sanitize_filename(project_name),
        extension.trim_start_matches('.')
    )
}

/// P06 — checked spelling used by export callers that must surface a refusal
/// instead of producing a guessed XML document.
pub fn export_ms_project_xml_checked(
    project: &Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    assignments: &[ResourceAssignment],
) -> Result<String, ExportError> {
    export_ms_project_xml(project, tasks, resources, assignments)
}

/// Build an MS Project XML document from the project snapshot. P06 — an
/// unknown resource unit scaling version is refused before any `<MaxUnits>`
/// or `<Units>` ratio is derived.
pub fn export_ms_project_xml(
    project: &Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    assignments: &[ResourceAssignment],
) -> Result<String, ExportError> {
    validate_export_units(project, resources, assignments)?;
    let hours_per_day = project.settings.hours_per_day.max(0.1);
    let mut out = String::with_capacity(4096);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n");
    out.push_str("<Project xmlns=\"http://schemas.microsoft.com/project\">\n");

    out.push_str(&format!("<Name>{}</Name>\n", escape_xml(&project.name)));
    if let Some(plan_id) = &project.settings.source_plan_id {
        out.push_str(&format!(
            "<SourcePlanId>{}</SourcePlanId>\n",
            escape_xml(plan_id)
        ));
    }
    if let Some(plan_uid) = project.settings.source_plan_uid {
        out.push_str(&format!("<SourcePlanUID>{plan_uid}</SourcePlanUID>\n"));
    }
    if let Some(desc) = &project.description {
        out.push_str(&format!("<Notes>{}</Notes>\n", escape_xml(desc)));
    }
    let project_start = timestamp_or_midnight(
        project.start_date,
        project.settings.project_start_datetime,
    );
    out.push_str(&format!(
        "<StartDate>{}</StartDate>\n",
        ms_datetime(project_start)
    ));
    if let Some(end) = project.end_date {
        let project_finish = timestamp_or_midnight(
            end,
            project.settings.project_finish_datetime,
        );
        out.push_str(&format!(
            "<FinishDate>{}</FinishDate>\n",
            ms_datetime(project_finish)
        ));
    }
    if let Some(status) = project.status_date {
        out.push_str(&format!("<StatusDate>{}</StatusDate>\n", ms_date(status)));
    }
    out.push_str(&format!(
        "<ScheduleFromStart>{}</ScheduleFromStart>\n",
        if project.settings.schedule_direction == ScheduleDirection::Backward {
            0
        } else {
            1
        }
    ));
    // #4275 — keep each row's source UID; only rows without one (or with a
    // duplicate/non-positive UID) receive a fresh 1-based UID. Built before
    // baseline blocks so baseline task/resource references use the same IDs.
    let task_uid: HashMap<Uuid, i32> = build_source_uid_map(
        tasks,
        |task| task.id,
        |task| task.meta.source.source_uid,
    );
    let resource_uid: HashMap<Uuid, i32> = build_source_uid_map(
        resources,
        |resource| resource.id,
        |resource| resource.meta.source.source_uid,
    );
    let assignment_uid: HashMap<Uuid, i32> = build_source_uid_map(
        assignments,
        |assignment| assignment.id,
        |assignment| assignment.meta.source.source_uid,
    );

    if !project.baselines.is_empty() {
        out.push_str("<BaselineSlots>\n");
        for slot in &project.baselines {
            out.push_str("<BaselineSlot>\n");
            out.push_str(&format!("<Number>{}</Number>\n", slot.slot));
            out.push_str(&format!("<Name>{}</Name>\n", escape_xml(&slot.name)));
            for revision in &slot.revisions {
                out.push_str("<Revision>\n");
                out.push_str(&format!("<Number>{}</Number>\n", revision.revision));
                out.push_str(&format!("<Author>{}</Author>\n", escape_xml(&revision.author)));
                out.push_str(&format!("<Reason>{}</Reason>\n", escape_xml(&revision.reason)));
                out.push_str(&format!(
                    "<ApprovedBy>{}</ApprovedBy>\n",
                    escape_xml(&revision.approval.approved_by)
                ));
                if let Some(approver_id) = revision.approval.approver_id {
                    out.push_str(&format!("<ApproverId>{approver_id}</ApproverId>\n"));
                }
                out.push_str(&format!(
                    "<ApprovedAt>{}</ApprovedAt>\n",
                    revision.approval.approved_at.to_rfc3339()
                ));
                out.push_str(&format!(
                    "<EffectiveAt>{}</EffectiveAt>\n",
                    revision.approval.effective_at.to_rfc3339()
                ));
                out.push_str(&format!(
                    "<CapturedAt>{}</CapturedAt>\n",
                    revision.captured_at.to_rfc3339()
                ));
                out.push_str(&format!(
                    "<ProjectStart>{}</ProjectStart>\n",
                    ms_date(revision.project_start)
                ));
                if let Some(finish) = revision.project_finish {
                    out.push_str(&format!(
                        "<ProjectFinish>{}</ProjectFinish>\n",
                        ms_date(finish)
                    ));
                }
                out.push_str(&format!(
                    "<Currency>{}</Currency>\n",
                    escape_xml(&revision.currency)
                ));
                for task in &revision.tasks {
                    out.push_str("<BaselineTask>\n");
                    out.push_str(&format!(
                        "<TaskUID>{}</TaskUID>\n",
                        task_uid.get(&task.task_id).copied().unwrap_or(0)
                    ));
                    out.push_str(&format!("<UID>{}</UID>\n", task.task_id));
                    out.push_str(&format!("<Name>{}</Name>\n", escape_xml(&task.name)));
                    out.push_str(&format!("<WBS>{}</WBS>\n", escape_xml(&task.wbs)));
                    out.push_str(&format!(
                        "<OutlineLevel>{}</OutlineLevel>\n",
                        task.outline_level
                    ));
                    out.push_str(&format!("<Start>{}</Start>\n", ms_date(task.start_date)));
                    out.push_str(&format!("<Finish>{}</Finish>\n", ms_date(task.end_date)));
                    out.push_str(&format!(
                        "<Duration>{}</Duration>\n",
                        match task.duration_working_minutes {
                            Some(minutes) => ms_duration_minutes(minutes),
                            None => ms_duration_days(task.duration_days, hours_per_day),
                        }
                    ));
                    out.push_str(&format!("<Work>{}</Work>\n", ms_hours(task.work_hours)));
                    out.push_str(&format!(
                        "<ActualWork>{}</ActualWork>\n",
                        ms_hours(task.actual_hours)
                    ));
                    out.push_str(&format!("<Cost>{}</Cost>\n", task.cost));
                    out.push_str(&format!(
                        "<PercentComplete>{}</PercentComplete>\n",
                        task.percent_complete
                    ));
                    if task.is_summary {
                        out.push_str("<Summary>1</Summary>\n");
                    }
                    if task.is_milestone {
                        out.push_str("<Milestone>1</Milestone>\n");
                    }
                    for value in &task.time_phased {
                        out.push_str("<BaselineTimephasedData>\n");
                        out.push_str(&format!("<Date>{}</Date>\n", ms_date(value.date)));
                        out.push_str(&format!(
                            "<PlannedWork>{}</PlannedWork>\n",
                            ms_hours(value.planned_work_hours)
                        ));
                        out.push_str(&format!(
                            "<ActualWork>{}</ActualWork>\n",
                            ms_hours(value.actual_work_hours)
                        ));
                        out.push_str(&format!(
                            "<PlannedCost>{}</PlannedCost>\n",
                            value.planned_cost
                        ));
                        out.push_str(&format!(
                            "<ActualCost>{}</ActualCost>\n",
                            value.actual_cost
                        ));
                        out.push_str("</BaselineTimephasedData>\n");
                    }
                    out.push_str("</BaselineTask>\n");
                }
                for assignment in &revision.assignments {
                    out.push_str("<BaselineAssignment>\n");
                    out.push_str(&format!(
                        "<TaskUID>{}</TaskUID>\n",
                        task_uid.get(&assignment.task_id).copied().unwrap_or(0)
                    ));
                    out.push_str(&format!(
                        "<ResourceUID>{}</ResourceUID>\n",
                        resource_uid
                            .get(&assignment.resource_id)
                            .copied()
                            .unwrap_or(0)
                    ));
                    out.push_str(&format!(
                        "<ResourceName>{}</ResourceName>\n",
                        escape_xml(&assignment.resource_name)
                    ));
                    let baseline_resource_type = resources
                        .iter()
                        .find(|resource| resource.id == assignment.resource_id)
                        .map(|resource| resource.resource_type)
                        .unwrap_or(ResourceType::Work);
                    let baseline_units = baseline_assignment_xml_units(
                        assignment.units,
                        baseline_resource_type,
                        &project.settings,
                    )
                    .map_err(|error| {
                        ExportError::resource_units(
                            "baseline_assignment",
                            None,
                            Some(&assignment.resource_name),
                            error,
                        )
                    })?;
                    out.push_str(&format!(
                        "<Units>{}</Units>\n",
                        format_xml_ratio(baseline_units)
                    ));
                    out.push_str(&format!(
                        "<Work>{}</Work>\n",
                        ms_hours(assignment.work_hours)
                    ));
                    out.push_str(&format!("<Cost>{}</Cost>\n", assignment.cost));
                    out.push_str(&format!(
                        "<Start>{}</Start>\n",
                        ms_date(assignment.start_date)
                    ));
                    out.push_str(&format!(
                        "<Finish>{}</Finish>\n",
                        ms_date(assignment.end_date)
                    ));
                    out.push_str("</BaselineAssignment>\n");
                }
                out.push_str("</Revision>\n");
            }
            out.push_str("</BaselineSlot>\n");
        }
        out.push_str("</BaselineSlots>\n");
    }

    // #3726 / #4277 — working hours, split shifts, exceptions and every
    // source calendar round-trip through the same fields the importer reads.
    let settings = &project.settings;
    let has_custom_calendar = settings.source_calendar_uid.is_some()
        || !settings.working_windows.is_empty()
        || !settings.calendar_exceptions.is_empty()
        || !settings.holidays.is_empty()
        || !settings.calendars.is_empty();
    let primary_uid = settings.source_calendar_uid.unwrap_or(1);
    if settings.source_calendar_uid.is_some() || has_custom_calendar {
        out.push_str(&format!("<CalendarUID>{primary_uid}</CalendarUID>\n"));
    }
    out.push_str(&format!(
        "<MinutesPerDay>{}</MinutesPerDay>\n",
        (f64::from(hours_per_day) * 60.0).round() as u32
    ));
    if has_custom_calendar {
        let mut written: Vec<i32> = Vec::new();
        out.push_str("<Calendars>\n");
        let mut primary_written = false;
        for (index, calendar) in settings.calendars.iter().enumerate() {
            let uid = calendar.uid.unwrap_or_else(|| (index as i32) + 1);
            if written.contains(&uid) {
                continue;
            }
            written.push(uid);
            let is_primary = uid == primary_uid || calendar.uid == settings.source_calendar_uid;
            if is_primary {
                primary_written = true;
            }
            let (working_days, working_windows, exceptions) = if is_primary {
                (
                    settings.working_days.clone(),
                    settings.working_windows.clone(),
                    effective_primary_exceptions(settings),
                )
            } else {
                (
                    calendar.working_days.clone(),
                    calendar.working_windows.clone(),
                    calendar.exceptions.clone(),
                )
            };
            write_calendar_xml(
                &mut out,
                uid,
                calendar
                    .name
                    .as_deref()
                    .or(if is_primary {
                        settings.source_calendar_name.as_deref()
                    } else {
                        None
                    })
                    .unwrap_or("Standard"),
                &working_days,
                &working_windows,
                &exceptions,
                is_primary,
            );
        }
        if !primary_written {
            write_calendar_xml(
                &mut out,
                primary_uid,
                settings
                    .source_calendar_name
                    .as_deref()
                    .unwrap_or("Standard"),
                &settings.working_days,
                &settings.working_windows,
                &effective_primary_exceptions(settings),
                true,
            );
        }
        out.push_str("</Calendars>\n");
    }

    out.push_str("<Tasks>\n");
    for task in ordered_tasks_for_export(tasks) {
        out.push_str("<Task>\n");
        out.push_str(&format!(
            "<UID>{}</UID>\n",
            task_uid.get(&task.id).copied().unwrap_or(0)
        ));
        if let Some(parent_id) = task.parent_id {
            if parent_id != task.id {
                if let Some(parent_uid) = task_uid.get(&parent_id) {
                    out.push_str(&format!("<ParentUID>{parent_uid}</ParentUID>\n"));
                }
            }
        }
        out.push_str(&format!("<Name>{}</Name>\n", escape_xml(&task.name)));
        if !task.wbs.is_empty() {
            out.push_str(&format!("<WBS>{}</WBS>\n", escape_xml(&task.wbs)));
        }
        out.push_str(&format!("<OutlineLevel>{}</OutlineLevel>\n", task.outline_level.max(1)));
        let task_start = timestamp_or_midnight(task.start_date, task.meta.start_datetime);
        let task_finish = timestamp_or_midnight(task.end_date, task.meta.end_datetime);
        out.push_str(&format!("<Start>{}</Start>\n", ms_datetime(task_start)));
        out.push_str(&format!("<Finish>{}</Finish>\n", ms_datetime(task_finish)));
        if let Some(uid) = task.meta.calendar_uid {
            out.push_str(&format!("<CalendarUID>{uid}</CalendarUID>\n"));
        }
        out.push_str(&format!(
            "<Manual>{}</Manual>\n",
            if task_is_manual(task) { 1 } else { 0 }
        ));
        out.push_str(&format!(
            "<ConstraintType>{}</ConstraintType>\n",
            constraint_type_code(task.meta.constraint_type.unwrap_or_default())
        ));
        if let Some(date) = task.meta.constraint_date {
            out.push_str(&format!("<ConstraintDate>{}</ConstraintDate>\n", ms_date(date)));
        }
        if let Some(deadline) = task.meta.deadline {
            out.push_str(&format!("<Deadline>{}</Deadline>\n", ms_date(deadline)));
        }
        if task.meta.elapsed_duration {
            out.push_str("<ElapsedDuration>1</ElapsedDuration>\n");
        }
        let duration = match task.meta.raw_source_duration.as_deref() {
            Some(raw) => escape_xml(raw),
            None => match task.duration_working_minutes {
                Some(minutes) => ms_duration_minutes(minutes),
                None => ms_duration_days(task.duration_days, hours_per_day),
            },
        };
        out.push_str(&format!("<Duration>{duration}</Duration>\n"));
        if let Some(hours) = task.estimated_hours {
            out.push_str(&format!("<Work>{}</Work>\n", ms_hours(hours)));
        }
        out.push_str(&format!(
            "<PercentComplete>{}</PercentComplete>\n",
            task.percent_complete
        ));
        if let Some(value) = task.percent_work_complete {
            out.push_str(&format!("<PercentWorkComplete>{value}</PercentWorkComplete>\n"));
        }
        if let Some(value) = task.physical_percent_complete {
            out.push_str(&format!(
                "<PhysicalPercentComplete>{value}</PhysicalPercentComplete>\n"
            ));
        }
        if let Some(value) = task.actual_start {
            out.push_str(&format!("<ActualStart>{}</ActualStart>\n", ms_date(value)));
        }
        if let Some(value) = task.actual_finish {
            out.push_str(&format!("<ActualFinish>{}</ActualFinish>\n", ms_date(value)));
        }
        if let Some(value) = task.remaining_duration_days {
            out.push_str(&format!(
                "<RemainingDuration>{}</RemainingDuration>\n",
                ms_duration_days(value, hours_per_day)
            ));
        }
        if let Some(value) = task.remaining_work_hours {
            out.push_str(&format!(
                "<RemainingWork>{}</RemainingWork>\n",
                ms_hours(value)
            ));
        }
        if let Some(value) = task.fixed_cost {
            out.push_str(&format!("<FixedCost>{value}</FixedCost>\n"));
        }
        if let Some(value) = task.actual_hours {
            out.push_str(&format!("<ActualWork>{}</ActualWork>\n", ms_hours(value)));
        }
        if !task.actual_work.is_empty() {
            out.push_str("<Actuals>\n");
            for entry in &task.actual_work {
                out.push_str("<ActualWorkEntry>\n");
                out.push_str(&format!("<Date>{}</Date>\n", ms_date(entry.date)));
                out.push_str(&format!("<Hours>{}</Hours>\n", entry.hours));
                out.push_str("</ActualWorkEntry>\n");
            }
            out.push_str("</Actuals>\n");
        }
        if task.is_milestone {
            out.push_str("<Milestone>1</Milestone>\n");
        }
        if task.is_summary {
            out.push_str("<Summary>1</Summary>\n");
        }
        if let Some(notes) = task.notes.as_deref().filter(|value| !value.is_empty()) {
            out.push_str(&format!("<Notes>{}</Notes>\n", escape_xml(notes)));
        }
        // MS Project-compatible task-level baseline bars for the latest
        // approved revision of each slot.
        for slot in &project.baselines {
            if let Some(revision) = slot.latest() {
                if let Some(baseline) = revision.tasks.iter().find(|value| value.task_id == task.id) {
                    out.push_str("<Baseline>\n");
                    out.push_str(&format!("<Number>{}</Number>\n", slot.slot));
                    out.push_str(&format!("<Start>{}</Start>\n", ms_date(baseline.start_date)));
                    out.push_str(&format!("<Finish>{}</Finish>\n", ms_date(baseline.end_date)));
                    out.push_str(&format!("<Work>{}</Work>\n", ms_hours(baseline.work_hours)));
                    out.push_str(&format!("<ActualWork>{}</ActualWork>\n", ms_hours(baseline.actual_hours)));
                    out.push_str(&format!("<Cost>{}</Cost>\n", baseline.cost));
                    out.push_str(&format!(
                        "<Duration>{}</Duration>\n",
                        match baseline.duration_working_minutes {
                            Some(minutes) => ms_duration_minutes(minutes),
                            None => ms_duration_days(baseline.duration_days, hours_per_day),
                        }
                    ));
                    out.push_str("</Baseline>\n");
                }
            }
        }
        for dep in &task.dependencies {
            out.push_str("<PredecessorLink>\n");
            out.push_str(&format!(
                "<PredecessorUID>{}</PredecessorUID>\n",
                task_uid.get(&dep.predecessor_id).copied().unwrap_or(0)
            ));
            out.push_str(&format!(
                "<Type>{}</Type>\n",
                dependency_type_code(dep.dependency_type)
            ));
            // #3726 — exact ticks win; whole-day values convert with the
            // project calendar (4800 only when the working day is eight hours).
            out.push_str(&format!(
                "<LinkLag>{}</LinkLag>\n",
                link_lag_ticks(dep, hours_per_day)
            ));
            out.push_str("</PredecessorLink>\n");
        }
        // P02 — re-emit unsupported XML inside the same Task context.
        emit_preserved_xml(
            &mut out,
            &project.settings.preserved_source_xml,
            PRESERVED_PARENT_TASK,
            task.meta.source.source_uid,
        );
        out.push_str("</Task>\n");
    }
    out.push_str("</Tasks>\n");

    out.push_str("<Resources>\n");
    for resource in resources {
        out.push_str("<Resource>\n");
        out.push_str(&format!(
            "<UID>{}</UID>\n",
            resource_uid.get(&resource.id).copied().unwrap_or(0)
        ));
        out.push_str(&format!("<Name>{}</Name>\n", escape_xml(&resource.name)));
        let type_code = match resource.resource_type {
            ResourceType::Material => 0,
            ResourceType::Work => 1,
            ResourceType::Cost => 2,
        };
        out.push_str(&format!("<Type>{}</Type>\n", type_code));
        if let Some(uid) = resource.meta.calendar_uid {
            out.push_str(&format!("<CalendarUID>{uid}</CalendarUID>\n"));
        }
        if let Some(email) = &resource.email {
            out.push_str(&format!("<EmailAddress>{}</EmailAddress>\n", escape_xml(email)));
        }
        let max_units = resource_xml_max_units(resource, &project.settings).map_err(|error| {
            ExportError::resource_units(
                "resource",
                resource.meta.source.source_uid,
                Some(&resource.name),
                error,
            )
        })?;
        out.push_str(&format!(
            "<MaxUnits>{}</MaxUnits>\n",
            format_xml_ratio(max_units)
        ));
        if let Some(rate) = resource.standard_rate {
            out.push_str(&format!("<StandardRate>{}</StandardRate>\n", rate));
        }
        if let Some(rate) = resource.overtime_rate {
            out.push_str(&format!("<OvertimeRate>{}</OvertimeRate>\n", rate));
        }
        // P02 — re-emit unsupported XML inside the same Resource context.
        emit_preserved_xml(
            &mut out,
            &project.settings.preserved_source_xml,
            PRESERVED_PARENT_RESOURCE,
            resource.meta.source.source_uid,
        );
        out.push_str("</Resource>\n");
    }
    out.push_str("</Resources>\n");

    out.push_str("<Assignments>\n");
    for assignment in assignments {
        out.push_str("<Assignment>\n");
        out.push_str(&format!(
            "<UID>{}</UID>\n",
            assignment_uid.get(&assignment.id).copied().unwrap_or(0)
        ));
        out.push_str(&format!(
            "<TaskUID>{}</TaskUID>\n",
            task_uid.get(&assignment.task_id).copied().unwrap_or(0)
        ));
        out.push_str(&format!(
            "<ResourceUID>{}</ResourceUID>\n",
            resource_uid.get(&assignment.resource_id).copied().unwrap_or(0)
        ));
        let assignment_resource_type = resources
            .iter()
            .find(|resource| resource.id == assignment.resource_id)
            .map(|resource| resource.resource_type)
            .unwrap_or(ResourceType::Work);
        if assignment.meta.units_present != Some(false) {
            let units = assignment_xml_units(
                assignment,
                assignment_resource_type,
                &project.settings,
            )
            .map_err(|error| {
                ExportError::resource_units(
                    "assignment",
                    assignment.meta.source.source_uid,
                    None,
                    error,
                )
            })?;
            out.push_str(&format!(
                "<Units>{}</Units>\n",
                format_xml_ratio(units)
            ));
        }
        if assignment.meta.work_present != Some(false) || assignment.work_hours > 0.0 {
            out.push_str(&format!(
                "<Work>{}</Work>\n",
                ms_hours(assignment.work_hours)
            ));
        }
        out.push_str(&format!(
            "<Start>{}</Start>\n",
            ms_datetime(timestamp_or_midnight(
                assignment.start_date,
                assignment.meta.start_datetime
            ))
        ));
        out.push_str(&format!(
            "<Finish>{}</Finish>\n",
            ms_datetime(timestamp_or_midnight(
                assignment.end_date,
                assignment.meta.end_datetime
            ))
        ));
        out.push_str(&format!("<Cost>{}</Cost>\n", assignment.cost));
        // P02 — re-emit unsupported XML inside the same Assignment context.
        emit_preserved_xml(
            &mut out,
            &project.settings.preserved_source_xml,
            PRESERVED_PARENT_ASSIGNMENT,
            assignment.meta.source.source_uid,
        );
        out.push_str("</Assignment>\n");
    }
    out.push_str("</Assignments>\n");

    // P02 — unsupported project-level source elements (and legacy snapshots
    // with no parent context) stay at project root rather than being moved
    // into an unrelated task/resource/assignment.
    emit_preserved_xml(
        &mut out,
        &project.settings.preserved_source_xml,
        PRESERVED_PARENT_PROJECT,
        None,
    );

    out.push_str("</Project>\n");
    Ok(out)
}

fn emit_preserved_xml(
    out: &mut String,
    elements: &[PreservedXmlElement],
    parent_kind: &str,
    parent_uid: Option<i64>,
) {
    for element in elements {
        if !element.belongs_to_parent(parent_kind, parent_uid) {
            continue;
        }
        let xml = element.xml.trim();
        if xml.is_empty() {
            continue;
        }
        out.push_str(xml);
        out.push('\n');
    }
}

fn effective_primary_exceptions(settings: &ProjectSettings) -> Vec<CalendarException> {
    let mut exceptions: Vec<CalendarException> = settings.calendar_exceptions.clone();
    for date in &settings.holidays {
        if !exceptions.iter().any(|exception| exception.date == *date) {
            exceptions.push(CalendarException {
                date: *date,
                working: false,
                windows: Vec::new(),
                name: None,
            });
        }
    }
    exceptions
}

fn write_calendar_xml(
    out: &mut String,
    uid: i32,
    name: &str,
    working_days: &[Weekday],
    working_windows: &[WorkingWindow],
    exceptions: &[CalendarException],
    is_base: bool,
) {
    out.push_str("<Calendar>\n");
    out.push_str(&format!("<UID>{uid}</UID>\n"));
    out.push_str(&format!("<Name>{}</Name>\n", escape_xml(name)));
    out.push_str(&format!(
        "<IsBaseCalendar>{}</IsBaseCalendar>\n",
        if is_base { 1 } else { 0 }
    ));
    out.push_str(&format!(
        "<BaseCalendarUID>{}</BaseCalendarUID>\n",
        if is_base { -1 } else { 1 }
    ));
    out.push_str("<WeekDays>\n");
    for (day_type, weekday) in [
        (1, Weekday::Sunday),
        (2, Weekday::Monday),
        (3, Weekday::Tuesday),
        (4, Weekday::Wednesday),
        (5, Weekday::Thursday),
        (6, Weekday::Friday),
        (7, Weekday::Saturday),
    ] {
        let working = working_days.contains(&weekday);
        out.push_str(&format!(
            "<WeekDay><DayType>{day_type}</DayType><DayWorking>{}</DayWorking>",
            if working { 1 } else { 0 }
        ));
        if working {
            let windows: Vec<&WorkingWindow> = working_windows
                .iter()
                .filter(|window| window.weekday == weekday)
                .collect();
            if !windows.is_empty() {
                out.push_str("<WorkingTimes>");
                for window in windows {
                    out.push_str(&format!(
                        "<WorkingTime><FromTime>{}</FromTime><ToTime>{}</ToTime></WorkingTime>",
                        clock_text(window.start_minute),
                        clock_text(window.end_minute)
                    ));
                }
                out.push_str("</WorkingTimes>");
            }
        }
        out.push_str("</WeekDay>\n");
    }
    out.push_str("</WeekDays>\n");
    if !exceptions.is_empty() {
        out.push_str("<Exceptions>\n");
        for exception in exceptions {
            out.push_str("<Exception>");
            if let Some(name) = &exception.name {
                out.push_str(&format!("<Name>{}</Name>", escape_xml(name)));
            }
            out.push_str(&format!(
                "<TimePeriod><FromDate>{}</FromDate><ToDate>{}</ToDate></TimePeriod>",
                exception.date, exception.date
            ));
            out.push_str(&format!(
                "<DayWorking>{}</DayWorking>",
                if exception.working { 1 } else { 0 }
            ));
            if exception.working && !exception.windows.is_empty() {
                out.push_str("<WorkingTimes>");
                for window in &exception.windows {
                    out.push_str(&format!(
                        "<WorkingTime><FromTime>{}</FromTime><ToTime>{}</ToTime></WorkingTime>",
                        clock_text(window.start_minute),
                        clock_text(window.end_minute)
                    ));
                }
                out.push_str("</WorkingTimes>");
            }
            out.push_str("</Exception>\n");
        }
        out.push_str("</Exceptions>\n");
    }
    out.push_str("</Calendar>\n");
}

/// CSV export matching [`crate::import`]'s CSV importer headers.
pub fn export_csv(project: &Project, tasks: &[ProjectTask]) -> String {
    let mut out = String::from("name,start,end,duration,progress\n");
    for task in tasks {
        out.push_str(&format!(
            "{},{},{},{},{}\n",
            csv_escape(&task.name),
            task.start_date,
            task.end_date,
            task.duration_days,
            task.percent_complete,
        ));
    }
    let _ = project;
    out
}

use botsecurity_core::csv::csv_text_field as csv_escape;

/// JSON export matching [`crate::import`]'s JSON importer shape.
pub fn export_json(project: &Project, tasks: &[ProjectTask]) -> String {
    #[derive(serde::Serialize)]
    struct JsonProject<'a> {
        name: &'a str,
        description: Option<&'a String>,
        start_date: NaiveDate,
        status_date: Option<NaiveDate>,
        #[serde(skip_serializing_if = "Option::is_none")]
        source_plan_id: Option<&'a String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        source_plan_uid: Option<i64>,
        settings: &'a ProjectSettings,
        baselines: &'a Vec<ProjectBaselineSlot>,
        tasks: Vec<JsonTask<'a>>,
    }
    #[derive(serde::Serialize)]
    struct JsonTask<'a> {
        id: Uuid,
        name: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        description: Option<&'a String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        notes: Option<&'a String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        parent_id: Option<Uuid>,
        #[serde(skip_serializing_if = "Option::is_none")]
        source_plan_id: Option<&'a String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        source_uid: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        sibling_order: Option<u32>,
        wbs: &'a str,
        outline_level: u32,
        is_summary: bool,
        is_milestone: bool,
        start_date: NaiveDate,
        end_date: NaiveDate,
        duration: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        duration_working_minutes: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        start_datetime: Option<chrono::NaiveDateTime>,
        #[serde(skip_serializing_if = "Option::is_none")]
        end_datetime: Option<chrono::NaiveDateTime>,
        elapsed_duration: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        calendar_uid: Option<i32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        task_mode: Option<TaskMode>,
        #[serde(skip_serializing_if = "Option::is_none")]
        constraint_type: Option<TaskConstraintType>,
        #[serde(skip_serializing_if = "Option::is_none")]
        constraint_date: Option<NaiveDate>,
        #[serde(skip_serializing_if = "Option::is_none")]
        deadline: Option<NaiveDate>,
        #[serde(skip_serializing_if = "Option::is_none")]
        is_manual: Option<bool>,
        progress: u8,
        actual_start: Option<NaiveDate>,
        actual_finish: Option<NaiveDate>,
        actual_hours: Option<f32>,
        remaining_duration_days: Option<u32>,
        remaining_work_hours: Option<f32>,
        physical_percent_complete: Option<u8>,
        percent_work_complete: Option<u8>,
        actual_work: &'a Vec<DailyActualWork>,
        fixed_cost: Option<f64>,
        dependencies: &'a Vec<TaskDependency>,
    }

    let payload = JsonProject {
        name: &project.name,
        description: project.description.as_ref(),
        start_date: project.start_date,
        status_date: project.status_date,
        source_plan_id: project.settings.source_plan_id.as_ref(),
        source_plan_uid: project.settings.source_plan_uid,
        settings: &project.settings,
        baselines: &project.baselines,
        tasks: tasks
            .iter()
            .map(|t| JsonTask {
                id: t.id,
                name: &t.name,
                description: t.description.as_ref(),
                notes: t.notes.as_ref(),
                parent_id: t.parent_id,
                source_plan_id: t.meta.source.source_plan_id.as_ref(),
                source_uid: t.meta.source.source_uid,
                sibling_order: t.meta.source.sibling_order,
                wbs: &t.wbs,
                outline_level: t.outline_level,
                is_summary: t.is_summary,
                is_milestone: t.is_milestone,
                start_date: t.start_date,
                end_date: t.end_date,
                duration: t.duration_days,
                duration_working_minutes: t.duration_working_minutes,
                start_datetime: t.meta.start_datetime,
                end_datetime: t.meta.end_datetime,
                elapsed_duration: t.meta.elapsed_duration,
                calendar_uid: t.meta.calendar_uid,
                task_mode: t.meta.task_mode,
                constraint_type: t.meta.constraint_type,
                constraint_date: t.meta.constraint_date,
                deadline: t.meta.deadline,
                is_manual: t.is_manual.or_else(|| Some(task_is_manual(t))),
                progress: t.percent_complete,
                actual_start: t.actual_start,
                actual_finish: t.actual_finish,
                actual_hours: t.actual_hours,
                remaining_duration_days: t.remaining_duration_days,
                remaining_work_hours: t.remaining_work_hours,
                physical_percent_complete: t.physical_percent_complete,
                percent_work_complete: t.percent_work_complete,
                actual_work: &t.actual_work,
                fixed_cost: t.fixed_cost,
                dependencies: &t.dependencies,
            })
            .collect(),
    };

    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
}

/// #4278 — dated handover report showing the approved baseline slot/revision,
/// the original task count clearly labelled, status date, variance rows and
/// overdue milestones with accountable owners.
pub fn export_handover_report(
    project: &Project,
    tasks: &[ProjectTask],
    assignments: &[ResourceAssignment],
    variance: &crate::tracking::VarianceReport,
) -> String {
    let mut out = String::new();
    let status = project
        .status_date
        .map(|value| value.to_string())
        .unwrap_or_else(|| "Not set".to_string());
    out.push_str(&format!("# Handover report — {}\n\n", project.name));
    out.push_str(&format!("- Status date: {status}\n"));
    out.push_str(&format!(
        "- Approved baseline: {} (slot {}, revision {})\n",
        variance.baseline_name, variance.baseline_slot_name, variance.baseline_revision
    ));
    out.push_str(&format!(
        "- Approved by: {} at {}\n",
        variance.baseline_approved_by, variance.baseline_approved_at
    ));
    out.push_str(&format!("- Approval reason: {}\n", variance.baseline_reason));
    out.push_str(&format!(
        "- Original task count (baseline): {}\n",
        variance.original_task_count
    ));
    out.push_str(&format!(
        "- Current task count: {}\n",
        variance.current_task_count
    ));
    out.push_str(&format!("- Currency: {}\n", variance.currency));
    out.push_str(&format!(
        "- Total finish variance: {} working day(s)\n",
        variance.total_finish_working_days_delta
    ));
    out.push_str(&format!(
        "- Total baseline work: {:.2} h\n",
        variance.total_baseline_work_hours
    ));
    out.push_str(&format!(
        "- Total forecast work: {:.2} h\n",
        variance.total_forecast_work_hours
    ));
    out.push_str(&format!(
        "- Total work variance: {:.2} h\n",
        variance.total_work_hours_delta
    ));
    out.push_str(&format!(
        "- Total cost variance: {:.2}\n\n",
        variance.total_cost_delta
    ));

    if !variance.overdue_milestones.is_empty() {
        out.push_str("## Overdue milestones\n\n");
        for row in &variance.overdue_milestones {
            out.push_str(&format!(
                "- {} (baseline {}, forecast {}) — accountable owner: {}\n",
                row.name, row.baseline_finish, row.current_finish, row.accountable_owner
            ));
        }
        out.push_str("\n");
    }

    out.push_str("## Task variance\n\n");
    out.push_str("| WBS | Task | Baseline start | Baseline finish | Forecast start | Forecast finish | Working-day delta | Work delta (h) | Cost delta | Owner |\n");
    out.push_str("| --- | --- | --- | --- | --- | --- | ---: | ---: | ---: | --- |\n");
    for row in &variance.rows {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {:+} | {:+.2} | {:+.2} | {} |\n",
            row.wbs,
            row.name.replace('|', "/"),
            row.baseline_start,
            row.baseline_finish,
            row.current_start,
            row.current_finish,
            row.finish_working_days_delta,
            row.work_hours_delta,
            row.cost_delta,
            row.accountable_owner.replace('|', "/")
        ));
    }
    let actual_work_rows = tasks
        .iter()
        .filter(|task| !task.actual_work.is_empty() || task.actual_hours.unwrap_or(0.0) > 0.0)
        .count();
    out.push_str(&format!(
        "\nActual history rows: {} task(s) · assignment rows: {}\n",
        actual_work_rows,
        assignments.len()
    ));
    out
}

#[cfg(test)]
#[path = "export_tests.rs"]
mod export_tests;
