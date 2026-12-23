use std::collections::{HashMap, HashSet};
use chrono::NaiveDate;
use uuid::Uuid;

use crate::types::*;

use super::blockers;
use super::calendar::{add_days, WorkCalendar};
use super::constraints;
use super::{
    duration_days, finish_offset, free_float_allowed_finish, late_edge_bound_finish,
    EarlyDates, Edge, LateDates, ScheduleResult, TaskSchedule,
};

fn signed_working_gap(calendar: &WorkCalendar, from: NaiveDate, to: NaiveDate) -> i64 {
    if from == to {
        0
    } else if to > from {
        calendar.count_working_days(from, to)
    } else {
        -calendar.count_working_days(to, from)
    }
}

pub(super) fn compute_late_and_result(
    order: &[Uuid],
    by_id: &HashMap<Uuid, &ProjectTask>,
    early: &HashMap<Uuid, EarlyDates>,
    processed: &[Uuid],
    cycle_ids: &HashSet<Uuid>,
    incoming: &HashMap<Uuid, Vec<Edge>>,
    outgoing: &HashMap<Uuid, Vec<Edge>>,
    calendar: &WorkCalendar,
    settings: &ProjectSettings,
    target_finish: NaiveDate,
    mut conflicts: Vec<ScheduleConflict>,
) -> ScheduleResult {
    let mut late: HashMap<Uuid, LateDates> = HashMap::new();
    for id in order {
        let Some(task) = by_id.get(id).copied() else {
            continue;
        };
        let Some(dates) = early.get(id).copied() else {
            continue;
        };
        if dates.fixed {
            late.insert(
                *id,
                LateDates {
                    late_start: dates.early_start,
                    late_finish: dates.early_finish,
                },
            );
            continue;
        }
        let bound = constraints::late_bound_finish(
            task,
            dates.duration,
            calendar,
            target_finish,
        );
        let late_finish = calendar.snap_back(bound);
        let late_start = calendar.shift(late_finish, -finish_offset(dates.duration));
        late.insert(
            *id,
            LateDates {
                late_start,
                late_finish,
            },
        );
    }

    for succ_id in processed.iter().rev() {
        let Some(succ_late) = late.get(succ_id).copied() else {
            continue;
        };
        let Some(succ_task) = by_id.get(succ_id).copied() else {
            continue;
        };
        // A fixed successor (manual, completed or must-start/finish) keeps its
        // stored date; its dependency conflict is reported on that task and
        // must not tighten its predecessors beyond their own bounds.
        if early.get(succ_id).map(|dates| dates.fixed).unwrap_or(false) {
            continue;
        }
        let succ_duration = duration_days(succ_task);
        let Some(edges) = incoming.get(succ_id) else {
            continue;
        };
        for edge in edges {
            let Some(pred_task) = by_id.get(&edge.pred_id).copied() else {
                continue;
            };
            let Some(pred_early) = early.get(&edge.pred_id).copied() else {
                continue;
            };
            if pred_early.fixed {
                continue;
            }
            let pred_span = finish_offset(duration_days(pred_task));
            let bound_finish = late_edge_bound_finish(
                calendar,
                *edge,
                succ_late.late_start,
                succ_late.late_finish,
                succ_duration,
                pred_span,
            );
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

    let mut scheduled: HashMap<Uuid, EarlyDates> = HashMap::new();
    for id in order {
        let Some(task) = by_id.get(id).copied() else {
            continue;
        };
        let Some(dates) = early.get(id).copied() else {
            continue;
        };
        let Some(late_dates) = late.get(id).copied() else {
            continue;
        };
        let mut chosen = dates;
        let is_alap = dates.constraint == TaskConstraintType::AsLateAsPossible;
        let use_late = !dates.fixed
            && match settings.schedule_direction {
                ScheduleDirection::Backward => true,
                ScheduleDirection::Forward => is_alap,
            };
        if use_late {
            if late_dates.late_start >= dates.early_start {
                chosen.early_start = late_dates.late_start;
                chosen.early_finish = late_dates.late_finish;
            } else {
                let code = if settings.schedule_direction == ScheduleDirection::Backward {
                    "PROJECT_FINISH_CONFLICT"
                } else {
                    "CONSTRAINT_CONFLICT"
                };
                constraints::push_conflict(
                    &mut conflicts,
                    constraints::conflict(
                        task,
                        code,
                        format!(
                            "{} scheduling wants start {}, but links or constraints require {}",
                            if settings.schedule_direction == ScheduleDirection::Backward {
                                "Backward"
                            } else {
                                "As-late-as-possible"
                            },
                            late_dates.late_start,
                            dates.early_start
                        ),
                        Some(dates.early_start),
                        Some(late_dates.late_start),
                    ),
                );
            }
        }
        scheduled.insert(*id, chosen);
    }

    let mut result_tasks: HashMap<Uuid, TaskSchedule> = HashMap::new();
    for id in order {
        let Some(task) = by_id.get(id).copied() else {
            continue;
        };
        let (Some(orig), Some(chosen), Some(late_dates)) = (
            early.get(id),
            scheduled.get(id),
            late.get(id),
        ) else {
            continue;
        };
        let total_float = signed_working_gap(calendar, orig.early_start, late_dates.late_start);
        let mut free_float = total_float;
        if let Some(edges) = outgoing.get(id).filter(|edges| !edges.is_empty()) {
            let mut tightest = i64::MAX;
            let pred_span = finish_offset(chosen.duration);
            for edge in edges {
                let Some(succ) = scheduled.get(&edge.succ_id) else {
                    continue;
                };
                let allowed_finish = free_float_allowed_finish(calendar, *edge, succ, pred_span);
                let gap = signed_working_gap(
                    calendar,
                    add_days(chosen.early_finish, 1),
                    add_days(allowed_finish, 1),
                );
                if gap < tightest {
                    tightest = gap;
                }
            }
            if tightest != i64::MAX {
                free_float = tightest;
            }
        }
        let is_critical = !cycle_ids.contains(id)
            && !constraints::is_manual_or_completed(task)
            && total_float <= 0;
        result_tasks.insert(
            *id,
            TaskSchedule {
                early_start: chosen.early_start,
                early_finish: chosen.early_finish,
                late_start: late_dates.late_start,
                late_finish: late_dates.late_finish,
                #[cfg(test)]
                duration: chosen.duration,
                total_float_days: total_float,
                free_float_days: free_float,
                is_critical,
            },
        );
        if total_float < 0 {
            constraints::push_conflict(
                &mut conflicts,
                constraints::conflict(
                    task,
                    "NEGATIVE_FLOAT",
                    format!(
                        "Total float is negative ({total_float} working day(s)): earliest start {} is after latest allowed start {}",
                        orig.early_start, late_dates.late_start
                    ),
                    Some(orig.early_start),
                    Some(late_dates.late_start),
                ),
            );
        }
    }

    let mut project_start = NaiveDate::MAX;
    let mut project_end = NaiveDate::MIN;
    for id in order {
        if let Some(dates) = scheduled.get(id) {
            if dates.early_start < project_start {
                project_start = dates.early_start;
            }
            if dates.early_finish > project_end {
                project_end = dates.early_finish;
            }
        }
    }
    if project_start == NaiveDate::MAX {
        project_start = target_finish;
    }
    if project_end == NaiveDate::MIN {
        project_end = project_start;
    }

    let blocker_rows = blockers::build_blockers(order, by_id);
    ScheduleResult {
        order: order.to_vec(),
        tasks: result_tasks,
        conflicts,
        blockers: blocker_rows,
        project_start,
        project_end,
    }
}
