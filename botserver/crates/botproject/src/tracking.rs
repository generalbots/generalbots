//! #4278 / #4279 — approved baselines, status-date actuals, forecast variance
//! and earned-value reporting for the Project app.
//!
//! The functions here are pure over a project snapshot (project, tasks,
//! resources, assignments) so the HTTP handlers, export writers and offline
//! contract checks all share exactly the same baseline and earned-value math.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::types::*;

const MAX_CALENDAR_STEPS: u64 = 7320;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrackingIssue {
    pub field: String,
    pub message: String,
}

impl TrackingIssue {
    fn new(field: &str, message: impl Into<String>) -> Self {
        Self {
            field: field.to_string(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone)]
struct WorkCalendar {
    working_days: Vec<Weekday>,
    holidays: HashSet<NaiveDate>,
    exceptions: HashMap<NaiveDate, bool>,
}

impl WorkCalendar {
    fn from_settings(settings: &ProjectSettings) -> Self {
        let working_days = if settings.working_days.is_empty() {
            vec![
                Weekday::Monday,
                Weekday::Tuesday,
                Weekday::Wednesday,
                Weekday::Thursday,
                Weekday::Friday,
                Weekday::Saturday,
                Weekday::Sunday,
            ]
        } else {
            settings.working_days.clone()
        };
        let exceptions = settings
            .calendar_exceptions
            .iter()
            .map(|exception| (exception.date, exception.working))
            .collect();
        Self {
            working_days,
            holidays: settings.holidays.iter().copied().collect(),
            exceptions,
        }
    }

    fn is_working(&self, date: NaiveDate) -> bool {
        if let Some(working) = self.exceptions.get(&date) {
            return *working;
        }
        let weekday = match date.weekday() {
            chrono::Weekday::Mon => Weekday::Monday,
            chrono::Weekday::Tue => Weekday::Tuesday,
            chrono::Weekday::Wed => Weekday::Wednesday,
            chrono::Weekday::Thu => Weekday::Thursday,
            chrono::Weekday::Fri => Weekday::Friday,
            chrono::Weekday::Sat => Weekday::Saturday,
            chrono::Weekday::Sun => Weekday::Sunday,
        };
        self.working_days.contains(&weekday) && !self.holidays.contains(&date)
    }

    fn next_working(&self, date: NaiveDate) -> NaiveDate {
        let mut cursor = date;
        for _ in 0..MAX_CALENDAR_STEPS {
            if self.is_working(cursor) {
                return cursor;
            }
            cursor = match cursor.succ_opt() {
                Some(next) => next,
                None => return cursor,
            };
        }
        cursor
    }

    fn prev_working(&self, date: NaiveDate) -> NaiveDate {
        let mut cursor = date;
        for _ in 0..MAX_CALENDAR_STEPS {
            if self.is_working(cursor) {
                return cursor;
            }
            cursor = match cursor.pred_opt() {
                Some(prev) => prev,
                None => return cursor,
            };
        }
        cursor
    }

    fn snap(&self, date: NaiveDate) -> NaiveDate {
        if self.is_working(date) {
            date
        } else {
            self.next_working(date)
        }
    }

    fn shift(&self, date: NaiveDate, delta: i64) -> NaiveDate {
        let forward = delta >= 0;
        let mut cursor = if self.is_working(date) {
            date
        } else if forward {
            self.next_working(date)
        } else {
            self.prev_working(date)
        };
        let steps = delta.unsigned_abs().min(MAX_CALENDAR_STEPS);
        for _ in 0..steps {
            cursor = if !forward {
                match cursor.pred_opt() {
                    Some(prev) => self.prev_working(prev),
                    None => cursor,
                }
            } else {
                match cursor.succ_opt() {
                    Some(next) => self.next_working(next),
                    None => cursor,
                }
            };
        }
        cursor
    }

    /// Signed working days from `from` to `to`: positive when `to` is later.
    fn signed_working_delta(&self, from: NaiveDate, to: NaiveDate) -> i64 {
        if from == to {
            return 0;
        }
        let forward = to > from;
        let (start, end) = if forward { (from, to) } else { (to, from) };
        let mut cursor = start;
        let mut count = 0_i64;
        let mut steps = 0_u64;
        while cursor < end && steps < MAX_CALENDAR_STEPS {
            cursor = match cursor.succ_opt() {
                Some(next) => next,
                None => break,
            };
            if self.is_working(cursor) {
                count += 1;
            }
            steps += 1;
        }
        if forward { count } else { -count }
    }

    fn working_dates(&self, start: NaiveDate, end: NaiveDate) -> Vec<NaiveDate> {
        if end < start {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut cursor = start;
        for _ in 0..MAX_CALENDAR_STEPS {
            if cursor > end {
                break;
            }
            if self.is_working(cursor) {
                out.push(cursor);
            }
            cursor = match cursor.succ_opt() {
                Some(next) => next,
                None => break,
            };
        }
        if out.is_empty() && start == end {
            out.push(start);
        }
        out
    }
}

fn task_planned_work_hours(task: &ProjectTask, settings: &ProjectSettings) -> f32 {
    if let Some(hours) = task.estimated_hours {
        return hours.max(0.0);
    }
    if task.is_milestone || matches!(task.task_type, TaskType::Milestone) {
        return 0.0;
    }
    f64::from(task.duration_days) as f32 * settings.hours_per_day.max(0.1)
}

fn actual_hours_sum(task: &ProjectTask) -> Option<f32> {
    if task.actual_work.is_empty() {
        return task.actual_hours;
    }
    let total: f32 = task.actual_work.iter().map(|entry| entry.hours.max(0.0)).sum();
    Some(total)
}

/// Forecast work at completion for a task: recorded actual hours plus the
/// remaining work (or remaining duration converted with the project calendar).
/// A task without actuals or remaining-work data keeps its planned work.
fn task_forecast_work_hours(task: &ProjectTask, settings: &ProjectSettings) -> f32 {
    let planned = task_planned_work_hours(task, settings);
    let actual = actual_hours_sum(task).unwrap_or(0.0).max(0.0);
    let hours_per_day = settings.hours_per_day.max(0.1);
    if let Some(remaining) = task
        .remaining_work_hours
        .filter(|value| value.is_finite() && *value >= 0.0)
    {
        return (actual + remaining).max(0.0);
    }
    if let Some(days) = task.remaining_duration_days {
        return (actual + f64::from(days) as f32 * hours_per_day).max(0.0);
    }
    if actual > 0.0 || !task.actual_work.is_empty() {
        let remaining_percent = 100_u16.saturating_sub(u16::from(task.percent_complete.min(100)));
        let remaining = planned * f32::from(remaining_percent) / 100.0;
        return (actual + remaining).max(0.0);
    }
    planned
}

fn task_cost_total(task: &ProjectTask, assignments: &[ResourceAssignment]) -> f64 {
    let assignment_cost: f64 = assignments
        .iter()
        .filter(|assignment| assignment.task_id == task.id)
        .map(|assignment| assignment.cost)
        .sum();
    task.cost
        .unwrap_or(0.0)
        .max(0.0)
        + task.fixed_cost.unwrap_or(0.0).max(0.0)
        + assignment_cost
}

fn time_phased_for_task(
    task: &ProjectTask,
    calendar: &WorkCalendar,
    work_hours: f32,
    cost: f64,
) -> Vec<TimePhasedValue> {
    let dates = calendar.working_dates(task.start_date, task.end_date);
    if dates.is_empty() {
        return Vec::new();
    }
    let per_day_work = work_hours / dates.len() as f32;
    let per_day_cost = cost / dates.len() as f64;
    let mut actual_by_date: HashMap<NaiveDate, f32> = HashMap::new();
    for entry in &task.actual_work {
        *actual_by_date.entry(entry.date).or_insert(0.0) += entry.hours.max(0.0);
    }
    let actual_rate = if work_hours > 0.0 {
        cost / f64::from(work_hours)
    } else {
        0.0
    };
    dates
        .into_iter()
        .map(|date| {
            let actual = actual_by_date.get(&date).copied().unwrap_or(0.0);
            TimePhasedValue {
                date,
                planned_work_hours: per_day_work,
                actual_work_hours: actual,
                planned_cost: per_day_cost,
                earned_cost: 0.0,
                actual_cost: actual as f64 * actual_rate,
            }
        })
        .collect()
}

/// Input for creating one approved baseline revision. Keeping the inputs in a
/// named struct prevents positional mistakes (slot/approver/reason).
pub struct BaselineCapture<'a> {
    pub project: &'a Project,
    pub tasks: &'a [ProjectTask],
    pub resources: &'a [Resource],
    pub assignments: &'a [ResourceAssignment],
    pub slot: u8,
    pub name: Option<String>,
    pub author: String,
    pub reason: String,
    pub approved_by: String,
    pub approver_id: Option<Uuid>,
    pub effective_at: Option<DateTime<Utc>>,
}

/// Create a new approved revision in a baseline slot. A replacement appends a
/// revision (the previous revision stays readable for comparison); rescheduling
/// never calls this function and cannot mutate an existing baseline.
pub fn capture_baseline_revision(
    request: BaselineCapture<'_>,
) -> Result<(ProjectBaselineSlot, BaselineRevision), Vec<TrackingIssue>> {
    let BaselineCapture {
        project,
        tasks,
        resources,
        assignments,
        slot,
        name,
        author,
        reason,
        approved_by,
        approver_id,
        effective_at,
    } = request;
    let mut issues = Vec::new();
    if slot > 10 {
        issues.push(TrackingIssue::new(
            "slot",
            "Baseline slots are Baseline (0) and Baseline1–Baseline10 (1–10).",
        ));
    }
    if author.trim().is_empty() {
        issues.push(TrackingIssue::new("author", "A baseline author is required."));
    }
    if reason.trim().is_empty() {
        issues.push(TrackingIssue::new(
            "reason",
            "An approval reason is required to capture a baseline.",
        ));
    }
    if approved_by.trim().is_empty() {
        issues.push(TrackingIssue::new(
            "approved_by",
            "A named approver is required to capture a baseline.",
        ));
    }
    if !issues.is_empty() {
        return Err(issues);
    }

    let calendar = WorkCalendar::from_settings(&project.settings);
    let resource_by_id: HashMap<Uuid, &Resource> =
        resources.iter().map(|resource| (resource.id, resource)).collect();
    let now = Utc::now();

    let mut baseline_tasks = Vec::with_capacity(tasks.len());
    for task in tasks {
        let work_hours = task_forecast_work_hours(task, &project.settings);
        let cost = task_cost_total(task, assignments);
        let time_phased = time_phased_for_task(
            task,
            &calendar,
            work_hours,
            cost,
        );
        baseline_tasks.push(BaselineTask {
            task_id: task.id,
            name: task.name.clone(),
            wbs: task.wbs.clone(),
            outline_level: task.outline_level,
            start_date: task.start_date,
            end_date: task.end_date,
            duration_days: task.duration_days,
            duration_working_minutes: task.duration_working_minutes,
            work_hours,
            actual_hours: actual_hours_sum(task).unwrap_or(0.0),
            cost,
            percent_complete: task.percent_complete,
            is_summary: task.is_summary,
            is_milestone: task.is_milestone || matches!(task.task_type, TaskType::Milestone),
            time_phased,
        });
    }

    let baseline_assignments = assignments
        .iter()
        .map(|assignment| {
            let resource = resource_by_id.get(&assignment.resource_id);
            BaselineAssignment {
                assignment_id: assignment.id,
                task_id: assignment.task_id,
                resource_id: assignment.resource_id,
                resource_name: resource
                    .map(|value| value.name.clone())
                    .unwrap_or_else(|| assignment.resource_id.to_string()),
                units: assignment.units,
                work_hours: assignment.work_hours,
                cost: assignment.cost,
                start_date: assignment.start_date,
                end_date: assignment.end_date,
                standard_rate: resource.and_then(|value| value.standard_rate),
                overtime_rate: resource.and_then(|value| value.overtime_rate),
            }
        })
        .collect();

    let existing_slot = project.baselines.iter().find(|value| value.slot == slot);
    let previous_revision = existing_slot.and_then(|value| value.latest()).map(|r| r.revision).unwrap_or(0);
    let revision_number = previous_revision + 1;
    let revision = BaselineRevision {
        id: Uuid::new_v4(),
        revision: revision_number,
        author: author.trim().to_string(),
        reason: reason.trim().to_string(),
        approval: BaselineApproval {
            approved: true,
            approved_by: approved_by.trim().to_string(),
            approver_id,
            approved_at: now,
            effective_at: effective_at.unwrap_or(now),
        },
        captured_at: now,
        project_start: project.start_date,
        project_finish: project.end_date.or_else(|| tasks.iter().map(|task| task.end_date).max()),
        currency: project.settings.currency.clone(),
        tasks: baseline_tasks,
        assignments: baseline_assignments,
    };

    let mut slot_value = ProjectBaselineSlot {
        slot,
        name: name
            .or_else(|| existing_slot.map(|value| value.name.clone()))
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| baseline_slot_name(slot)),
        revisions: existing_slot.map(|value| value.revisions.clone()).unwrap_or_default(),
    };
    slot_value.revisions.push(revision.clone());
    Ok((slot_value, revision))
}

/// Validate and apply status-date actuals for one task. Any inconsistent input
/// is returned without mutating the task so the caller can preserve drafts.
pub fn apply_task_tracking(
    project: &Project,
    task: &mut ProjectTask,
    req: &UpdateTaskTrackingRequest,
) -> Result<Vec<TrackingIssue>, Vec<TrackingIssue>> {
    let status_date = req.status_date.or(project.status_date);
    let mut issues = Vec::new();

    let next_actual_start = req.actual_start.clone().unwrap_or(task.actual_start);
    let next_actual_finish = req.actual_finish.clone().unwrap_or(task.actual_finish);
    let next_remaining_duration = req.remaining_duration_days.unwrap_or(task.remaining_duration_days);
    let next_remaining_work = req.remaining_work_hours.unwrap_or(task.remaining_work_hours);
    let next_physical = req.physical_percent_complete.unwrap_or(task.physical_percent_complete);
    let next_percent_work = req.percent_work_complete.unwrap_or(task.percent_work_complete);
    let next_percent_complete = req.percent_complete.unwrap_or(task.percent_complete);
    let next_actual_work = match req.actual_work.clone() {
        Some(mut entries) => {
            // #4533 — manual/imported edits must not erase source-attributed
            // Timeclock entries on the same or other dates. The Timeclock
            // review replaces those by allocation revision instead.
            let incoming_source_ids: HashSet<Uuid> = entries
                .iter()
                .filter_map(|entry| entry.source_allocation_id)
                .collect();
            for existing in &task.actual_work {
                if let Some(allocation_id) = existing.source_allocation_id {
                    if !incoming_source_ids.contains(&allocation_id) {
                        entries.push(*existing);
                    }
                }
            }
            entries
        }
        None => task.actual_work.clone(),
    };
    let next_fixed_cost = req.fixed_cost.unwrap_or(task.fixed_cost);

    if next_percent_complete > 100 {
        issues.push(TrackingIssue::new(
            "percent_complete",
            "Percent complete must be between 0 and 100.",
        ));
    }
    if let Some(value) = next_physical {
        if value > 100 {
            issues.push(TrackingIssue::new(
                "physical_percent_complete",
                "Physical percent complete must be between 0 and 100.",
            ));
        }
    }
    if let Some(value) = next_percent_work {
        if value > 100 {
            issues.push(TrackingIssue::new(
                "percent_work_complete",
                "Percent work complete must be between 0 and 100.",
            ));
        }
    }
    if let Some(value) = next_remaining_work {
        if !value.is_finite() || value < 0.0 {
            issues.push(TrackingIssue::new(
                "remaining_work_hours",
                "Remaining work must be a non-negative number of hours.",
            ));
        }
    }
    if let Some(value) = next_fixed_cost {
        if !value.is_finite() || value < 0.0 {
            issues.push(TrackingIssue::new(
                "fixed_cost",
                "Fixed cost must be a non-negative amount.",
            ));
        }
    }
    if let (Some(start), Some(finish)) = (next_actual_start, next_actual_finish) {
        if finish < start {
            issues.push(TrackingIssue::new(
                "actual_finish",
                "Actual finish cannot be earlier than actual start.",
            ));
        }
    }
    if let Some(status) = status_date {
        if let Some(start) = next_actual_start {
            if start > status {
                issues.push(TrackingIssue::new(
                    "actual_start",
                    format!("Actual start {start} is after the status date {status}."),
                ));
            }
        }
        if let Some(finish) = next_actual_finish {
            if finish > status {
                issues.push(TrackingIssue::new(
                    "actual_finish",
                    format!("Actual finish {finish} is after the status date {status}."),
                ));
            }
        }
        for entry in &next_actual_work {
            if entry.date > status {
                issues.push(TrackingIssue::new(
                    "actual_work",
                    format!(
                        "Actual work on {} is after the status date {status}.",
                        entry.date
                    ),
                ));
            }
        }
    }
    for entry in &next_actual_work {
        if !entry.hours.is_finite() || entry.hours < 0.0 {
            issues.push(TrackingIssue::new(
                "actual_work",
                format!("Actual work on {} must be a non-negative number of hours.", entry.date),
            ));
        }
        // Overtime and uneven shifts are allowed; non-working days do not
        // reject a recorded actual, they are simply kept in the history.
    }
    if next_percent_complete == 100 && next_remaining_work.unwrap_or(0.0) > 0.0 {
        issues.push(TrackingIssue::new(
            "remaining_work_hours",
            "A 100% complete task cannot carry remaining work.",
        ));
    }
    if next_actual_finish.is_some() && next_percent_complete < 100 {
        issues.push(TrackingIssue::new(
            "percent_complete",
            "An actual finish requires percent complete to be 100.",
        ));
    }
    if next_actual_finish.is_some() && next_actual_start.is_none() {
        issues.push(TrackingIssue::new(
            "actual_start",
            "An actual finish requires an actual start date.",
        ));
    }
    if next_percent_complete == 100 && next_remaining_duration.unwrap_or(0) > 0 {
        issues.push(TrackingIssue::new(
            "remaining_duration_days",
            "A 100% complete task cannot carry remaining duration.",
        ));
    }
    if let (Some(duration), Some(work)) = (next_remaining_duration, next_remaining_work) {
        if duration == 0 && work > 0.0 {
            issues.push(TrackingIssue::new(
                "remaining_duration_days",
                "Remaining work cannot be positive when remaining duration is zero.",
            ));
        }
    }
    if next_actual_work.iter().any(|entry| entry.hours > 0.0) && next_actual_start.is_none() {
        issues.push(TrackingIssue::new(
            "actual_start",
            "Actual work requires an actual start date.",
        ));
    }
    if !issues.is_empty() {
        return Err(issues);
    }

    task.actual_start = next_actual_start;
    task.actual_finish = next_actual_finish;
    task.remaining_duration_days = next_remaining_duration;
    task.remaining_work_hours = next_remaining_work;
    task.physical_percent_complete = next_physical;
    task.percent_work_complete = next_percent_work;
    task.percent_complete = next_percent_complete.min(100);
    task.actual_work = next_actual_work;
    if req.actual_work.is_some() {
        task.actual_hours = Some(task.actual_work.iter().map(|entry| entry.hours.max(0.0)).sum());
    } else if let Some(summed) = actual_hours_sum(task) {
        task.actual_hours = Some(summed);
    }
    task.fixed_cost = next_fixed_cost;
    task.status = if task.percent_complete >= 100 {
        TaskStatus::Completed
    } else if task.percent_complete > 0 || task.actual_start.is_some() || task.actual_hours.unwrap_or(0.0) > 0.0 {
        TaskStatus::InProgress
    } else {
        task.status
    };
    task.updated_at = Utc::now();

    let mut notes = Vec::new();
    if let Some(status) = status_date {
        notes.push(TrackingIssue {
            field: "status_date".to_string(),
            message: format!("Actuals recorded at status date {status}."),
        });
    }
    Ok(notes)
}

/// Move the remaining work of incomplete tasks to `move_remaining_to` (or the
/// next working day after the status date). Actual dates, actual work entries
/// and every baseline revision are preserved.
pub fn reschedule_remaining_work(
    project: &Project,
    tasks: &mut [ProjectTask],
    status_date: NaiveDate,
    move_remaining_to: Option<NaiveDate>,
) -> Vec<Uuid> {
    let calendar = WorkCalendar::from_settings(&project.settings);
    let next_after_status = calendar.shift(status_date, 1);
    let target = calendar.snap(move_remaining_to.unwrap_or(next_after_status));
    let hours_per_day = project.settings.hours_per_day.max(0.1);
    let mut changed = Vec::new();

    for task in tasks.iter_mut() {
        if task.percent_complete >= 100 || task.status == TaskStatus::Completed {
            continue;
        }
        if task.is_summary {
            continue;
        }
        let remaining_days = task
            .remaining_duration_days
            .or_else(|| {
                task.remaining_work_hours.map(|hours| {
                    ((hours / hours_per_day).ceil() as u32).max(1)
                })
            })
            .unwrap_or_else(|| {
                let duration = task.duration_days.max(1);
                let remaining_pct = 100u32.saturating_sub(u32::from(task.percent_complete));
                ((duration * remaining_pct + 99) / 100).max(1)
            });
        let start = calendar.snap(target);
        let finish = calendar.shift(start, i64::from(remaining_days.saturating_sub(1)));
        let mut modified = false;
        if task.start_date != start || task.end_date != finish {
            task.start_date = start;
            task.end_date = finish;
            modified = true;
        }
        if task.remaining_duration_days != Some(remaining_days) {
            task.remaining_duration_days = Some(remaining_days);
            modified = true;
        }
        if modified {
            task.updated_at = Utc::now();
            changed.push(task.id);
        }
    }
    changed
}

fn baseline_for_slot<'a>(
    project: &'a Project,
    slot: u8,
) -> Result<&'a ProjectBaselineSlot, String> {
    let baseline = project
        .baselines
        .iter()
        .find(|value| value.slot == slot)
        .ok_or_else(|| format!("No approved baseline in slot {} ({})", slot, baseline_slot_name(slot)))?;
    if baseline.latest().is_none() {
        return Err(format!(
            "Baseline slot {} ({}) has no approved revision",
            slot,
            baseline.name
        ));
    }
    Ok(baseline)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VarianceRow {
    pub task_id: Uuid,
    pub name: String,
    pub wbs: String,
    pub owner: String,
    pub baseline_slot: u8,
    pub baseline_name: String,
    pub baseline_revision: u32,
    pub status_date: Option<NaiveDate>,
    pub baseline_start: NaiveDate,
    pub baseline_finish: NaiveDate,
    pub current_start: NaiveDate,
    pub current_finish: NaiveDate,
    pub start_working_days_delta: i64,
    pub finish_working_days_delta: i64,
    pub duration_days_delta: i64,
    pub baseline_work_hours: f32,
    pub forecast_work_hours: f32,
    pub work_hours_delta: f32,
    pub cost_delta: f64,
    pub completion_delta: i32,
    pub is_milestone: bool,
    pub overdue_milestone: bool,
    pub accountable_owner: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VarianceReport {
    pub project_id: Uuid,
    pub project_name: String,
    pub status_date: Option<NaiveDate>,
    pub baseline_slot: u8,
    pub baseline_slot_name: String,
    pub baseline_name: String,
    pub baseline_revision: u32,
    pub baseline_approved_by: String,
    pub baseline_approved_at: DateTime<Utc>,
    pub baseline_reason: String,
    pub currency: String,
    /// The baseline's original task count, kept separate from the current
    /// forecast count so added/removed scope is never hidden.
    pub original_task_count: usize,
    pub current_task_count: usize,
    pub rows: Vec<VarianceRow>,
    pub overdue_milestones: Vec<VarianceRow>,
    pub total_start_working_days_delta: i64,
    pub total_finish_working_days_delta: i64,
    pub total_baseline_work_hours: f32,
    pub total_forecast_work_hours: f32,
    pub total_work_hours_delta: f32,
    pub total_cost_delta: f64,
}

fn task_owner(
    task: &ProjectTask,
    resources_by_id: &HashMap<Uuid, &Resource>,
    assignments: &[ResourceAssignment],
) -> String {
    let mut names = Vec::new();
    for assignment in assignments.iter().filter(|value| value.task_id == task.id) {
        if let Some(resource) = resources_by_id.get(&assignment.resource_id) {
            if !names.contains(&resource.name) {
                names.push(resource.name.clone());
            }
        }
    }
    if names.is_empty() {
        for id in &task.assigned_to {
            if let Some(resource) = resources_by_id.get(id) {
                if !names.contains(&resource.name) {
                    names.push(resource.name.clone());
                }
            }
        }
    }
    if names.is_empty() {
        "Unassigned".to_string()
    } else {
        names.join(", ")
    }
}

pub fn calculate_variance(
    project: &Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    assignments: &[ResourceAssignment],
    slot: u8,
) -> Result<VarianceReport, String> {
    let baseline_slot = baseline_for_slot(project, slot)?;
    let revision = baseline_slot
        .latest()
        .ok_or_else(|| "Baseline slot has no approved revision".to_string())?;
    let calendar = WorkCalendar::from_settings(&project.settings);
    let resources_by_id: HashMap<Uuid, &Resource> =
        resources.iter().map(|value| (value.id, value)).collect();
    let current_by_task: HashMap<Uuid, &ProjectTask> =
        tasks.iter().map(|task| (task.id, task)).collect();

    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    let mut total_start_delta = 0_i64;
    let mut total_finish_delta = 0_i64;
    let mut total_baseline_work = 0.0_f32;
    let mut total_forecast_work = 0.0_f32;
    let mut total_work_delta = 0.0_f32;
    let mut total_cost_delta = 0.0_f64;

    let mut push_row = |baseline: Option<&BaselineTask>,
                        current: Option<&ProjectTask>,
                        row_task_id: Uuid| {
        let b_start = baseline.map(|value| value.start_date).or_else(|| current.map(|value| value.start_date));
        let b_finish = baseline.map(|value| value.end_date).or_else(|| current.map(|value| value.end_date));
        let (Some(baseline_start), Some(baseline_finish)) = (b_start, b_finish) else {
            return;
        };
        let current_start = current.map(|value| value.start_date).unwrap_or(baseline_start);
        let current_finish = current.map(|value| value.end_date).unwrap_or(baseline_finish);
        let finish_delta = calendar.signed_working_delta(baseline_finish, current_finish);
        let start_delta = calendar.signed_working_delta(baseline_start, current_start);
        let current_work = current
            .map(|task| task_forecast_work_hours(task, &project.settings))
            .unwrap_or_else(|| baseline.map(|task| task.work_hours).unwrap_or(0.0));
        let baseline_work = baseline.map(|task| task.work_hours).unwrap_or(current_work);
        let current_cost = current
            .map(|task| task_cost_total(task, assignments))
            .unwrap_or_else(|| baseline.map(|task| task.cost).unwrap_or(0.0));
        let baseline_cost = baseline.map(|task| task.cost).unwrap_or(current_cost);
        let is_milestone = current
            .map(|task| task.is_milestone || matches!(task.task_type, TaskType::Milestone))
            .unwrap_or_else(|| baseline.map(|task| task.is_milestone).unwrap_or(false));
        let pct = current.map(|task| task.percent_complete).unwrap_or(0);
        let overdue = is_milestone
            && pct < 100
            && project
                .status_date
                .map(|status| current_finish < status)
                .unwrap_or(false);
        let owner = current
            .map(|task| task_owner(task, &resources_by_id, assignments))
            .unwrap_or_else(|| "Unassigned".to_string());
        let (name, wbs) = match (current, baseline) {
            (Some(task), _) => (task.name.clone(), task.wbs.clone()),
            (None, Some(task)) => (task.name.clone(), task.wbs.clone()),
            _ => (String::new(), String::new()),
        };
        let duration_delta = current
            .map(|task| i64::from(task.duration_days))
            .unwrap_or_else(|| baseline.map(|task| i64::from(task.duration_days)).unwrap_or(0))
            - baseline
                .map(|task| i64::from(task.duration_days))
                .unwrap_or_else(|| current.map(|task| i64::from(task.duration_days)).unwrap_or(0));
        let completion_delta = i32::from(pct) - i32::from(baseline.map(|task| task.percent_complete).unwrap_or(pct));
        let work_delta = current_work - baseline_work;
        let cost_delta = current_cost - baseline_cost;
        total_start_delta += start_delta;
        total_finish_delta += finish_delta;
        total_baseline_work += baseline_work;
        total_forecast_work += current_work;
        total_work_delta += work_delta;
        total_cost_delta += cost_delta;
        rows.push(VarianceRow {
            task_id: row_task_id,
            name,
            wbs,
            owner: owner.clone(),
            baseline_slot: revision_slot(slot),
            baseline_name: baseline_slot.name.clone(),
            baseline_revision: revision.revision,
            status_date: project.status_date,
            baseline_start,
            baseline_finish,
            current_start,
            current_finish,
            start_working_days_delta: start_delta,
            finish_working_days_delta: finish_delta,
            duration_days_delta: duration_delta,
            baseline_work_hours: baseline_work,
            forecast_work_hours: current_work,
            work_hours_delta: work_delta,
            cost_delta,
            completion_delta,
            is_milestone,
            overdue_milestone: overdue,
            accountable_owner: owner,
        });
    };

    // Preserve original baseline order first, then append tasks added later.
    for baseline_task in &revision.tasks {
        seen.insert(baseline_task.task_id);
        push_row(
            Some(baseline_task),
            current_by_task.get(&baseline_task.task_id).copied(),
            baseline_task.task_id,
        );
    }
    for task in tasks {
        if seen.contains(&task.id) {
            continue;
        }
        push_row(None, Some(task), task.id);
    }

    let overdue_milestones = rows
        .iter()
        .filter(|row| row.overdue_milestone)
        .cloned()
        .collect::<Vec<_>>();

    Ok(VarianceReport {
        project_id: project.id,
        project_name: project.name.clone(),
        status_date: project.status_date,
        baseline_slot: slot,
        baseline_slot_name: baseline_slot_name(slot),
        baseline_name: baseline_slot.name.clone(),
        baseline_revision: revision.revision,
        baseline_approved_by: revision.approval.approved_by.clone(),
        baseline_approved_at: revision.approval.approved_at,
        baseline_reason: revision.reason.clone(),
        currency: project.settings.currency.clone(),
        original_task_count: revision.tasks.len(),
        current_task_count: tasks.len(),
        rows,
        overdue_milestones,
        total_start_working_days_delta: total_start_delta,
        total_finish_working_days_delta: total_finish_delta,
        total_baseline_work_hours: total_baseline_work,
        total_forecast_work_hours: total_forecast_work,
        total_work_hours_delta: total_work_delta,
        total_cost_delta: total_cost_delta,
    })
}

fn revision_slot(slot: u8) -> u8 {
    slot
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EarnedValueMetric {
    pub value: Option<f64>,
    pub reason: Option<String>,
}

impl EarnedValueMetric {
    fn defined(value: f64) -> Self {
        if value.is_finite() {
            Self {
                value: Some(value),
                reason: None,
            }
        } else {
            Self {
                value: None,
                reason: Some("Result is not a finite number".to_string()),
            }
        }
    }

    fn undefined(reason: &str) -> Self {
        Self {
            value: None,
            reason: Some(reason.to_string()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EarnedValueCostDetail {
    pub assignment_id: Uuid,
    pub resource_id: Uuid,
    pub resource_name: String,
    pub work_hours: f32,
    pub units: f32,
    pub standard_rate: Option<f64>,
    pub overtime_rate: Option<f64>,
    pub cost: f64,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    /// #4279 — actuals and rates attributed to this assignment for drill-down.
    #[serde(default)]
    pub actual_work_hours: f32,
    #[serde(default)]
    pub overtime_work_hours: f32,
    #[serde(default)]
    pub actual_cost: f64,
    #[serde(default)]
    pub cost_source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EarnedValueRow {
    pub task_id: Uuid,
    pub wbs: String,
    pub name: String,
    pub budget_at_completion: f64,
    pub planned_value: f64,
    pub earned_value: f64,
    pub actual_cost: f64,
    pub schedule_variance: f64,
    pub cost_variance: f64,
    pub physical_percent_complete: f32,
    pub percent_complete: u8,
    pub fixed_cost_accrual: f64,
    pub actual_work_hours: f32,
    pub baseline_work_hours: f32,
    pub work_intervals: Vec<TimePhasedValue>,
    pub cost_details: Vec<EarnedValueCostDetail>,
    pub missing_rate: bool,
    /// #4279 — distinct missing input states ("rate", "currency_mismatch",
    /// "baseline"...) so a known subtotal is never mistaken for a complete one.
    #[serde(default)]
    pub missing_inputs: Vec<String>,
    #[serde(default)]
    pub overtime_hours: f32,
    #[serde(default)]
    pub currency_compatible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EarnedValueWbsPackage {
    pub wbs_prefix: String,
    pub name: String,
    pub budget_at_completion: f64,
    pub planned_value: f64,
    pub earned_value: f64,
    pub actual_cost: f64,
    pub schedule_variance: f64,
    pub cost_variance: f64,
    pub spi: EarnedValueMetric,
    pub cpi: EarnedValueMetric,
    pub leaf_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EarnedValueTotals {
    pub budget_at_completion: f64,
    pub planned_value: f64,
    pub earned_value: f64,
    pub actual_cost: f64,
    pub schedule_variance: f64,
    pub cost_variance: f64,
    pub spi: EarnedValueMetric,
    pub cpi: EarnedValueMetric,
    pub eac: EarnedValueMetric,
    pub etc: EarnedValueMetric,
    pub vac: EarnedValueMetric,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EarnedValueReport {
    pub project_id: Uuid,
    pub project_name: String,
    pub status_date: Option<NaiveDate>,
    /// #4279 — revision of the project snapshot the report was computed from.
    pub project_revision: u64,
    /// #4279 — date the report is as of (status date or resolved fallback).
    pub reporting_date: NaiveDate,
    pub baseline_slot: u8,
    pub baseline_slot_name: String,
    pub baseline_name: String,
    pub baseline_revision: Option<u32>,
    pub baseline_approved_by: Option<String>,
    pub baseline_approved_at: Option<DateTime<Utc>>,
    pub currency: String,
    pub currency_compatible: bool,
    pub method: String,
    pub missing_baseline: bool,
    pub source_completeness: Vec<String>,
    pub warnings: Vec<String>,
    pub totals: EarnedValueTotals,
    pub rows: Vec<EarnedValueRow>,
    pub packages: Vec<EarnedValueWbsPackage>,
    pub cumulative_by_period: Vec<TimePhasedValue>,
    /// Calendar delay in working days, kept distinct from cost-unit schedule variance.
    pub calendar_delay_working_days: i64,
}

fn progress_fraction(task: &ProjectTask) -> f64 {
    let pct = task
        .physical_percent_complete
        .or(task.percent_work_complete)
        .unwrap_or(task.percent_complete);
    (f64::from(pct) / 100.0).clamp(0.0, 1.0)
}

struct RateProfile {
    standard: Option<f64>,
    overtime: Option<f64>,
    missing: bool,
}

fn rate_profile(
    resource_by_id: &HashMap<Uuid, &Resource>,
    assignments: &[ResourceAssignment],
    task_id: Uuid,
) -> RateProfile {
    let mut standard_total = 0.0_f64;
    let mut standard_weight = 0.0_f64;
    let mut overtime_total = 0.0_f64;
    let mut overtime_weight = 0.0_f64;
    let mut missing = false;
    let mut saw_assignment = false;
    for assignment in assignments.iter().filter(|value| value.task_id == task_id) {
        saw_assignment = true;
        let hours = assignment.work_hours.max(0.0) as f64;
        let weight = if hours > 0.0 { hours } else { 1.0 };
        match resource_by_id.get(&assignment.resource_id) {
            Some(resource) => {
                match resource.standard_rate.filter(|rate| rate.is_finite() && *rate >= 0.0) {
                    Some(rate) => {
                        standard_total += rate * weight;
                        standard_weight += weight;
                    }
                    None => missing = true,
                }
                if let Some(rate) = resource
                    .overtime_rate
                    .filter(|rate| rate.is_finite() && *rate >= 0.0)
                {
                    overtime_total += rate * weight;
                    overtime_weight += weight;
                }
            }
            None => missing = true,
        }
    }
    RateProfile {
        standard: (standard_weight > 0.0).then(|| standard_total / standard_weight),
        overtime: (overtime_weight > 0.0).then(|| overtime_total / overtime_weight),
        missing: missing && saw_assignment,
    }
}

struct TaskActuals {
    work_hours: f32,
    overtime_hours: f32,
    labor_cost: f64,
    fixed_cost_accrual: f64,
    cost: f64,
    by_date: BTreeMap<NaiveDate, (f32, f64)>,
    missing_rate: bool,
}

fn compute_task_actuals(
    task: &ProjectTask,
    resource_by_id: &HashMap<Uuid, &Resource>,
    assignments: &[ResourceAssignment],
    status: NaiveDate,
    hours_per_day: f64,
    physical_fraction: f64,
) -> TaskActuals {
    let profile = rate_profile(resource_by_id, assignments, task.id);
    let mut work_hours = 0.0_f32;
    let mut overtime_hours = 0.0_f32;
    let mut labor_cost = 0.0_f64;
    let mut by_date: BTreeMap<NaiveDate, (f32, f64)> = BTreeMap::new();
    let mut rate_missing = false;
    let has_actual_history = !task.actual_work.is_empty() || task.actual_hours.is_some();
    let mut add_entry = |date: NaiveDate, raw_hours: f32| {
        if !raw_hours.is_finite() || raw_hours <= 0.0 {
            return;
        }
        let hours = raw_hours.max(0.0);
        let standard_hours = hours.min(hours_per_day as f32);
        let overtime = (hours - standard_hours).max(0.0);
        let mut cost = 0.0_f64;
        if standard_hours > 0.0 {
            match profile.standard {
                Some(rate) => cost += f64::from(standard_hours) * rate,
                None => rate_missing = true,
            }
        }
        if overtime > 0.0 {
            match profile.overtime.or(profile.standard) {
                Some(rate) => cost += f64::from(overtime) * rate,
                None => rate_missing = true,
            }
        }
        work_hours += hours;
        overtime_hours += overtime;
        labor_cost += cost;
        let slot = by_date.entry(date).or_insert((0.0, 0.0));
        slot.0 += hours;
        slot.1 += cost;
    };
    if !task.actual_work.is_empty() {
        for entry in &task.actual_work {
            if entry.date > status {
                continue;
            }
            add_entry(entry.date, entry.hours);
        }
    } else if let Some(hours) = task.actual_hours {
        let date = task
            .actual_finish
            .or(task.actual_start)
            .unwrap_or(status);
        let date = if date <= status { date } else { status };
        add_entry(date, hours);
    }
    if work_hours <= 0.0 && !has_actual_history {
        let assignment_cost: f64 = assignments
            .iter()
            .filter(|assignment| assignment.task_id == task.id)
            .map(|assignment| assignment.cost.max(0.0))
            .sum();
        let fallback = if assignment_cost > 0.0 {
            assignment_cost * physical_fraction
        } else if let Some(cost) = task.cost.filter(|cost| cost.is_finite() && *cost > 0.0) {
            cost * physical_fraction
        } else {
            0.0
        };
        if fallback > 0.0 {
            labor_cost += fallback;
            let slot = by_date.entry(status).or_insert((0.0, 0.0));
            slot.1 += fallback;
        }
    }
    let fixed_cost = task
        .fixed_cost
        .filter(|cost| cost.is_finite() && *cost >= 0.0)
        .unwrap_or(0.0);
    let fixed_cost_accrual = fixed_cost * physical_fraction;
    if fixed_cost_accrual > 0.0 {
        let accrual_date = task
            .actual_finish
            .filter(|date| *date <= status)
            .unwrap_or(status);
        let slot = by_date.entry(accrual_date).or_insert((0.0, 0.0));
        slot.1 += fixed_cost_accrual;
    }
    let missing_rate = profile.missing
        || rate_missing
        || (work_hours > 0.0 && profile.standard.is_none());
    TaskActuals {
        work_hours,
        overtime_hours,
        labor_cost,
        fixed_cost_accrual,
        cost: labor_cost + fixed_cost_accrual,
        by_date,
        missing_rate,
    }
}

fn merge_work_intervals(
    base: Vec<TimePhasedValue>,
    actuals: &TaskActuals,
    earned_value: f64,
    status: NaiveDate,
) -> Vec<TimePhasedValue> {
    let mut merged: BTreeMap<NaiveDate, TimePhasedValue> = BTreeMap::new();
    for entry in base {
        merged.insert(
            entry.date,
            TimePhasedValue {
                date: entry.date,
                planned_work_hours: entry.planned_work_hours,
                actual_work_hours: 0.0,
                planned_cost: entry.planned_cost,
                earned_cost: 0.0,
                actual_cost: 0.0,
            },
        );
    }
    for (date, (hours, cost)) in &actuals.by_date {
        let slot = merged.entry(*date).or_insert(TimePhasedValue {
            date: *date,
            planned_work_hours: 0.0,
            actual_work_hours: 0.0,
            planned_cost: 0.0,
            earned_cost: 0.0,
            actual_cost: 0.0,
        });
        slot.actual_work_hours += *hours;
        slot.actual_cost += *cost;
    }
    if earned_value != 0.0 || !merged.contains_key(&status) {
        let slot = merged.entry(status).or_insert(TimePhasedValue {
            date: status,
            planned_work_hours: 0.0,
            actual_work_hours: 0.0,
            planned_cost: 0.0,
            earned_cost: 0.0,
            actual_cost: 0.0,
        });
        slot.earned_cost += earned_value;
    }
    merged.into_values().collect()
}

fn prorate_baseline_task(task: &BaselineTask, status: NaiveDate, calendar: &WorkCalendar) -> f64 {
    if status >= task.end_date {
        return task.cost;
    }
    if status < task.start_date {
        return 0.0;
    }
    if !task.time_phased.is_empty() {
        return task
            .time_phased
            .iter()
            .filter(|value| value.date <= status)
            .map(|value| value.planned_cost)
            .sum();
    }
    let total_days = calendar
        .working_dates(task.start_date, task.end_date)
        .len()
        .max(1);
    let elapsed = calendar
        .working_dates(task.start_date, status.min(task.end_date))
        .len();
    task.cost * (elapsed as f64 / total_days as f64)
}

pub fn calculate_earned_value(
    project: &Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    assignments: &[ResourceAssignment],
    slot: u8,
    method: &str,
    status_date_override: Option<NaiveDate>,
) -> EarnedValueReport {
    let status_date = status_date_override.or(project.status_date);
    let calendar = WorkCalendar::from_settings(&project.settings);
    let effective_status = status_date.unwrap_or_else(|| {
        tasks
            .iter()
            .map(|task| task.end_date)
            .max()
            .unwrap_or(project.start_date)
    });
    let slot_value = project.baselines.iter().find(|value| value.slot == slot);
    let revision = slot_value.and_then(|value| value.latest());
    let mut warnings = Vec::new();
    let mut source_completeness = Vec::new();
    let method_normalised = match method.trim().to_ascii_lowercase().as_str() {
        "" | "constant_cpi" | "constant-cpi" | "cpi" => "constant_cpi".to_string(),
        other => {
            warnings.push(format!(
                "Earned-value method '{other}' is not supported; constant_cpi was used."
            ));
            "constant_cpi".to_string()
        }
    };
    if status_date.is_none() {
        warnings.push("No project status date was set; the latest forecast finish was used.".to_string());
    }
    source_completeness.push(match status_date {
        Some(value) => format!("Status date: {value}"),
        None => "Status date: missing".to_string(),
    });
    let baseline_present = revision.is_some();
    let currency_compatible = revision
        .map(|value| value.currency == project.settings.currency)
        .unwrap_or(true);
    source_completeness.push(match revision {
        Some(value) => format!(
            "Approved baseline: {} (slot {}, revision {}, approved by {})",
            slot_value.map(|s| s.name.as_str()).unwrap_or("Baseline"),
            slot,
            value.revision,
            value.approval.approved_by
        ),
        None => format!(
            "Approved baseline: missing for slot {} ({})",
            slot,
            baseline_slot_name(slot)
        ),
    });
    source_completeness.push(format!("Currency: {}", project.settings.currency));
    if let Some(value) = revision {
        if !currency_compatible {
            warnings.push(format!(
                "Baseline currency {} differs from project currency {}; baseline amounts are flagged as missing inputs and are not combined with actuals.",
                value.currency, project.settings.currency
            ));
        }
    }
    if !baseline_present {
        warnings.push(
            "No approved baseline is available; planned value and baseline-based figures are incomplete."
                .to_string(),
        );
    }

    let resource_by_id: HashMap<Uuid, &Resource> =
        resources.iter().map(|value| (value.id, value)).collect();
    let current_by_task: HashMap<Uuid, &ProjectTask> =
        tasks.iter().map(|task| (task.id, task)).collect();
    let hours_per_day = f64::from(project.settings.hours_per_day.max(0.1));
    let mut rows = Vec::new();
    let mut seen_tasks = HashSet::new();

    let build_row = |task_id: Uuid,
                         baseline: Option<&BaselineTask>,
                         current: Option<&ProjectTask>| -> Option<EarnedValueRow> {
        let base_task = baseline;
        let current_task = current;
        let (physical_pct, percent_complete, physical_fraction) = match current_task {
            Some(task) => {
                let fraction = progress_fraction(task);
                (
                    (fraction as f32) * 100.0,
                    task.percent_complete,
                    fraction,
                )
            }
            None => {
                let pct = base_task
                    .map(|value| value.percent_complete)
                    .unwrap_or(0);
                (f32::from(pct), pct, (f64::from(pct) / 100.0).clamp(0.0, 1.0))
            }
        };
        let mut missing_inputs = Vec::new();
        if !currency_compatible && base_task.is_some() {
            missing_inputs.push("currency_mismatch".to_string());
        }
        if base_task.is_none() && revision.is_some() {
            missing_inputs.push("baseline".to_string());
        }
        let budget = if !currency_compatible && base_task.is_some() {
            0.0
        } else {
            base_task
                .map(|value| value.cost)
                .or_else(|| current_task.map(|task| task_cost_total(task, assignments)))
                .unwrap_or(0.0)
        };
        let baseline_work = base_task
            .map(|value| value.work_hours)
            .or_else(|| current_task.map(|task| task_forecast_work_hours(task, &project.settings)))
            .unwrap_or(0.0);
        let planned_value = if !currency_compatible && base_task.is_some() {
            0.0
        } else {
            base_task
                .map(|value| prorate_baseline_task(value, effective_status, &calendar))
                .unwrap_or(0.0)
        };
        let earned_value = budget * physical_fraction;
        let actuals = match current_task {
            Some(task) => compute_task_actuals(
                task,
                &resource_by_id,
                assignments,
                effective_status,
                hours_per_day,
                physical_fraction,
            ),
            None => TaskActuals {
                work_hours: 0.0,
                overtime_hours: 0.0,
                labor_cost: 0.0,
                fixed_cost_accrual: 0.0,
                cost: 0.0,
                by_date: BTreeMap::new(),
                missing_rate: false,
            },
        };
        let fixed_cost_accrual = actuals.fixed_cost_accrual;
        let actual_work_hours = actuals.work_hours;
        let actual_cost = actuals.cost;
        let missing_rate = actuals.missing_rate;
        if missing_rate {
            missing_inputs.push("rate".to_string());
        }
        let task_assignments = assignments
            .iter()
            .filter(|assignment| assignment.task_id == task_id)
            .collect::<Vec<_>>();
        let assignment_hours: f64 = task_assignments
            .iter()
            .map(|assignment| assignment.work_hours.max(0.0) as f64)
            .sum();
        let equal_share = if task_assignments.is_empty() {
            0.0
        } else {
            1.0 / task_assignments.len() as f64
        };
        let cost_details = task_assignments
            .iter()
            .map(|assignment| {
                let resource = resource_by_id.get(&assignment.resource_id);
                let share = if assignment_hours > 0.0 {
                    assignment.work_hours.max(0.0) as f64 / assignment_hours
                } else {
                    equal_share
                };
                let standard_rate = resource.and_then(|value| value.standard_rate);
                let cost_source = if assignment.cost > 0.0 {
                    "assignment_cost"
                } else if standard_rate.is_some() {
                    "rate"
                } else {
                    "missing_rate"
                };
                EarnedValueCostDetail {
                    assignment_id: assignment.id,
                    resource_id: assignment.resource_id,
                    resource_name: resource
                        .map(|value| value.name.clone())
                        .unwrap_or_else(|| assignment.resource_id.to_string()),
                    work_hours: assignment.work_hours,
                    units: assignment.units,
                    standard_rate,
                    overtime_rate: resource.and_then(|value| value.overtime_rate),
                    cost: assignment.cost,
                    start_date: assignment.start_date,
                    end_date: assignment.end_date,
                    actual_work_hours: actual_work_hours * share as f32,
                    overtime_work_hours: actuals.overtime_hours * share as f32,
                    actual_cost: actuals.labor_cost * share,
                    cost_source: cost_source.to_string(),
                }
            })
            .collect::<Vec<_>>();
        let base_intervals = base_task
            .map(|value| value.time_phased.clone())
            .or_else(|| {
                current_task.map(|task| {
                    time_phased_for_task(
                        task,
                        &calendar,
                        baseline_work,
                        budget,
                    )
                })
            })
            .unwrap_or_default();
        let work_intervals = merge_work_intervals(
            base_intervals,
            &actuals,
            earned_value,
            effective_status,
        );
        let name = current_task
            .map(|task| task.name.clone())
            .or_else(|| base_task.map(|value| value.name.clone()))
            .unwrap_or_default();
        let wbs = current_task
            .map(|task| task.wbs.clone())
            .or_else(|| base_task.map(|value| value.wbs.clone()))
            .unwrap_or_default();
        Some(EarnedValueRow {
            task_id,
            wbs,
            name,
            budget_at_completion: budget,
            planned_value,
            earned_value,
            actual_cost,
            schedule_variance: earned_value - planned_value,
            cost_variance: earned_value - actual_cost,
            physical_percent_complete: physical_pct,
            percent_complete,
            fixed_cost_accrual,
            actual_work_hours,
            baseline_work_hours: baseline_work,
            work_intervals,
            cost_details,
            missing_rate,
            missing_inputs,
            overtime_hours: actuals.overtime_hours,
            currency_compatible,
        })
    };

    if let Some(value) = revision {
        for baseline_task in &value.tasks {
            if baseline_task.is_summary {
                continue;
            }
            seen_tasks.insert(baseline_task.task_id);
            if let Some(row) = build_row(
                baseline_task.task_id,
                Some(baseline_task),
                current_by_task.get(&baseline_task.task_id).copied(),
            ) {
                rows.push(row);
            }
        }
    }
    for task in tasks {
        if seen_tasks.contains(&task.id) || task.is_summary {
            continue;
        }
        if let Some(row) = build_row(task.id, None, Some(task)) {
            if revision.is_some() {
                warnings.push(format!(
                    "Task {} is not in the approved baseline; earned value uses its current budget.",
                    task.name
                ));
            }
            rows.push(row);
        }
    }

    rows.sort_by(|a, b| a.wbs.cmp(&b.wbs).then_with(|| a.name.cmp(&b.name)));
    for row in rows.iter().filter(|row| row.missing_rate) {
        warnings.push(format!(
            "Task {} has hours with a missing assignment rate; actual cost is a known subtotal and is incomplete.",
            row.name
        ));
    }

    let bac: f64 = rows.iter().map(|row| row.budget_at_completion).sum();
    let pv: f64 = rows.iter().map(|row| row.planned_value).sum();
    let ev: f64 = rows.iter().map(|row| row.earned_value).sum();
    let ac: f64 = rows.iter().map(|row| row.actual_cost).sum();

    let spi = if pv.abs() < f64::EPSILON {
        EarnedValueMetric::undefined("Planned value is zero")
    } else {
        EarnedValueMetric::defined(ev / pv)
    };
    let cpi = if ac.abs() < f64::EPSILON {
        EarnedValueMetric::undefined("Actual cost is zero")
    } else {
        EarnedValueMetric::defined(ev / ac)
    };
    let eac = match cpi.value {
        Some(value) if value > 0.0 => EarnedValueMetric::defined(bac / value),
        Some(_) => EarnedValueMetric::undefined("CPI is zero or negative"),
        None => EarnedValueMetric::undefined(
            cpi.reason.as_deref().unwrap_or("CPI is undefined"),
        ),
    };
    let etc = match (eac.value, ac) {
        (Some(value), cost) => EarnedValueMetric::defined(value - cost),
        (None, _) => EarnedValueMetric::undefined("EAC is undefined"),
    };
    let vac = match eac.value {
        Some(value) => EarnedValueMetric::defined(bac - value),
        None => EarnedValueMetric::undefined("EAC is undefined"),
    };

    // WBS packages aggregate leaf amounts first and calculate indices from
    // those aggregate amounts (never by averaging component ratios).
    let mut package_map: HashMap<String, Vec<&EarnedValueRow>> = HashMap::new();
    for row in &rows {
        let prefix = row
            .wbs
            .split('.')
            .filter(|part| !part.is_empty())
            .next()
            .unwrap_or("?")
            .to_string();
        package_map.entry(prefix).or_default().push(row);
    }
    let mut packages = package_map
        .into_iter()
        .map(|(prefix, package_rows)| {
            let budget: f64 = package_rows.iter().map(|row| row.budget_at_completion).sum();
            let planned: f64 = package_rows.iter().map(|row| row.planned_value).sum();
            let earned: f64 = package_rows.iter().map(|row| row.earned_value).sum();
            let actual: f64 = package_rows.iter().map(|row| row.actual_cost).sum();
            let package_spi = if planned.abs() < f64::EPSILON {
                EarnedValueMetric::undefined("Planned value is zero")
            } else {
                EarnedValueMetric::defined(earned / planned)
            };
            let package_cpi = if actual.abs() < f64::EPSILON {
                EarnedValueMetric::undefined("Actual cost is zero")
            } else {
                EarnedValueMetric::defined(earned / actual)
            };
            EarnedValueWbsPackage {
                wbs_prefix: prefix.clone(),
                name: format!("WBS {prefix}"),
                budget_at_completion: budget,
                planned_value: planned,
                earned_value: earned,
                actual_cost: actual,
                schedule_variance: earned - planned,
                cost_variance: earned - actual,
                spi: package_spi,
                cpi: package_cpi,
                leaf_count: package_rows.len(),
            }
        })
        .collect::<Vec<_>>();
    packages.sort_by(|a, b| a.wbs_prefix.cmp(&b.wbs_prefix));

    let mut period_map: HashMap<NaiveDate, TimePhasedValue> = HashMap::new();
    for row in &rows {
        for entry in &row.work_intervals {
            let slot_entry = period_map
                .entry(entry.date)
                .or_insert(TimePhasedValue {
                    date: entry.date,
                    planned_work_hours: 0.0,
                    actual_work_hours: 0.0,
                    planned_cost: 0.0,
                    earned_cost: 0.0,
                    actual_cost: 0.0,
                });
            slot_entry.planned_work_hours += entry.planned_work_hours;
            slot_entry.actual_work_hours += entry.actual_work_hours;
            slot_entry.planned_cost += entry.planned_cost;
            slot_entry.earned_cost += entry.earned_cost;
            slot_entry.actual_cost += entry.actual_cost;
        }
    }
    let mut cumulative_by_period = period_map.into_values().collect::<Vec<_>>();
    cumulative_by_period.sort_by_key(|value| value.date);
    let mut running_pv = 0.0;
    let mut running_ev = 0.0;
    let mut running_ac = 0.0;
    let mut combined = Vec::new();
    for period in cumulative_by_period {
        running_pv += period.planned_cost;
        running_ev += period.earned_cost;
        running_ac += period.actual_cost;
        combined.push(TimePhasedValue {
            date: period.date,
            planned_work_hours: period.planned_work_hours,
            actual_work_hours: period.actual_work_hours,
            planned_cost: running_pv,
            earned_cost: running_ev,
            actual_cost: running_ac,
        });
    }

    let baseline_finish = revision
        .map(|value| {
            value
                .project_finish
                .unwrap_or_else(|| value.tasks.iter().map(|task| task.end_date).max().unwrap_or(value.project_start))
        })
        .unwrap_or(effective_status);
    let current_finish = tasks
        .iter()
        .map(|task| task.end_date)
        .max()
        .unwrap_or(effective_status);
    let calendar_delay = calendar.signed_working_delta(baseline_finish, current_finish);

    EarnedValueReport {
        project_id: project.id,
        project_name: project.name.clone(),
        status_date,
        project_revision: project.revision,
        reporting_date: effective_status,
        baseline_slot: slot,
        baseline_slot_name: baseline_slot_name(slot),
        baseline_name: slot_value
            .map(|value| value.name.clone())
            .unwrap_or_else(|| baseline_slot_name(slot)),
        baseline_revision: revision.map(|value| value.revision),
        baseline_approved_by: revision.map(|value| value.approval.approved_by.clone()),
        baseline_approved_at: revision.map(|value| value.approval.approved_at),
        currency: project.settings.currency.clone(),
        currency_compatible,
        method: method_normalised,
        missing_baseline: !baseline_present,
        source_completeness,
        warnings,
        totals: EarnedValueTotals {
            budget_at_completion: bac,
            planned_value: pv,
            earned_value: ev,
            actual_cost: ac,
            schedule_variance: ev - pv,
            cost_variance: ev - ac,
            spi,
            cpi,
            eac,
            etc,
            vac,
        },
        rows,
        packages,
        cumulative_by_period: combined,
        calendar_delay_working_days: calendar_delay,
    }
}

pub fn baseline_slots_summary(project: &Project) -> Vec<serde_json::Value> {
    let mut slots = vec![serde_json::json!({
        "slot": 0,
        "name": baseline_slot_name(0),
        "revisions": [],
    })];
    for slot_number in 1..=10 {
        slots.push(serde_json::json!({
            "slot": slot_number,
            "name": baseline_slot_name(slot_number),
            "revisions": [],
        }));
    }
    for existing in &project.baselines {
        if let Some(entry) = slots
            .iter_mut()
            .find(|value| value.get("slot").and_then(|slot| slot.as_u64()) == Some(u64::from(existing.slot)))
        {
            *entry = serde_json::to_value(existing).unwrap_or_else(|_| entry.clone());
        }
    }
    slots
}

#[cfg(test)]
#[path = "tracking_tests.rs"]
mod tracking_tests;
