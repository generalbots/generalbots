//! Adapter from Project schedules/tasks/calendars to portable Gantt geometry.
//!
//! The adapter converts the crate's `ProjectTask`, `TaskDependency`,
//! `ProjectSettings` calendar and CPM `ScheduleResult` values into the pure
//! `botooxml::gantt` records, renders bounded geometry, and maps the result to
//! a serde DTO exposed additively on the timeline response.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use botooxml::gantt::{
    preview_drag, render_gantt, Dependency as BotoDependency, DependencyKind, DragPreview,
    GanttError, GanttRenderRequest, GanttTask as BotoGanttTask, GanttZoom, PreviewRefusal,
    ScheduleResult as BotoScheduleResult, TaskConstraint, WorkCalendar, MAX_GANTT_DAYS,
    MAX_GANTT_ROWS,
};
use chrono::{Datelike, NaiveDate};
use uuid::Uuid;

use crate::analysis::schedule::{
    build_schedule_with_finish, ScheduleResult as ProjectScheduleResult,
};
use crate::types::{
    DependencyType, ProjectSettings, ProjectTask, TaskConstraintType, TaskType, Weekday,
};

#[path = "gantt_geometry.rs"]
mod geometry;

pub use geometry::{
    TimelineGanttBar, TimelineGanttColor, TimelineGanttDependencyEndpoint, TimelineGanttGeometry,
    TimelineGanttMilestone, TimelineGanttRow, TimelineGanttWorkingBand,
};

#[derive(Debug, Clone, PartialEq)]
pub enum GanttAdapterError {
    Gantt(GanttError),
    InvalidDate(&'static str),
    InvalidTaskRange(Uuid),
    UnsupportedCalendarException(NaiveDate),
    TooManyTasks,
}

impl fmt::Display for GanttAdapterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GanttAdapterError::Gantt(error) => write!(f, "portable Gantt rejected geometry: {error}"),
            GanttAdapterError::InvalidDate(label) => write!(f, "invalid Gantt date: {label}"),
            GanttAdapterError::InvalidTaskRange(id) => {
                write!(f, "task {id} ends before it starts")
            }
            GanttAdapterError::UnsupportedCalendarException(date) => write!(
                f,
                "calendar exception on {date} opens a closed weekday that the portable calendar cannot represent"
            ),
            GanttAdapterError::TooManyTasks => write!(f, "too many tasks to assign stable Gantt UIDs"),
        }
    }
}

impl std::error::Error for GanttAdapterError {}

impl From<GanttError> for GanttAdapterError {
    fn from(error: GanttError) -> Self {
        Self::Gantt(error)
    }
}

/// Stable day zero is Monday 1970-01-05 so `day.rem_euclid(7)` matches
/// `botooxml::gantt::WorkCalendar` (0 = Monday, 6 = Sunday).
pub fn date_to_gantt_day(date: NaiveDate) -> Result<i64, GanttAdapterError> {
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 5)
        .ok_or(GanttAdapterError::InvalidDate("calendar epoch"))?;
    Ok(date.signed_duration_since(epoch).num_days())
}

/// Inverse of [`date_to_gantt_day`], rejecting overflow instead of wrapping.
pub(crate) fn gantt_day_to_date(day: i64) -> Result<NaiveDate, GanttAdapterError> {
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 5)
        .ok_or(GanttAdapterError::InvalidDate("calendar epoch"))?;
    epoch
        .checked_add_signed(chrono::Duration::days(day))
        .ok_or(GanttAdapterError::InvalidDate("calendar day"))
}

/// Assigns deterministic unique `u32` UIDs to project tasks.
///
/// Explicit valid `source_uid` values win when unique; otherwise a stable
/// FNV-1a hash of the task UUID is used, with deterministic probing for
/// collisions. Tasks are processed in UUID order so input permutation never
/// changes the mapping. The same mapping survives zoom, virtualization and
/// collapse because geometry rendering only consumes these UIDs.
pub fn project_task_uids(
    tasks: &[ProjectTask],
) -> Result<BTreeMap<Uuid, u32>, GanttAdapterError> {
    let mut unique: BTreeMap<u128, &ProjectTask> = BTreeMap::new();
    for task in tasks {
        unique.insert(task.id.as_u128(), task);
    }
    let mut used: BTreeSet<u32> = BTreeSet::new();
    let mut mapping: BTreeMap<Uuid, u32> = BTreeMap::new();

    for task in unique.values() {
        if let Some(raw) = task.meta.source.source_uid {
            if raw > 0 && raw <= i64::from(u32::MAX) {
                let candidate = raw as u32;
                if used.insert(candidate) {
                    mapping.insert(task.id, candidate);
                }
            }
        }
    }
    for task in unique.values() {
        if mapping.contains_key(&task.id) {
            continue;
        }
        let mut candidate = fallback_uid(task.id);
        let mut probes: u64 = 0;
        while !used.insert(candidate) {
            candidate = candidate.wrapping_add(1);
            if candidate == 0 {
                candidate = 1;
            }
            probes = probes.saturating_add(1);
            if probes > u64::from(u32::MAX) {
                return Err(GanttAdapterError::TooManyTasks);
            }
        }
        mapping.insert(task.id, candidate);
    }
    Ok(mapping)
}

