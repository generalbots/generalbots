//! #4293 — resource-constrained schedule evaluation for the acceleration
//! simulator. The unchanged plan and every legal alternative are scored by
//! the same forward/backward pass and working calendar.

use std::collections::HashMap;

use chrono::NaiveDate;
use uuid::Uuid;

use crate::analysis::schedule::{build_schedule_with_finish, ScheduleResult};
use crate::types::*;
use crate::work_time::{is_working_day, shift_working_days, working_duration_days};

const MAX_EXTENSIONS: usize = 48;

#[derive(Debug, Clone)]
pub(super) struct Evaluation {
    pub(super) finish: NaiveDate,
    pub(super) schedule: ScheduleResult,
    pub(super) peak_allocated: f64,
    pub(super) peak_capacity: f64,
    pub(super) peak_overload: f64,
    pub(super) peak_resource: Option<Uuid>,
    pub(super) peak_day: Option<NaiveDate>,
    pub(super) cost: f64,
    pub(super) driving_path: Vec<Uuid>,
}

fn fraction_from_units(units: f32, version: Option<u8>, settings: &ProjectSettings) -> f64 {
    if !units.is_finite() || units <= 0.0 {
        return 0.0;
    }
    let ratio = version == Some(1)
        || (version.is_none() && settings.resource_units_version == 0 && units <= 1.0);
    if ratio {
        f64::from(units).clamp(0.0, 100.0)
    } else {
        f64::from(units).clamp(0.0, 10_000.0) / 100.0
    }
}

pub(super) fn resource_fraction(resource: &Resource, settings: &ProjectSettings) -> f64 {
    fraction_from_units(resource.max_units, resource.meta.units_version, settings)
        .max(0.01)
}

fn assignment_fraction(
    assignment: &ResourceAssignment,
    resource: &Resource,
    settings: &ProjectSettings,
) -> f64 {
    let units = fraction_from_units(assignment.units, assignment.meta.units_version, settings);
    let resource_max = resource_fraction(resource, settings);
    if units <= 0.0 {
        resource_max
    } else {
        units.min(resource_max).max(0.01)
    }
}

pub(super) fn is_locked(task: &ProjectTask) -> bool {
    task.percent_complete >= 100
        || task.actual_finish.is_some()
        || task.status == TaskStatus::Completed
        || task.actual_start.is_some()
        || !task.actual_work.is_empty()
}

pub(super) fn snap_forward(settings: &ProjectSettings, mut date: NaiveDate) -> NaiveDate {
    for _ in 0..7320 {
        if is_working_day(settings, date) {
            return date;
        }
        date = match date.succ_opt() {
            Some(next) => next,
            None => return date,
        };
    }
    date
}

pub(super) fn resize_task(task: &mut ProjectTask, settings: &ProjectSettings, duration: u32) {
    task.duration_days = duration.max(1);
    let start = snap_forward(settings, task.start_date);
    task.end_date = shift_working_days(settings, start, i64::from(task.duration_days.saturating_sub(1)));
}

pub(super) fn move_task_to(task: &mut ProjectTask, settings: &ProjectSettings, start: NaiveDate) {
    let snapped = snap_forward(settings, start);
    task.start_date = snapped;
    task.end_date = shift_working_days(
        settings,
        snapped,
        i64::from(task.duration_days.max(1).saturating_sub(1)),
    );
    task.meta.start_datetime = None;
    task.meta.end_datetime = None;
}

fn assignment_count(assignments: &[ResourceAssignment], task_id: Uuid) -> usize {
    assignments
        .iter()
        .filter(|assignment| assignment.task_id == task_id)
        .count()
        .max(1)
}

fn task_work_hours(
    task: &ProjectTask,
    assignment: &ResourceAssignment,
    resource: &Resource,
    settings: &ProjectSettings,
    count: usize,
) -> f64 {
    if assignment.work_hours.is_finite() && assignment.work_hours > 0.0 {
        return f64::from(assignment.work_hours);
    }
    if let Some(hours) = task.estimated_hours {
        if hours.is_finite() && hours > 0.0 {
            return f64::from(hours) / count as f64;
        }
    }
    let hpd = f64::from(settings.hours_per_day.max(0.1));
    let days = f64::from(task.duration_days.max(1));
    days * hpd * assignment_fraction(assignment, resource, settings)
}

