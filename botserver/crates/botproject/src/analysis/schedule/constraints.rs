use chrono::NaiveDate;

use crate::types::*;

use super::calendar::WorkCalendar;
use super::{duration_days, finish_offset, EarlyDates};

pub(super) fn conflict(
    task: &ProjectTask,
    code: &str,
    message: String,
    required_date: Option<NaiveDate>,
    limit_date: Option<NaiveDate>,
) -> ScheduleConflict {
    ScheduleConflict {
        task_id: task.id,
        task_name: task.name.clone(),
        code: code.to_string(),
        message,
        required_date,
        limit_date,
    }
}

pub(super) fn push_conflict(
    conflicts: &mut Vec<ScheduleConflict>,
    row: ScheduleConflict,
) {
    if conflicts
        .iter()
        .any(|existing| existing.task_id == row.task_id && existing.code == row.code)
    {
        return;
    }
    conflicts.push(row);
}

pub(super) fn task_mode(task: &ProjectTask) -> TaskMode {
    if let Some(mode) = task.meta.task_mode {
        return mode;
    }
    if task.is_manual == Some(true) {
        TaskMode::Manual
    } else {
        TaskMode::Auto
    }
}

pub(super) fn constraint_type(task: &ProjectTask) -> TaskConstraintType {
    task.meta.constraint_type.unwrap_or_default()
}

pub(super) fn is_completed(task: &ProjectTask) -> bool {
    task.status == TaskStatus::Completed
        || task.percent_complete >= 100
        || task.actual_finish.is_some()
}

pub(super) fn is_started(task: &ProjectTask) -> bool {
    task.percent_complete > 0
        || task.status == TaskStatus::InProgress
        || task.actual_start.is_some()
        || task.actual_finish.is_some()
}

pub(super) fn is_manual_or_completed(task: &ProjectTask) -> bool {
    task_mode(task) == TaskMode::Manual || is_completed(task)
}

pub(super) fn has_explicit_lower_bound(constraint: TaskConstraintType) -> bool {
    matches!(
        constraint,
        TaskConstraintType::StartNoEarlierThan
            | TaskConstraintType::FinishNoEarlierThan
            | TaskConstraintType::MustStartOn
            | TaskConstraintType::MustFinishOn
    )
}

fn requires_date(constraint: TaskConstraintType) -> bool {
    !matches!(
        constraint,
        TaskConstraintType::AsSoonAsPossible | TaskConstraintType::AsLateAsPossible
    )
}

pub(super) fn initial_dates(
    task: &ProjectTask,
    calendar: &WorkCalendar,
    origin: NaiveDate,
    conflicts: &mut Vec<ScheduleConflict>,
) -> EarlyDates {
    let duration = duration_days(task);
    let span = finish_offset(duration);
    let mode = task_mode(task);
    let constraint = constraint_type(task);
    let c_date = task.meta.constraint_date.map(|date| calendar.snap(date));
    if requires_date(constraint) && c_date.is_none() {
        push_conflict(
            conflicts,
            conflict(
                task,
                "CONSTRAINT_DATE_MISSING",
                format!(
                    "Constraint {constraint:?} needs a date; the task is scheduled from its links and project start"
                ),
                None,
                None,
            ),
        );
    }
    let completed = is_completed(task);
    if completed || mode == TaskMode::Manual {
        let start = if completed {
            task.actual_start.unwrap_or(task.start_date)
        } else {
            task.start_date
        };
        let finish = if completed {
            task.actual_finish.unwrap_or_else(|| {
                if task.end_date >= start {
                    task.end_date
                } else {
                    calendar.shift(start, span)
                }
            })
        } else if task.end_date >= start {
            task.end_date
        } else {
            calendar.shift(start, span)
        };
        if mode == TaskMode::Manual && !matches!(constraint, TaskConstraintType::AsSoonAsPossible)
        {
            push_conflict(
                conflicts,
                conflict(
                    task,
                    "MANUAL_WITH_CONSTRAINT",
                    "A manual task preserves its stored dates; its constraint type is not applied"
                        .to_string(),
                    task.meta.constraint_date,
                    None,
                ),
            );
        }
        if mode == TaskMode::Manual && !task.dependencies.is_empty() {
            push_conflict(
                conflicts,
                conflict(
                    task,
                    "MANUAL_WITH_LINK",
                    "A manual task preserves its stored dates; dependency links do not move it"
                        .to_string(),
                    None,
                    None,
                ),
            );
        }
        return EarlyDates {
            early_start: start,
            early_finish: finish,
            duration,
            fixed: true,
            constraint,
            constraint_date: c_date,
            deadline: task.meta.deadline,
        };
    }

    let mut start = origin;
    let mut fixed = false;
    match constraint {
        TaskConstraintType::AsSoonAsPossible | TaskConstraintType::AsLateAsPossible => {}
        TaskConstraintType::StartNoEarlierThan => {
            if let Some(date) = c_date {
                start = origin.max(date);
            }
        }
        TaskConstraintType::FinishNoEarlierThan => {
            if let Some(date) = c_date {
                start = origin.max(calendar.shift(date, -span));
            }
        }
        TaskConstraintType::StartNoLaterThan | TaskConstraintType::FinishNoLaterThan => {}
        TaskConstraintType::MustStartOn => {
            if let Some(date) = c_date {
                start = date;
                fixed = true;
            }
        }
        TaskConstraintType::MustFinishOn => {
            if let Some(date) = c_date {
                start = calendar.shift(date, -span);
                fixed = true;
            }
        }
    }
    if is_started(task) {
        let started_at = task.actual_start.unwrap_or(task.start_date);
        if start < started_at {
            start = started_at;
        }
    }
    if !fixed {
        start = calendar.snap(start);
    }
    EarlyDates {
        early_start: start,
        early_finish: calendar.shift(start, span),
        duration,
        fixed,
        constraint,
        constraint_date: c_date,
        deadline: task.meta.deadline,
    }
}