fn fallback_uid(id: Uuid) -> u32 {
    let mut hash = 0x811c_9dc5_u32;
    for byte in id.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    if hash == 0 {
        1
    } else {
        hash
    }
}

/// Converts the Project calendar settings to the portable work calendar.
///
/// Working weekdays and holidays map directly. Closed calendar exceptions are
/// added as holidays; open exceptions remove a holiday/closed weekday when the
/// weekday itself is working. An open exception on an otherwise closed weekday
/// cannot be represented by the portable weekday+holiday calendar and returns
/// a typed error instead of silently misclassifying the band.
pub fn calendar_from_settings(
    settings: &ProjectSettings,
) -> Result<WorkCalendar, GanttAdapterError> {
    let mut working_weekdays = [false; 7];
    if settings.working_days.is_empty() {
        working_weekdays = [true; 7];
    } else {
        for day in &settings.working_days {
            working_weekdays[weekday_index(*day)] = true;
        }
    }
    let mut holidays = BTreeSet::new();
    for date in &settings.holidays {
        holidays.insert(date_to_gantt_day(*date)?);
    }
    for exception in &settings.calendar_exceptions {
        let day = date_to_gantt_day(exception.date)?;
        if exception.working {
            let weekday = exception.date.weekday().num_days_from_monday() as usize;
            if !working_weekdays.get(weekday).copied().unwrap_or(false) {
                return Err(GanttAdapterError::UnsupportedCalendarException(exception.date));
            }
            holidays.remove(&day);
        } else {
            holidays.insert(day);
        }
    }
    Ok(WorkCalendar {
        working_weekdays,
        holidays,
    })
}

fn weekday_index(day: Weekday) -> usize {
    match day {
        Weekday::Monday => 0,
        Weekday::Tuesday => 1,
        Weekday::Wednesday => 2,
        Weekday::Thursday => 3,
        Weekday::Friday => 4,
        Weekday::Saturday => 5,
        Weekday::Sunday => 6,
    }
}

fn dependency_kind(kind: DependencyType) -> DependencyKind {
    match kind {
        DependencyType::FinishToStart => DependencyKind::FinishToStart,
        DependencyType::StartToStart => DependencyKind::StartToStart,
        DependencyType::FinishToFinish => DependencyKind::FinishToFinish,
        DependencyType::StartToFinish => DependencyKind::StartToFinish,
    }
}

fn task_constraint(task: &ProjectTask) -> Result<Option<TaskConstraint>, GanttAdapterError> {
    let Some(kind) = task.meta.constraint_type else {
        return Ok(None);
    };
    let mapped = match kind {
        TaskConstraintType::AsSoonAsPossible => TaskConstraint::AsSoonAsPossible,
        TaskConstraintType::MustStartOn => match task.meta.constraint_date {
            Some(date) => TaskConstraint::MustStartOn(date_to_gantt_day(date)?),
            None => TaskConstraint::Unsupported("MustStartOn without constraint_date".to_string()),
        },
        other => TaskConstraint::Unsupported(format!("{other:?}")),
    };
    Ok(Some(mapped))
}

/// Validates a drag/date change with the same `botooxml::gantt::preview_drag`
/// refusal rules used by the portable Gantt preview. Unsupported task
/// constraints, reversed ranges and non-working starts are refused; the helper
/// is pure and never mutates the task or its calendar.
pub(crate) fn preview_task_drag(
    task: &ProjectTask,
    uid: u32,
    proposed_start_day: i64,
    proposed_end_day: i64,
    calendar: &WorkCalendar,
) -> Result<DragPreview, PreviewRefusal> {
    let constraint = match task_constraint(task) {
        Ok(value) => value,
        Err(error) => Some(TaskConstraint::Unsupported(error.to_string())),
    };
    let gantt_task = BotoGanttTask {
        uid,
        name: task.name.clone(),
        start_day: 0,
        end_day: 0,
        is_milestone: task.is_milestone || matches!(task.task_type, TaskType::Milestone),
        is_critical: task.is_critical,
        baseline: None,
        actual_start_day: None,
        actual_end_day: None,
        parent_uid: None,
        depth: task.outline_level.saturating_sub(1),
        constraint,
    };
    preview_drag(&gantt_task, proposed_start_day, proposed_end_day, calendar)
}

/// Converts Project tasks, dependencies and calendar into the portable Gantt
/// schedule after running the crate's calendar-aware CPM.
pub fn build_project_gantt_schedule(
    tasks: &[ProjectTask],
    settings: &ProjectSettings,
    project_start: NaiveDate,
    project_finish: Option<NaiveDate>,
) -> Result<BotoScheduleResult, GanttAdapterError> {
    let project_schedule = build_schedule_with_finish(tasks, settings, project_start, project_finish);
    convert_project_schedule(tasks, &project_schedule, settings)
}