fn apply_required_durations(
    tasks: &[ProjectTask],
    resources: &HashMap<Uuid, &Resource>,
    assignments: &[ResourceAssignment],
    settings: &ProjectSettings,
) -> Vec<ProjectTask> {
    let mut out = tasks.to_vec();
    let hpd = f64::from(settings.hours_per_day.max(0.1));
    for task in &mut out {
        if is_locked(task) || task.is_summary || task.is_milestone {
            continue;
        }
        let mut per_resource: HashMap<Uuid, f64> = HashMap::new();
        for assignment in assignments.iter().filter(|a| a.task_id == task.id) {
            let Some(resource) = resources.get(&assignment.resource_id).copied() else {
                continue;
            };
            let count = assignment_count(assignments, task.id);
            let hours = task_work_hours(task, assignment, resource, settings, count);
            *per_resource.entry(assignment.resource_id).or_insert(0.0) += hours;
        }
        let mut required = task.duration_days.max(1);
        for (resource_id, hours) in per_resource {
            let Some(resource) = resources.get(&resource_id).copied() else {
                continue;
            };
            let capacity = hpd * resource_fraction(resource, settings);
            if capacity > 0.0 {
                let days = (hours / capacity).ceil().max(1.0) as u32;
                required = required.max(days);
            }
        }
        if required > task.duration_days {
            resize_task(task, settings, required);
        }
    }
    out
}

fn loads_for(
    tasks: &[ProjectTask],
    schedule: &ScheduleResult,
    resources: &HashMap<Uuid, &Resource>,
    assignments: &[ResourceAssignment],
    settings: &ProjectSettings,
) -> HashMap<(Uuid, NaiveDate), f64> {
    let task_by_id: HashMap<Uuid, &ProjectTask> =
        tasks.iter().map(|task| (task.id, task)).collect();
    let mut loads: HashMap<(Uuid, NaiveDate), f64> = HashMap::new();
    for assignment in assignments {
        let Some(row) = schedule.tasks.get(&assignment.task_id) else {
            continue;
        };
        let Some(resource) = resources.get(&assignment.resource_id).copied() else {
            continue;
        };
        let Some(task) = task_by_id.get(&assignment.task_id).copied() else {
            continue;
        };
        let span_days = working_duration_days(settings, row.early_start, row.early_finish).max(1);
        let count = assignment_count(assignments, assignment.task_id);
        let hours = task_work_hours(task, assignment, resource, settings, count);
        if hours <= 0.0 {
            continue;
        }
        let per_day = hours / f64::from(span_days);
        let mut cursor = row.early_start;
        let mut guard = 0;
        while cursor <= row.early_finish && guard < 3660 {
            if is_working_day(settings, cursor) {
                *loads.entry((assignment.resource_id, cursor)).or_insert(0.0) += per_day;
            }
            cursor = match cursor.succ_opt() {
                Some(next) => next,
                None => break,
            };
            guard += 1;
        }
    }
    loads
}

fn extend_for_overload(
    tasks: &mut [ProjectTask],
    resources: &HashMap<Uuid, &Resource>,
    assignments: &[ResourceAssignment],
    settings: &ProjectSettings,
    schedule: &mut ScheduleResult,
) {
    let hpd = f64::from(settings.hours_per_day.max(0.1));
    for _ in 0..MAX_EXTENSIONS {
        let loads = loads_for(tasks, schedule, resources, assignments, settings);
        let mut overloaded: Vec<(Uuid, NaiveDate, f64)> = loads
            .iter()
            .filter_map(|((resource_id, day), allocated)| {
                let resource = resources.get(resource_id)?;
                let capacity = hpd * resource_fraction(resource, settings);
                if *allocated > capacity + 0.001 {
                    Some((*resource_id, *day, *allocated - capacity))
                } else {
                    None
                }
            })
            .collect();
        if overloaded.is_empty() {
            return;
        }
        overloaded.sort_by(|a, b| {
            a.1.cmp(&b.1)
                .then_with(|| b.2.total_cmp(&a.2))
                .then_with(|| a.0.cmp(&b.0))
        });
        let (resource_id, day, _) = overloaded[0];
        let mut best: Option<(usize, NaiveDate)> = None;
        for assignment in assignments
            .iter()
            .filter(|a| a.resource_id == resource_id)
        {
            let Some(index) = tasks.iter().position(|task| task.id == assignment.task_id) else {
                continue;
            };
            let task = &tasks[index];
            if is_locked(task) || task.is_summary || task.is_milestone {
                continue;
            }
            let Some(row) = schedule.tasks.get(&task.id) else {
                continue;
            };
            if day < row.early_start || day > row.early_finish {
                continue;
            }
            let later = match best {
                None => true,
                Some((_, finish)) => row.early_finish > finish,
            };
            if later {
                best = Some((index, row.early_finish));
            }
        }
        let Some((index, _)) = best else {
            return;
        };
        let next_duration = tasks[index].duration_days.saturating_add(1);
        resize_task(&mut tasks[index], settings, next_duration);
        *schedule = build_schedule_with_finish(tasks, settings, schedule.project_start, None);
    }
}

