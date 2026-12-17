//! #4290 — resource-constrained finish and overload profile.

use std::collections::HashMap;

use chrono::NaiveDate;
use uuid::Uuid;

use super::super::super::calendar::WorkCalendar;
use super::super::super::scheduler::round2;
use super::super::super::types::*;
use super::super::capacity::{
    add_assignment_workload, member_base_capacity, working_days_between,
};
use super::support::{is_runnable, required_hours, unique_members, EPSILON};

pub(in super::super) fn resource_profile_finish_impl(
    tasks: &[PlanningTask],
    entries: &[TaskScheduleEntry],
    roster: Option<&RosterSnapshot>,
    calendar: &WorkCalendar,
    allocations: Option<&AllocationPlan>,
) -> (Option<NaiveDate>, f32) {
    let Some(snapshot) = roster else {
        return (None, 0.0);
    };
    let members = unique_members(snapshot);
    if members.is_empty() {
        return (None, 0.0);
    }
    let entry_by_task: HashMap<Uuid, &TaskScheduleEntry> =
        entries.iter().map(|entry| (entry.task_id, entry)).collect();
    let member_by_id: HashMap<Uuid, &RosterMember> = members
        .iter()
        .map(|member| (member.id, *member))
        .collect();
    let mut workload: HashMap<(Uuid, NaiveDate), f32> = HashMap::new();
    let assignments: Vec<ProposedAssignment> = allocations
        .map(|plan| plan.assignments.clone())
        .unwrap_or_default();
    if !assignments.is_empty() {
        for assignment in &assignments {
            let member = member_by_id.get(&assignment.resource_id).copied();
            add_assignment_workload(assignment, member, calendar, &mut workload);
        }
    } else {
        for task in tasks.iter().filter(|task| is_runnable(task)) {
            let Some(entry) = entry_by_task.get(&task.id).copied() else {
                continue;
            };
            let Some(owner) = task.owner_id else {
                continue;
            };
            let Some(member) = member_by_id.get(&owner).copied() else {
                continue;
            };
            let days =
                working_days_between(calendar, &[member], entry.early_start, entry.early_finish);
            let hours = required_hours(task, Some(entry), calendar);
            if hours <= 0.0 {
                continue;
            }
            let per_day = hours / days.len().max(1) as f32;
            for day in days {
                *workload.entry((owner, day)).or_insert(0.0) += per_day;
            }
        }
    }
    let mut overload = 0.0_f32;
    let mut total_capacity = 0.0_f32;
    let mut keys: Vec<(Uuid, NaiveDate)> = workload.keys().copied().collect();
    keys.sort();
    for (resource_id, day) in keys {
        let Some(member) = member_by_id.get(&resource_id).copied() else {
            continue;
        };
        let capacity = member_base_capacity(member, calendar, day);
        let allocated = workload.get(&(resource_id, day)).copied().unwrap_or(0.0);
        overload += (allocated - capacity).max(0.0);
        total_capacity += capacity;
    }
    let finish = if overload <= EPSILON {
        entries.iter().map(|entry| entry.early_finish).max()
    } else {
        let average_capacity = if members.is_empty() {
            1.0
        } else {
            (total_capacity / members.len() as f32).max(1.0)
        };
        let extra_days = (overload / average_capacity).ceil() as i64;
        entries
            .iter()
            .map(|entry| entry.early_finish)
            .max()
            .map(|value| calendar.shift(value, extra_days.max(1)))
    };
    (finish, round2(overload))
}