pub(crate) fn convert_project_schedule(
    tasks: &[ProjectTask],
    schedule: &ProjectScheduleResult,
    settings: &ProjectSettings,
) -> Result<BotoScheduleResult, GanttAdapterError> {
    let uid_by_id = project_task_uids(tasks)?;
    let calendar = calendar_from_settings(settings)?;
    let mut gantt_tasks = Vec::with_capacity(tasks.len());
    for task in tasks {
        let uid = uid_by_id
            .get(&task.id)
            .copied()
            .ok_or(GanttAdapterError::InvalidDate("task uid mapping"))?;
        let scheduled = schedule.tasks.get(&task.id);
        let start_date = scheduled.map(|row| row.early_start).unwrap_or(task.start_date);
        let end_date = scheduled.map(|row| row.early_finish).unwrap_or(task.end_date);
        let start_day = date_to_gantt_day(start_date)?;
        let end_day = date_to_gantt_day(end_date)?;
        if end_day < start_day {
            return Err(GanttAdapterError::InvalidTaskRange(task.id));
        }
        let is_milestone = task.is_milestone || matches!(task.task_type, TaskType::Milestone);
        let is_critical = scheduled.map(|row| row.is_critical).unwrap_or(task.is_critical);
        gantt_tasks.push(BotoGanttTask {
            uid,
            name: task.name.clone(),
            start_day,
            end_day,
            is_milestone,
            is_critical,
            baseline: None,
            actual_start_day: task.actual_start.map(date_to_gantt_day).transpose()?,
            actual_end_day: task.actual_finish.map(date_to_gantt_day).transpose()?,
            parent_uid: task
                .parent_id
                .and_then(|parent_id| uid_by_id.get(&parent_id).copied()),
            depth: task.outline_level.saturating_sub(1),
            constraint: task_constraint(task)?,
        });
    }

    let mut dependencies = Vec::new();
    for task in tasks {
        let Some(successor_uid) = uid_by_id.get(&task.id).copied() else {
            continue;
        };
        for dependency in &task.dependencies {
            let Some(predecessor_uid) = uid_by_id.get(&dependency.predecessor_id).copied() else {
                continue;
            };
            dependencies.push(BotoDependency {
                predecessor_uid,
                successor_uid,
                kind: dependency_kind(dependency.dependency_type),
                lag_days: dependency.lag_days,
            });
        }
    }

    Ok(BotoScheduleResult {
        tasks: gantt_tasks,
        dependencies,
        calendar,
    })
}

/// Renders validated portable Gantt geometry from a converted schedule and an
/// explicit bounded viewport request (zoom, row/date virtualization margins).
pub fn render_project_gantt(
    schedule: &BotoScheduleResult,
    request: &GanttRenderRequest,
) -> Result<TimelineGanttGeometry, GanttAdapterError> {
    let geometry = render_gantt(schedule, request)?;
    Ok(TimelineGanttGeometry::from(&geometry))
}

/// Builds the default timeline geometry for a project.
///
/// The visible date range follows the scheduled task span (clamped to the
/// portable 400-day bound) and row virtualization stays within the core
/// defaults. Callers needing a specific viewport can use
/// [`build_project_gantt_schedule`] + [`render_project_gantt`] directly.
pub fn timeline_gantt_geometry(
    tasks: &[ProjectTask],
    settings: &ProjectSettings,
    project_start: NaiveDate,
    project_finish: Option<NaiveDate>,
) -> Result<TimelineGanttGeometry, GanttAdapterError> {
    let schedule = build_project_gantt_schedule(tasks, settings, project_start, project_finish)?;
    let request = default_timeline_request(&schedule, project_start, project_finish)?;
    render_project_gantt(&schedule, &request)
}

fn default_timeline_request(
    schedule: &BotoScheduleResult,
    project_start: NaiveDate,
    project_finish: Option<NaiveDate>,
) -> Result<GanttRenderRequest, GanttAdapterError> {
    let fallback_start_day = date_to_gantt_day(project_start)?;
    let fallback_end_day = match project_finish {
        Some(date) => date_to_gantt_day(date)?,
        None => fallback_start_day,
    };
    let mut min_day = fallback_start_day.min(fallback_end_day);
    let mut max_day = fallback_start_day.max(fallback_end_day);
    for task in &schedule.tasks {
        min_day = min_day.min(task.start_day).min(task.end_day);
        max_day = max_day.max(task.start_day).max(task.end_day);
    }

    let mut request = GanttRenderRequest::new(min_day, max_day, GanttZoom::Day);
    request.max_days = usize::try_from(MAX_GANTT_DAYS)
        .map_err(|_| GanttAdapterError::InvalidDate("day limit"))?;
    request.max_rows = MAX_GANTT_ROWS.min(80);
    let margin = i64::from(request.date_margin_days);
    let max_span = MAX_GANTT_DAYS - margin.saturating_mul(2);
    if max_day.saturating_sub(min_day).saturating_add(1) > max_span {
        request.visible_end_day = min_day
            .checked_add(max_span.saturating_sub(1))
            .ok_or(GanttAdapterError::InvalidDate("day span"))?;
    }
    request.validate()?;
    Ok(request)
}

#[cfg(test)]
#[path = "gantt_adapter_tests.rs"]
mod tests;
