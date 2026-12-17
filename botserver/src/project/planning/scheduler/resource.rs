//! #4288 — dependency-only dates stay in the CPM entries; this pass adds the
//! final resource-constrained dates, finish and overload without mutating the
//! dependency-only dates.

use std::collections::HashMap;

use chrono::NaiveDate;
use uuid::Uuid;

use super::super::calendar::WorkCalendar;
use super::super::roster::{
    add_assignment_workload, expand_interval_days, member_base_capacity,
};
use super::super::types::*;
use super::{round2, task_work_hours};

const MAX_DAYS_LOOKAHEAD: usize = 20_000;

pub(super) struct ResourceSchedule {
    pub(super) finish: Option<NaiveDate>,
    pub(super) overload_hours: f32,
    pub(super) task_dates: HashMap<Uuid, (NaiveDate, NaiveDate)>,
}

impl ResourceSchedule {
    fn empty() -> Self {
        Self {
            finish: None,
            overload_hours: 0.0,
            task_dates: HashMap::new(),
        }
    }
}

fn next_civil_day(date: NaiveDate) -> Option<NaiveDate> {
    date.succ_opt()
}

pub(super) fn calculate_resource_schedule(
    tasks: &[PlanningTask],
    entries: &[TaskScheduleEntry],
    calendar: &WorkCalendar,
    roster: Option<&RosterSnapshot>,
    allocations: Option<&AllocationPlan>,
) -> ResourceSchedule {
    let Some(snapshot) = roster else {
        return ResourceSchedule::empty();
    };
    if snapshot.members.is_empty() {
        return ResourceSchedule::empty();
    }
    let members: HashMap<Uuid, &RosterMember> = snapshot
        .members
        .iter()
        .map(|member| (member.id, member))
        .collect();
    let entry_by_task: HashMap<Uuid, &TaskScheduleEntry> =
        entries.iter().map(|entry| (entry.task_id, entry)).collect();
    let mut workload: HashMap<(Uuid, NaiveDate), f32> = HashMap::new();
    let mut task_dates: HashMap<Uuid, (NaiveDate, NaiveDate)> = HashMap::new();

    if let Some(plan) = allocations {
        for assignment in &plan.assignments {
            let member = members.get(&assignment.resource_id).copied();
            add_assignment_workload(assignment, member, calendar, &mut workload);
            let expanded = expand_interval_days(&assignment.intervals, member, calendar);
            if !expanded.is_empty() {
                let start = expanded
                    .iter()
                    .map(|(date, _)| *date)
                    .min()
                    .unwrap_or(assignment.intervals[0].start);
                let finish = expanded
                    .iter()
                    .map(|(date, _)| *date)
                    .max()
                    .unwrap_or(start);
                task_dates
                    .entry(assignment.task_id)
                    .and_modify(|(current_start, current_finish)| {
                        if start < *current_start {
                            *current_start = start;
                        }
                        if finish > *current_finish {
                            *current_finish = finish;
                        }
                    })
                    .or_insert((start, finish));
            }
        }
    }

    let mut ordered: Vec<&PlanningTask> = tasks
        .iter()
        .filter(|task| task.kind == PlanningTaskKind::Work)
        .filter(|task| task.percent_complete < 100 && task.actual_finish.is_none())
        .collect();
    ordered.sort_by_key(|task| {
        let start = entry_by_task
            .get(&task.id)
            .map(|entry| entry.early_start)
            .unwrap_or(NaiveDate::MAX);
        (start, task.wbs.clone(), task.id)
    });

    for task in ordered {
        if task_dates.contains_key(&task.id) {
            continue;
        }
        let Some(entry) = entry_by_task.get(&task.id).copied() else {
            continue;
        };
        let Some(owner) = task.owner_id else {
            continue;
        };
        let Some(member) = members.get(&owner).copied() else {
            continue;
        };
        let hours = if entry.work_hours > 0.0 {
            entry.work_hours
        } else {
            task_work_hours(
                task,
                task.duration_days.unwrap_or(entry.duration_days.max(1)),
                calendar,
            )
        };
        if !hours.is_finite() || hours <= 0.0 {
            continue;
        }
        let planned_days = task
            .duration_days
            .unwrap_or(entry.duration_days)
            .max(1);
        let per_day = (hours / planned_days as f32).max(0.0);
        if per_day <= 0.0 {
            continue;
        }
        let mut candidate = calendar.snap(entry.early_start);
        let mut found: Option<(NaiveDate, NaiveDate)> = None;
        for _ in 0..MAX_DAYS_LOOKAHEAD {
            let mut remaining = hours;
            let mut day = candidate;
            let mut scheduled: Vec<(NaiveDate, f32)> = Vec::new();
            let mut can_start = true;
            for _ in 0..MAX_DAYS_LOOKAHEAD {
                if remaining <= 0.0001 {
                    break;
                }
                let capacity = member_base_capacity(member, calendar, day);
                let used = workload
                    .get(&(owner, day))
                    .copied()
                    .unwrap_or(0.0);
                let available = (capacity - used).max(0.0);
                if available > 0.0001 {
                    let take = remaining.min(available).min(per_day);
                    if take > 0.0001 {
                        scheduled.push((day, take));
                        remaining -= take;
                    }
                } else if scheduled.is_empty() {
                    can_start = false;
                    break;
                }
                match next_civil_day(day) {
                    Some(next) => day = next,
                    None => break,
                }
            }
            if can_start && remaining <= 0.0001 && !scheduled.is_empty() {
                let start = scheduled
                    .first()
                    .map(|(date, _)| *date)
                    .unwrap_or(candidate);
                let finish = scheduled
                    .last()
                    .map(|(date, _)| *date)
                    .unwrap_or(start);
                for (date, hours_on_day) in &scheduled {
                    *workload.entry((owner, *date)).or_insert(0.0) += *hours_on_day;
                }
                found = Some((start, finish));
                break;
            }
            match next_civil_day(candidate) {
                Some(next) => candidate = calendar.snap(next),
                None => break,
            }
        }
        if let Some(dates) = found {
            task_dates.insert(task.id, dates);
        }
    }

    let mut overload = 0.0_f32;
    for ((resource_id, date), hours) in &workload {
        if let Some(member) = members.get(resource_id).copied() {
            let capacity = member_base_capacity(member, calendar, *date);
            overload += (*hours - capacity).max(0.0);
        }
    }
    let finish = task_dates.values().map(|(_, finish)| *finish).max();
    ResourceSchedule {
        finish,
        overload_hours: round2(overload),
        task_dates,
    }
}
