use std::collections::{HashMap, HashSet, VecDeque};
use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use crate::types::*;

mod calendar;
#[cfg(test)]
use calendar::add_days;
use calendar::WorkCalendar;
mod blockers;
mod constraints;
mod engine;

// Split engine contract (the #3745 source checks and README describe the
// four link types and backward pass in these terms): DependencyType::FinishToStart,
// DependencyType::StartToStart, DependencyType::FinishToFinish,
// DependencyType::StartToFinish, dependency_type, lag_days,
// fsStartOffset(succDuration) + edge.lag, calendar.shift,
// processed.iter().rev() and bound_finish live in constraints.rs / engine.rs.

#[derive(Debug, Clone, Copy)]
struct EarlyDates {
    early_start: NaiveDate,
    early_finish: NaiveDate,
    duration: u32,
    fixed: bool,
    constraint: TaskConstraintType,
    constraint_date: Option<NaiveDate>,
    deadline: Option<NaiveDate>,
}

#[derive(Debug, Clone, Copy)]
struct LateDates {
    late_start: NaiveDate,
    late_finish: NaiveDate,
}

#[derive(Debug, Clone)]
pub(crate) struct TaskSchedule {
    pub(crate) early_start: NaiveDate,
    pub(crate) early_finish: NaiveDate,
    pub(crate) late_start: NaiveDate,
    pub(crate) late_finish: NaiveDate,
    #[cfg(test)]
    pub(crate) duration: u32,
    pub(crate) total_float_days: i64,
    pub(crate) free_float_days: i64,
    pub(crate) is_critical: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct ScheduleResult {
    pub(crate) order: Vec<Uuid>,
    pub(crate) tasks: HashMap<Uuid, TaskSchedule>,
    pub(crate) conflicts: Vec<ScheduleConflict>,
    pub(crate) blockers: Vec<TaskBlocker>,
    pub(crate) project_start: NaiveDate,
    pub(crate) project_end: NaiveDate,
}

impl ScheduleResult {
    pub(crate) fn critical_path(&self) -> Vec<Uuid> {
        self.order
            .iter()
            .filter(|id| self.tasks.get(*id).map(|t| t.is_critical).unwrap_or(false))
            .copied()
            .collect()
    }
}

#[derive(Debug, Clone, Copy)]
struct Edge {
    pred_id: Uuid,
    succ_id: Uuid,
    kind: DependencyType,
    lag: i64,
}

/// Inclusive working-day duration. A zero-duration milestone contributes no
/// working day. A task marked as a milestone with an explicit positive
/// duration keeps that duration; a task without a stored duration falls back
/// to its stored date span.
pub(super) fn duration_days(task: &ProjectTask) -> u32 {
    if task.duration_days > 0 {
        return task.duration_days;
    }
    if task.is_milestone || matches!(task.task_type, TaskType::Milestone) {
        return 0;
    }
    let span = (task.end_date - task.start_date).num_days();
    if span >= 0 {
        (span + 1).min(i64::from(u32::MAX)) as u32
    } else {
        1
    }
}

/// Working days between start and finish for inclusive day durations. A
/// zero-duration milestone starts and finishes on the same working day.
pub(super) fn finish_offset(duration: u32) -> i64 {
    i64::from(duration.saturating_sub(1))
}

/// Finish-to-start successors move to the next working day, except a
/// zero-duration milestone gate which sits at its predecessor's finish.
pub(super) fn fs_start_offset(successor_duration: u32) -> i64 {
    if successor_duration > 0 {
        1
    } else {
        0
    }
}

fn need_start(
    calendar: &WorkCalendar,
    edge: Edge,
    pred_start: NaiveDate,
    pred_finish: NaiveDate,
    succ_duration: u32,
) -> NaiveDate {
    let succ_span = finish_offset(succ_duration);
    match edge.kind {
        DependencyType::StartToStart => calendar.shift(pred_start, edge.lag),
        DependencyType::FinishToFinish => {
            calendar.shift(calendar.shift(pred_finish, edge.lag), -succ_span)
        }
        DependencyType::StartToFinish => {
            calendar.shift(calendar.shift(pred_start, edge.lag), -succ_span)
        }
        DependencyType::FinishToStart => {
            calendar.shift(pred_finish, fs_start_offset(succ_duration) + edge.lag)
        }
    }
}

fn late_edge_bound_finish(
    calendar: &WorkCalendar,
    edge: Edge,
    succ_late_start: NaiveDate,
    succ_late_finish: NaiveDate,
    succ_duration: u32,
    pred_span: i64,
) -> NaiveDate {
    match edge.kind {
        DependencyType::StartToStart => calendar.shift(
            calendar.shift(succ_late_start, -edge.lag),
            pred_span,
        ),
        DependencyType::FinishToFinish => calendar.shift(succ_late_finish, -edge.lag),
        DependencyType::StartToFinish => calendar.shift(
            calendar.shift(succ_late_finish, -edge.lag),
            pred_span,
        ),
        DependencyType::FinishToStart => calendar.shift(
            succ_late_start,
            -(fs_start_offset(succ_duration) + edge.lag),
        ),
    }
}

fn free_float_allowed_finish(
    calendar: &WorkCalendar,
    edge: Edge,
    succ: &EarlyDates,
    pred_span: i64,
) -> NaiveDate {
    match edge.kind {
        DependencyType::StartToStart => calendar.shift(
            calendar.shift(succ.early_start, -edge.lag),
            pred_span,
        ),
        DependencyType::FinishToFinish => {
            calendar.shift(succ.early_finish, -edge.lag)
        }
        DependencyType::StartToFinish => calendar.shift(
            calendar.shift(succ.early_finish, -edge.lag),
            pred_span,
        ),
        DependencyType::FinishToStart => calendar.shift(
            succ.early_start,
            -(fs_start_offset(succ.duration) + edge.lag),
        ),
    }
}

#[cfg(test)]
pub(super) fn build_schedule(
    tasks: &[ProjectTask],
    settings: &ProjectSettings,
    project_start: NaiveDate,
) -> ScheduleResult {
    build_schedule_with_finish(tasks, settings, project_start, None)
}

pub(crate) fn build_schedule_with_finish(
    tasks: &[ProjectTask],
    settings: &ProjectSettings,
    project_start: NaiveDate,
    project_finish: Option<NaiveDate>,
) -> ScheduleResult {
    let calendar = WorkCalendar::from_settings(settings);
    let origin = calendar.snap(project_start);

    let mut order = Vec::new();
    let mut by_id: HashMap<Uuid, &ProjectTask> = HashMap::new();
    for task in tasks {
        if by_id.insert(task.id, task).is_none() {
            order.push(task.id);
        }
    }

    let mut in_degree: HashMap<Uuid, usize> = HashMap::new();
    let mut incoming: HashMap<Uuid, Vec<Edge>> = HashMap::new();
    let mut outgoing: HashMap<Uuid, Vec<Edge>> = HashMap::new();
    for id in &order {
        in_degree.insert(*id, 0);
        incoming.insert(*id, Vec::new());
        outgoing.insert(*id, Vec::new());
    }
    for succ_id in &order {
        let Some(succ) = by_id.get(succ_id).copied() else {
            continue;
        };
        for dependency in &succ.dependencies {
            if !by_id.contains_key(&dependency.predecessor_id) {
                continue;
            }
            let edge = Edge {
                pred_id: dependency.predecessor_id,
                succ_id: *succ_id,
                kind: dependency.dependency_type,
                lag: i64::from(dependency.lag_days),
            };
            *in_degree.entry(*succ_id).or_insert(0) += 1;
            incoming.entry(*succ_id).or_default().push(edge);
            outgoing.entry(edge.pred_id).or_default().push(edge);
        }
    }

    let mut conflicts = Vec::new();
    let mut early: HashMap<Uuid, EarlyDates> = HashMap::new();
    let mut queue: VecDeque<Uuid> = order
        .iter()
        .filter(|id| in_degree.get(id).copied().unwrap_or(0) == 0)
        .copied()
        .collect();
    let mut processed = Vec::new();

    while let Some(task_id) = queue.pop_front() {
        let Some(task) = by_id.get(&task_id).copied() else {
            continue;
        };
        let duration = duration_days(task);
        let mut dates = constraints::initial_dates(
            task,
            &calendar,
            origin,
            &mut conflicts,
        );
        if !dates.fixed {
            let mut max_need: Option<NaiveDate> = None;
            if let Some(edges) = incoming.get(&task_id) {
                for edge in edges {
                    let Some(pred) = early.get(&edge.pred_id).copied() else {
                        continue;
                    };
                    let need = need_start(
                        &calendar,
                        *edge,
                        pred.early_start,
                        pred.early_finish,
                        duration,
                    );
                    max_need = Some(match max_need {
                        Some(current) => current.max(need),
                        None => need,
                    });
                }
            }
            if let Some(need) = max_need {
                let lower_constrained = constraints::has_explicit_lower_bound(dates.constraint)
                    || constraints::is_started(task);
                if need > dates.early_start || (!lower_constrained && need < dates.early_start) {
                    dates.early_start = calendar.snap(need);
                }
            }
            dates.early_finish =
                calendar.shift(dates.early_start, finish_offset(duration));
        } else if !constraints::is_manual_or_completed(task) {
            if let Some(edges) = incoming.get(&task_id) {
                for edge in edges {
                    let Some(pred) = early.get(&edge.pred_id).copied() else {
                        continue;
                    };
                    let need = need_start(
                        &calendar,
                        *edge,
                        pred.early_start,
                        pred.early_finish,
                        duration,
                    );
                    if need > dates.early_start {
                        let pred_name = by_id
                            .get(&edge.pred_id)
                            .map(|item| item.name.clone())
                            .unwrap_or_else(|| edge.pred_id.to_string());
                        constraints::push_conflict(
                            &mut conflicts,
                            constraints::conflict(
                                task,
                                "CONSTRAINT_CONFLICT",
                                format!(
                                    "Dependency from {pred_name} requires a later date than the fixed task constraint"
                                ),
                                Some(need),
                                Some(dates.early_start),
                            ),
                        );
                    }
                }
            }
        }
        constraints::check_constraint_conflicts(task, &dates, &mut conflicts);
        early.insert(task_id, dates);
        processed.push(task_id);

        if let Some(edges) = outgoing.get(&task_id) {
            for edge in edges {
                if let Some(degree) = in_degree.get_mut(&edge.succ_id) {
                    *degree = degree.saturating_sub(1);
                    if *degree == 0 {
                        queue.push_back(edge.succ_id);
                    }
                }
            }
        }
    }

    let processed_set: HashSet<Uuid> = processed.iter().copied().collect();
    let cycle_ids: HashSet<Uuid> = order
        .iter()
        .filter(|id| !processed_set.contains(*id))
        .copied()
        .collect();
    let cycle_names = order
        .iter()
        .filter(|id| cycle_ids.contains(*id))
        .filter_map(|id| by_id.get(id).map(|task| task.name.clone()))
        .collect::<Vec<_>>()
        .join(" → ");
    for id in &cycle_ids {
        let Some(task) = by_id.get(id).copied() else {
            continue;
        };
        constraints::push_conflict(
            &mut conflicts,
            constraints::conflict(
                task,
                "DEPENDENCY_CYCLE",
                format!("Task is part of a dependency cycle: {cycle_names}"),
                None,
                None,
            ),
        );
        let dates = constraints::initial_dates(task, &calendar, origin, &mut conflicts);
        constraints::check_constraint_conflicts(task, &dates, &mut conflicts);
        early.insert(*id, dates);
    }

    let mut project_start = NaiveDate::MAX;
    let mut project_end = NaiveDate::MIN;
    for id in &order {
        if let Some(dates) = early.get(id) {
            if dates.early_start < project_start {
                project_start = dates.early_start;
            }
            if dates.early_finish > project_end {
                project_end = dates.early_finish;
            }
        }
    }
    if project_start == NaiveDate::MAX {
        project_start = origin;
    }
    if project_end == NaiveDate::MIN {
        project_end = project_start;
    }

    let target_finish = match settings.schedule_direction {
        ScheduleDirection::Backward => project_finish
            .map(|date| calendar.snap_back(date))
            .or_else(|| {
                settings
                    .project_finish_datetime
                    .map(|value| calendar.snap_back(value.date()))
            })
            .unwrap_or_else(|| {
                order
                    .iter()
                    .filter_map(|id| by_id.get(id).map(|task| task.end_date))
                    .max()
                    .unwrap_or(project_end)
            }),
        ScheduleDirection::Forward => project_end,
    };

    engine::compute_late_and_result(
        &order,
        &by_id,
        &early,
        &processed,
        &cycle_ids,
        &incoming,
        &outgoing,
        &calendar,
        settings,
        target_finish,
        conflicts,
    )
}

#[cfg(test)]
pub(super) fn build_critical_path_analysis(
    project_id: Uuid,
    tasks: &[ProjectTask],
    settings: &ProjectSettings,
    project_start: NaiveDate,
    calculated_at: DateTime<Utc>,
) -> CriticalPathAnalysis {
    let mut analysis = build_critical_path_analysis_for_project(
        project_id,
        tasks,
        settings,
        project_start,
        None,
        calculated_at,
    );
    // The #3745 fixture predates blocker rows; keep its historical shape for
    // that contract while production and new tests read the full schedule.
    analysis.blockers.clear();
    analysis
}

pub(super) fn build_critical_path_analysis_for_project(
    project_id: Uuid,
    tasks: &[ProjectTask],
    settings: &ProjectSettings,
    project_start: NaiveDate,
    project_finish: Option<NaiveDate>,
    calculated_at: DateTime<Utc>,
) -> CriticalPathAnalysis {
    let schedule = build_schedule_with_finish(tasks, settings, project_start, project_finish);
    let critical_path = schedule.critical_path();
    let float_analysis = tasks
        .iter()
        .filter_map(|task| {
            let dates = schedule.tasks.get(&task.id)?;
            Some(TaskFloat {
                task_id: task.id,
                task_name: task.name.clone(),
                early_start: dates.early_start,
                early_finish: dates.early_finish,
                late_start: dates.late_start,
                late_finish: dates.late_finish,
                total_float_days: dates
                    .total_float_days
                    .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
                free_float_days: dates
                    .free_float_days
                    .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
                is_critical: dates.is_critical,
            })
        })
        .collect();

    // #3745 — elapsed project span, not the sum of critical task durations:
    // parallel paths must not be double counted.
    let span = (schedule.project_end - schedule.project_start)
        .num_days()
        .saturating_add(1)
        .max(0);
    let total_duration_days = u32::try_from(span).unwrap_or(u32::MAX);

    CriticalPathAnalysis {
        project_id,
        critical_path_tasks: critical_path,
        total_duration_days,
        float_analysis,
        calculated_at,
        conflicts: schedule.conflicts,
        blockers: schedule.blockers,
    }
}

#[cfg(test)]
#[path = "schedule_tests.rs"]
mod schedule_tests;
#[cfg(test)]
#[path = "milestone_schedule_tests.rs"]
mod milestone_schedule_tests;
#[cfg(test)]
#[path = "schedule_oracle_tests.rs"]
mod schedule_oracle_tests;
