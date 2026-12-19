//! #4292 — dated resource load used by automatic leveling. The load is built
//! from revision-matched allocations when present, otherwise from task owners,
//! and counts each task/person/day once so duplicate split rows never double
//! effort.

use std::collections::HashMap;

use chrono::NaiveDate;
use uuid::Uuid;

use super::calendar::WorkCalendar;
use super::roster::member_base_capacity;
use super::scheduler::task_work_hours;
use super::types::*;

pub struct LoadItem {
    pub task_id: Uuid,
    pub resource_id: Uuid,
    pub hours_per_day: f32,
    pub days: Vec<NaiveDate>,
}

pub fn working_days(calendar: &WorkCalendar, start: NaiveDate, finish: NaiveDate) -> Vec<NaiveDate> {
    let end = if finish < start { start } else { finish };
    let mut days = Vec::new();
    let mut cursor = start;
    for _ in 0..20_000 {
        if cursor > end {
            break;
        }
        if calendar.is_working(cursor) {
            days.push(cursor);
        }
        match cursor.succ_opt() {
            Some(next) => cursor = next,
            None => break,
        }
    }
    if days.is_empty() {
        days.push(start);
    }
    days
}

fn assignment_hours(assignment: &ProposedAssignment, calendar: &WorkCalendar) -> f32 {
    if assignment.hours.is_finite() && assignment.hours > 0.0 {
        return assignment.hours;
    }
    let mut total = 0.0_f32;
    for interval in &assignment.intervals {
        if interval.hours_per_day.is_finite() && interval.hours_per_day > 0.0 {
            let days = working_days(calendar, interval.start, interval.end);
            total += interval.hours_per_day * days.len().max(1) as f32;
        }
    }
    total
}

pub fn build_load(
    tasks: &[PlanningTask],
    schedule: &ScheduleOutput,
    calendar: &WorkCalendar,
    allocations: Option<&AllocationPlan>,
    overrides: &HashMap<Uuid, Uuid>,
) -> Vec<LoadItem> {
    let entry_by_task: HashMap<Uuid, &TaskScheduleEntry> =
        schedule.tasks.iter().map(|entry| (entry.task_id, entry)).collect();
    let mut items = Vec::new();
    for task in tasks {
        if task.kind != PlanningTaskKind::Work
            || task.percent_complete >= 100
            || task.actual_finish.is_some()
        {
            continue;
        }
        let Some(entry) = entry_by_task.get(&task.id).copied() else {
            continue;
        };
        let duration = task.duration_days.unwrap_or(entry.duration_days.max(1));
        let total_hours = if entry.work_hours > 0.0 {
            entry.work_hours
        } else {
            task_work_hours(task, duration, calendar)
        };
        if !total_hours.is_finite() || total_hours <= 0.0 {
            continue;
        }
        let days = working_days(calendar, entry.early_start, entry.early_finish);
        if let Some(resource_id) = overrides.get(&task.id).copied() {
            items.push(LoadItem {
                task_id: task.id,
                resource_id,
                hours_per_day: total_hours / days.len().max(1) as f32,
                days,
            });
            continue;
        }
        let assignments: Vec<&ProposedAssignment> = allocations
            .map(|plan| {
                plan.assignments
                    .iter()
                    .filter(|assignment| assignment.task_id == task.id)
                    .collect()
            })
            .unwrap_or_default();
        let total_assignment_hours: f32 = assignments
            .iter()
            .map(|assignment| assignment_hours(assignment, calendar))
            .sum();
        let mut pushed = false;
        for assignment in &assignments {
            let hours = assignment_hours(assignment, calendar);
            if hours <= 0.0 {
                continue;
            }
            let share = if total_assignment_hours > 0.0 {
                hours / total_assignment_hours
            } else {
                1.0 / assignments.len().max(1) as f32
            };
            items.push(LoadItem {
                task_id: task.id,
                resource_id: assignment.resource_id,
                hours_per_day: total_hours * share / days.len().max(1) as f32,
                days: days.clone(),
            });
            pushed = true;
        }
        if !pushed {
            if let Some(owner) = task.owner_id {
                items.push(LoadItem {
                    task_id: task.id,
                    resource_id: owner,
                    hours_per_day: total_hours / days.len().max(1) as f32,
                    days,
                });
            }
        }
    }
    items
}

pub fn overload_map(
    items: &[LoadItem],
    roster: Option<&RosterSnapshot>,
    calendar: &WorkCalendar,
    interval_start: Option<NaiveDate>,
    interval_end: Option<NaiveDate>,
) -> (
    HashMap<(Uuid, NaiveDate), f32>,
    HashMap<(Uuid, NaiveDate), f32>,
    f32,
) {
    let members: HashMap<Uuid, &RosterMember> = roster
        .map(|snapshot| snapshot.members.iter().map(|member| (member.id, member)).collect())
        .unwrap_or_default();
    let mut per_task: HashMap<(Uuid, Uuid, NaiveDate), f32> = HashMap::new();
    for item in items {
        for day in &item.days {
            let entry = per_task
                .entry((item.resource_id, item.task_id, *day))
                .or_insert(0.0);
            if item.hours_per_day > *entry {
                *entry = item.hours_per_day;
            }
        }
    }
    let mut allocated: HashMap<(Uuid, NaiveDate), f32> = HashMap::new();
    for ((resource_id, _task_id, day), hours) in per_task {
        *allocated.entry((resource_id, day)).or_insert(0.0) += hours;
    }
    let mut overloads: HashMap<(Uuid, NaiveDate), f32> = HashMap::new();
    let mut total = 0.0_f32;
    for ((resource_id, day), hours) in &allocated {
        if interval_start.map(|start| *day < start).unwrap_or(false) {
            continue;
        }
        if interval_end.map(|end| *day > end).unwrap_or(false) {
            continue;
        }
        let capacity = match members.get(resource_id) {
            Some(member) => member_base_capacity(member, calendar, *day),
            None if roster.is_some() => 0.0,
            None if calendar.is_working(*day) => calendar.hours_per_day,
            None => 0.0,
        };
        let over = (*hours - capacity).max(0.0);
        if over > 0.001 {
            overloads.insert((*resource_id, *day), over);
            total += over;
        }
    }
    (allocated, overloads, total)
}