pub(super) fn evaluate(
    project: &Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    assignments: &[ResourceAssignment],
) -> Evaluation {
    let settings = &project.settings;
    let resource_map: HashMap<Uuid, &Resource> =
        resources.iter().map(|resource| (resource.id, resource)).collect();
    let mut working = apply_required_durations(tasks, &resource_map, assignments, settings);
    let mut schedule = build_schedule_with_finish(&working, settings, project.start_date, None);
    extend_for_overload(&mut working, &resource_map, assignments, settings, &mut schedule);

    let hpd = f64::from(settings.hours_per_day.max(0.1));
    let loads = loads_for(&working, &schedule, &resource_map, assignments, settings);
    let mut peak_allocated = 0.0_f64;
    let mut peak_capacity = 0.0_f64;
    let mut peak_overload = 0.0_f64;
    let mut peak_resource: Option<Uuid> = None;
    let mut peak_day: Option<NaiveDate> = None;
    for ((resource_id, day), allocated) in &loads {
        let Some(resource) = resource_map.get(resource_id).copied() else {
            continue;
        };
        let capacity = hpd * resource_fraction(resource, settings);
        let overload = (allocated - capacity).max(0.0);
        let replace = match (peak_resource, peak_day) {
            (None, _) | (_, None) => true,
            (Some(current_id), Some(current_day)) => {
                overload > peak_overload + 0.0001
                    || ((overload - peak_overload).abs() <= 0.0001
                        && (*allocated > peak_allocated + 0.0001
                            || ((*allocated - peak_allocated).abs() <= 0.0001
                                && (*day < current_day
                                    || (*day == current_day && *resource_id < current_id)))))
            }
        };
        if replace {
            peak_allocated = *allocated;
            peak_capacity = capacity;
            peak_overload = overload;
            peak_resource = Some(*resource_id);
            peak_day = Some(*day);
        }
    }

    let mut cost = 0.0_f64;
    let task_by_id: HashMap<Uuid, &ProjectTask> =
        tasks.iter().map(|task| (task.id, task)).collect();
    for assignment in assignments {
        let Some(resource) = resource_map.get(&assignment.resource_id).copied() else {
            cost += assignment.cost.max(0.0);
            continue;
        };
        let hours = task_by_id
            .get(&assignment.task_id)
            .map(|task| {
                task_work_hours(
                    task,
                    assignment,
                    resource,
                    settings,
                    assignment_count(assignments, assignment.task_id),
                )
            })
            .unwrap_or_else(|| f64::from(assignment.work_hours.max(0.0)));
        match resource.standard_rate {
            Some(rate) if hours > 0.0 => cost += rate.max(0.0) * hours,
            _ => cost += assignment.cost.max(0.0),
        }
    }

    let driving_path = schedule.critical_path();
    let finish = schedule.project_end;
    Evaluation {
        finish,
        schedule,
        peak_allocated,
        peak_capacity,
        peak_overload,
        peak_resource,
        peak_day,
        cost,
        driving_path,
    }
}

pub(super) fn signed_working_days(
    settings: &ProjectSettings,
    from: NaiveDate,
    to: NaiveDate,
) -> i64 {
    if from == to {
        return 0;
    }
    if to > from {
        i64::from(working_duration_days(settings, from, to))
    } else {
        -i64::from(working_duration_days(settings, to, from))
    }
}
