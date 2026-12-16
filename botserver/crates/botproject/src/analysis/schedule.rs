use std::collections::{HashMap, HashSet, VecDeque};
use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use crate::types::*;

mod calendar;
use calendar::{add_days, WorkCalendar};

#[derive(Debug, Clone, Copy)]
struct EarlyDates {
    early_start: NaiveDate,
    early_finish: NaiveDate,
    duration: u32,
}

#[derive(Debug, Clone, Copy)]
struct LateDates {
    late_start: NaiveDate,
    late_finish: NaiveDate,
}

#[derive(Debug, Clone)]
pub(super) struct TaskSchedule {
    early_start: NaiveDate,
    early_finish: NaiveDate,
    late_start: NaiveDate,
    late_finish: NaiveDate,
    total_float_days: i64,
    free_float_days: i64,
    pub(super) is_critical: bool,
}

#[derive(Debug, Clone)]
pub(super) struct ScheduleResult {
    order: Vec<Uuid>,
    pub(super) tasks: HashMap<Uuid, TaskSchedule>,
    project_start: NaiveDate,
    project_end: NaiveDate,
}

impl ScheduleResult {
    pub(super) fn critical_path(&self) -> Vec<Uuid> {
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
fn duration_days(task: &ProjectTask) -> u32 {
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
fn finish_offset(duration: u32) -> i64 {
    i64::from(duration.saturating_sub(1))
}

/// Finish-to-start successors move to the next working day, except a
/// zero-duration milestone gate which sits at its predecessor's finish.
fn fs_start_offset(successor_duration: u32) -> i64 {
    if successor_duration > 0 {
        1
    } else {
        0
    }
}

fn boundary_start(
    calendar: &WorkCalendar,
    origin: NaiveDate,
    stored_start: NaiveDate,
    need_start: Option<NaiveDate>,
) -> NaiveDate {
    let stored = calendar.snap(stored_start).max(origin);
    match need_start {
        Some(need) => calendar.snap(stored.max(need)),
        None => stored,
    }
}

pub(super) fn build_schedule(
    tasks: &[ProjectTask],
    settings: &ProjectSettings,
    project_start: NaiveDate,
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
        early.entry(task_id).or_insert_with(|| {
            let duration = duration_days(task);
            let start = boundary_start(&calendar, origin, task.start_date, None);
            EarlyDates {
                early_start: start,
                early_finish: calendar.shift(start, finish_offset(duration)),
                duration,
            }
        });
        processed.push(task_id);

        let pred = match early.get(&task_id) {
            Some(value) => *value,
            None => continue,
        };
        let edges = outgoing.get(&task_id).cloned().unwrap_or_default();
        for edge in edges {
            let Some(succ_task) = by_id.get(&edge.succ_id).copied() else {
                continue;
            };
            let succ_duration = duration_days(succ_task);
            let succ_span = finish_offset(succ_duration);
            let need_start = match edge.kind {
                DependencyType::StartToStart => calendar.shift(pred.early_start, edge.lag),
                DependencyType::FinishToFinish => {
                    calendar.shift(calendar.shift(pred.early_finish, edge.lag), -succ_span)
                }
                DependencyType::StartToFinish => {
                    calendar.shift(calendar.shift(pred.early_start, edge.lag), -succ_span)
                }
                DependencyType::FinishToStart => calendar.shift(
                    pred.early_finish,
                    fs_start_offset(succ_duration) + edge.lag,
                ),
            };
            let succ_start = boundary_start(
                &calendar,
                origin,
                succ_task.start_date,
                Some(need_start),
            );
            let succ_finish = calendar.shift(succ_start, succ_span);
            let replace = match early.get(&edge.succ_id) {
                None => true,
                Some(current) => {
                    succ_start > current.early_start
                        || (succ_start == current.early_start
                            && succ_finish > current.early_finish)
                }
            };
            if replace {
                early.insert(
                    edge.succ_id,
                    EarlyDates {
                        early_start: succ_start,
                        early_finish: succ_finish,
                        duration: succ_duration,
                    },
                );
            }

            if let Some(degree) = in_degree.get_mut(&edge.succ_id) {
                *degree = degree.saturating_sub(1);
                if *degree == 0 {
                    queue.push_back(edge.succ_id);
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
    for id in &cycle_ids {
        let Some(task) = by_id.get(id).copied() else {
            continue;
        };
        early.entry(*id).or_insert_with(|| {
            let duration = duration_days(task);
            let start = boundary_start(&calendar, origin, task.start_date, None);
            EarlyDates {
                early_start: start,
                early_finish: calendar.shift(start, finish_offset(duration)),
                duration,
            }
        });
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

    let mut late: HashMap<Uuid, LateDates> = HashMap::new();
    for id in &order {
        let Some(task) = by_id.get(id).copied() else {
            continue;
        };
        let duration = duration_days(task);
        late.insert(
            *id,
            LateDates {
                late_finish: project_end,
                late_start: calendar.shift(project_end, -finish_offset(duration)),
            },
        );
    }

    for succ_id in processed.iter().rev() {
        let succ_late = match late.get(succ_id) {
            Some(value) => *value,
            None => continue,
        };
        let edges = incoming.get(succ_id).cloned().unwrap_or_default();
        let Some(succ_task) = by_id.get(succ_id).copied() else {
            continue;
        };
        let succ_duration = duration_days(succ_task);
        for edge in edges {
            let Some(pred_task) = by_id.get(&edge.pred_id).copied() else {
                continue;
            };
            let pred_span = finish_offset(duration_days(pred_task));
            let bound_finish = match edge.kind {
                DependencyType::StartToStart => calendar.shift(
                    calendar.shift(succ_late.late_start, -edge.lag),
                    pred_span,
                ),
                DependencyType::FinishToFinish => {
                    calendar.shift(succ_late.late_finish, -edge.lag)
                }
                DependencyType::StartToFinish => calendar.shift(
                    calendar.shift(succ_late.late_finish, -edge.lag),
                    pred_span,
                ),
                DependencyType::FinishToStart => calendar.shift(
                    succ_late.late_start,
                    -(fs_start_offset(succ_duration) + edge.lag),
                ),
            };
            if let Some(pred_late) = late.get_mut(&edge.pred_id) {
                if bound_finish < pred_late.late_finish {
                    pred_late.late_finish = bound_finish;
                    pred_late.late_start = calendar.shift(bound_finish, -pred_span);
                } else {
                    let candidate_start = calendar.shift(bound_finish, -pred_span);
                    if candidate_start < pred_late.late_start {
                        pred_late.late_start = candidate_start;
                    }
                }
            }
        }
    }

    let mut result: HashMap<Uuid, TaskSchedule> = HashMap::new();
    for id in &order {
        let (Some(dates), Some(late_dates)) = (early.get(id), late.get(id)) else {
            continue;
        };
        let total_float = calendar
            .count_working_days(dates.early_start, late_dates.late_start)
            .max(0);
        let mut free_float = total_float;
        if let Some(edges) = outgoing.get(id).filter(|edges| !edges.is_empty()) {
            let mut tightest = i64::MAX;
            let pred_span = finish_offset(dates.duration);
            for edge in edges {
                let Some(succ) = early.get(&edge.succ_id) else {
                    continue;
                };
                let allowed_finish = match edge.kind {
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
                };
                let gap = calendar.count_working_days(
                    add_days(dates.early_finish, 1),
                    add_days(allowed_finish, 1),
                );
                if gap < tightest {
                    tightest = gap;
                }
            }
            if tightest != i64::MAX {
                free_float = tightest.max(0);
            }
        }

        result.insert(
            *id,
            TaskSchedule {
                early_start: dates.early_start,
                early_finish: dates.early_finish,
                late_start: late_dates.late_start,
                late_finish: late_dates.late_finish,
                total_float_days: total_float,
                free_float_days: free_float,
                is_critical: !cycle_ids.contains(id) && total_float == 0,
            },
        );
    }

    ScheduleResult {
        order,
        tasks: result,
        project_start,
        project_end,
    }
}

pub(super) fn build_critical_path_analysis(
    project_id: Uuid,
    tasks: &[ProjectTask],
    settings: &ProjectSettings,
    project_start: NaiveDate,
    calculated_at: DateTime<Utc>,
) -> CriticalPathAnalysis {
    let schedule = build_schedule(tasks, settings, project_start);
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
    }
}

#[cfg(test)]
#[path = "schedule_tests.rs"]
mod schedule_tests;
#[cfg(test)]
#[path = "milestone_schedule_tests.rs"]
mod milestone_schedule_tests;