pub(super) fn check_constraint_conflicts(
    task: &ProjectTask,
    dates: &EarlyDates,
    conflicts: &mut Vec<ScheduleConflict>,
) {
    if !dates.fixed {
        match dates.constraint {
            TaskConstraintType::StartNoLaterThan | TaskConstraintType::MustStartOn => {
                if let Some(date) = dates.constraint_date {
                    if dates.early_start > date {
                        push_conflict(
                            conflicts,
                            conflict(
                                task,
                                "START_NO_LATER_CONFLICT",
                                format!(
                                    "Start {} exceeds the latest start constraint {}",
                                    dates.early_start, date
                                ),
                                Some(dates.early_start),
                                Some(date),
                            ),
                        );
                    }
                }
            }
            TaskConstraintType::FinishNoLaterThan | TaskConstraintType::MustFinishOn => {
                if let Some(date) = dates.constraint_date {
                    if dates.early_finish > date {
                        push_conflict(
                            conflicts,
                            conflict(
                                task,
                                "FINISH_NO_LATER_CONFLICT",
                                format!(
                                    "Finish {} exceeds the latest finish constraint {}",
                                    dates.early_finish, date
                                ),
                                Some(dates.early_finish),
                                Some(date),
                            ),
                        );
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(deadline) = dates.deadline {
        if dates.early_finish > deadline {
            push_conflict(
                conflicts,
                conflict(
                    task,
                    "DEADLINE_MISSED",
                    format!(
                        "Task finishes {} after its deadline {}",
                        dates.early_finish, deadline
                    ),
                    Some(dates.early_finish),
                    Some(deadline),
                ),
            );
        }
    }
}

pub(super) fn late_bound_finish(
    task: &ProjectTask,
    duration: u32,
    calendar: &WorkCalendar,
    target_finish: NaiveDate,
) -> NaiveDate {
    let mut bound = target_finish;
    let constraint = constraint_type(task);
    if let Some(raw) = task.meta.constraint_date {
        let date = calendar.snap(raw);
        match constraint {
            TaskConstraintType::FinishNoLaterThan | TaskConstraintType::MustFinishOn => {
                bound = bound.min(date);
            }
            TaskConstraintType::StartNoLaterThan | TaskConstraintType::MustStartOn => {
                bound = bound.min(calendar.shift(date, finish_offset(duration)));
            }
            _ => {}
        }
    }
    if let Some(deadline) = task.meta.deadline {
        bound = bound.min(deadline);
    }
    bound
}


