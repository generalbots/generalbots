//! #4290 — shared deterministic roster allocation helpers.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use uuid::Uuid;

use super::super::super::calendar::{add_days, WorkCalendar};
use super::super::super::scheduler::{round2, task_work_hours};
use super::super::super::types::*;
use super::super::super::wbs::stable_uuid;
use super::super::capacity::{
    existing_booking_hours, gross_capacity, is_indivisible_marker, normalize_token, week_start,
};

pub(super) const EPSILON: f32 = 0.0001;

pub(super) fn unique_members(snapshot: &RosterSnapshot) -> Vec<&RosterMember> {
    let mut by_id: HashMap<Uuid, &RosterMember> = HashMap::new();
    for member in &snapshot.members {
        by_id.entry(member.id).or_insert(member);
    }
    let mut members: Vec<&RosterMember> = by_id.into_values().collect();
    members.sort_by_key(|member| member.id);
    members
}

pub(super) fn is_runnable(task: &PlanningTask) -> bool {
    task.kind == PlanningTaskKind::Work
        && task.percent_complete < 100
        && task.actual_finish.is_none()
}

pub(super) fn task_locked(tasks: &[PlanningTask], task_id: Uuid) -> bool {
    tasks
        .iter()
        .find(|task| task.id == task_id)
        .map(|task| task.locked || task.pinned)
        .unwrap_or(false)
}

pub(super) fn ordered_tasks<'a>(
    tasks: &'a [PlanningTask],
    entry_by_task: &HashMap<Uuid, &TaskScheduleEntry>,
) -> Vec<&'a PlanningTask> {
    let mut ordered: Vec<&PlanningTask> = tasks.iter().filter(|task| is_runnable(task)).collect();
    ordered.sort_by(|a, b| {
        let a_start = entry_by_task
            .get(&a.id)
            .map(|entry| entry.early_start)
            .unwrap_or(NaiveDate::MAX);
        let b_start = entry_by_task
            .get(&b.id)
            .map(|entry| entry.early_start)
            .unwrap_or(NaiveDate::MAX);
        a_start
            .cmp(&b_start)
            .then_with(|| a.wbs.cmp(&b.wbs))
            .then_with(|| a.id.cmp(&b.id))
    });
    ordered
}

pub(super) fn required_hours(
    task: &PlanningTask,
    entry: Option<&TaskScheduleEntry>,
    calendar: &WorkCalendar,
) -> f32 {
    let duration = task
        .duration_days
        .or_else(|| entry.map(|item| item.duration_days.max(1)))
        .unwrap_or(1);
    match entry {
        Some(item) if item.work_hours > 0.0 => item.work_hours,
        _ => task_work_hours(task, duration, calendar),
    }
}

pub(super) fn role_for_task(task: &PlanningTask) -> String {
    if let Some(qualification) = task
        .required_qualifications
        .iter()
        .find(|value| !normalize_token(value).is_empty() && !is_indivisible_marker(value))
    {
        return qualification.clone();
    }
    if let Some(discipline) = task
        .required_disciplines
        .iter()
        .find(|value| !normalize_token(value).is_empty() && !is_indivisible_marker(value))
    {
        return discipline.clone();
    }
    task.resource_demand
        .iter()
        .find(|demand| !demand.discipline.trim().is_empty())
        .map(|demand| demand.discipline.clone())
        .unwrap_or_else(|| "qualified".to_string())
}

pub(super) struct Candidate {
    pub(super) member: RosterMember,
    pub(super) available: f32,
    pub(super) rate: Option<f64>,
}

pub(super) fn sort_candidates(candidates: &mut [Candidate], task: &PlanningTask) {
    candidates.sort_by(|a, b| {
        let a_owner = task.owner_id == Some(a.member.id);
        let b_owner = task.owner_id == Some(b.member.id);
        b_owner
            .cmp(&a_owner)
            .then_with(|| {
                b.available
                    .partial_cmp(&a.available)
                    .unwrap_or(Ordering::Equal)
            })
            .then_with(|| match (a.rate, b.rate) {
                (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            })
            .then_with(|| a.member.id.cmp(&b.member.id))
    });
}

pub(super) fn group_intervals(
    daily: &[(NaiveDate, f32)],
    calendar: &WorkCalendar,
    member: Option<&RosterMember>,
) -> Vec<AllocationInterval> {
    let mut out: Vec<AllocationInterval> = Vec::new();
    let mut sorted = daily.to_vec();
    sorted.sort_by_key(|(date, _)| *date);
    let private_calendar = member
        .map(|item| item.private_calendar && !item.availability.is_empty())
        .unwrap_or(false);
    for (date, hours) in sorted {
        if hours <= 0.0 {
            continue;
        }
        let mut merged = false;
        if let Some(last) = out.last_mut() {
            let next = if private_calendar {
                add_days(last.end, 1)
            } else {
                calendar.next_after(last.end)
            };
            if (last.hours_per_day - hours).abs() < 0.005 && next == date {
                last.end = date;
                merged = true;
            }
        }
        if !merged {
            out.push(AllocationInterval {
                start: date,
                end: date,
                hours_per_day: round2(hours),
            });
        }
    }
    out
}

pub(super) fn proposal_id(seed: &str, task_id: Uuid, resource_id: Uuid) -> Uuid {
    stable_uuid(
        seed,
        &format!("assignment:{task_id}:{resource_id}:proposal"),
    )
}

pub(super) fn add_assignment_hours(
    assignment: &ProposedAssignment,
    task_hours_done: &mut HashMap<Uuid, f32>,
) {
    *task_hours_done.entry(assignment.task_id).or_insert(0.0) += assignment.hours;
}

pub(super) fn normalize_owners(
    assignments: &mut [ProposedAssignment],
    tasks: &[PlanningTask],
    excluded_set: &HashSet<Uuid>,
) {
    let task_by_id: HashMap<Uuid, &PlanningTask> =
        tasks.iter().map(|task| (task.id, task)).collect();
    let mut by_task: HashMap<Uuid, Vec<usize>> = HashMap::new();
    for (index, assignment) in assignments.iter().enumerate() {
        by_task.entry(assignment.task_id).or_default().push(index);
    }
    let mut task_ids: Vec<Uuid> = by_task.keys().copied().collect();
    task_ids.sort();
    for task_id in task_ids {
        let Some(indices) = by_task.get(&task_id) else {
            continue;
        };
        let task_owner = task_by_id
            .get(&task_id)
            .and_then(|task| task.owner_id)
            .filter(|owner| {
                indices
                    .iter()
                    .any(|index| assignments[*index].resource_id == *owner)
            });
        let existing_owner = indices
            .iter()
            .filter(|index| assignments[**index].owner)
            .map(|index| assignments[*index].resource_id)
            .min();
        let locked_owner = indices
            .iter()
            .filter(|index| assignments[**index].locked)
            .map(|index| assignments[*index].resource_id)
            .min();
        let first_owner = indices
            .iter()
            .map(|index| assignments[*index].resource_id)
            .min();
        let desired = task_owner
            .filter(|owner| !excluded_set.contains(owner))
            .or(existing_owner)
            .or(locked_owner)
            .or(first_owner);
        for index in indices {
            assignments[*index].owner = Some(assignments[*index].resource_id) == desired;
        }
    }
}

pub(super) fn role_only_plan(
    tasks: &[PlanningTask],
    entries: &[TaskScheduleEntry],
    calendar: &WorkCalendar,
    revision: u32,
    reason: &str,
) -> AllocationPlan {
    let entry_by_task: HashMap<Uuid, &TaskScheduleEntry> =
        entries.iter().map(|entry| (entry.task_id, entry)).collect();
    let mut unfilled = Vec::new();
    for task in ordered_tasks(tasks, &entry_by_task) {
        let entry = entry_by_task.get(&task.id).copied();
        let hours = required_hours(task, entry, calendar);
        if hours <= 0.0 {
            continue;
        }
        let demands: Vec<(String, f32)> = if !task.resource_demand.is_empty() {
            let positive: Vec<&RoleDemand> = task
                .resource_demand
                .iter()
                .filter(|demand| !demand.discipline.trim().is_empty())
                .collect();
            let demand_hours: f32 = positive.iter().map(|demand| demand.hours.max(0.0)).sum();
            if demand_hours > 0.0 {
                positive
                    .iter()
                    .map(|demand| {
                        (
                            demand.discipline.clone(),
                            hours * demand.hours.max(0.0) / demand_hours,
                        )
                    })
                    .collect()
            } else if positive.is_empty() {
                vec![(role_for_task(task), hours)]
            } else {
                let share = hours / positive.len() as f32;
                positive
                    .iter()
                    .map(|demand| (demand.discipline.clone(), share))
                    .collect()
            }
        } else {
            let disciplines: Vec<String> = task
                .required_disciplines
                .iter()
                .filter(|value| {
                    let token = normalize_token(value);
                    !token.is_empty() && !is_indivisible_marker(&token)
                })
                .cloned()
                .collect();
            if disciplines.is_empty() {
                vec![(role_for_task(task), hours)]
            } else {
                let share = hours / disciplines.len() as f32;
                disciplines
                    .into_iter()
                    .map(|discipline| (discipline, share))
                    .collect()
            }
        };
        for (role, role_hours) in demands {
            if role_hours <= 0.0 {
                continue;
            }
            unfilled.push(UnfilledWork {
                task_id: task.id,
                role_or_skill: role,
                hours: round2(role_hours),
                reason: reason.to_string(),
            });
        }
    }
    let total_unfilled = round2(unfilled.iter().map(|item| item.hours).sum());
    AllocationPlan {
        revision,
        assignments: Vec::new(),
        vacancies: unfilled.clone(),
        unfilled,
        capacity: Vec::new(),
        total_assigned_hours: 0.0,
        total_unfilled_hours: total_unfilled,
        eligible_headcount: 0,
        reason: reason.to_string(),
    }
}

fn primary_discipline(member: &RosterMember, task_disciplines: &HashSet<String>) -> String {
    for token in member
        .skills
        .iter()
        .chain(member.qualifications.iter())
    {
        if task_disciplines.contains(&normalize_token(token)) {
            return token.clone();
        }
    }
    if !member.role.trim().is_empty() {
        return member.role.clone();
    }
    member
        .skills
        .first()
        .or_else(|| member.qualifications.first())
        .cloned()
        .unwrap_or_else(|| "unassigned".to_string())
}

pub(super) fn build_capacity_table(
    members: &[&RosterMember],
    calendar: &WorkCalendar,
    excluded_set: &HashSet<Uuid>,
    workload: &HashMap<(Uuid, NaiveDate), f32>,
    entries: &HashMap<Uuid, &TaskScheduleEntry>,
    task_disciplines: &HashSet<String>,
) -> Vec<CapacityCell> {
    let min_start = entries
        .values()
        .map(|entry| entry.early_start)
        .min()
        .unwrap_or_else(|| chrono::Utc::now().date_naive());
    let max_finish = entries
        .values()
        .map(|entry| entry.early_finish)
        .max()
        .unwrap_or(min_start);
    let first_week = week_start(min_start);
    let mut cells = Vec::new();
    for member in members {
        if member.excluded || excluded_set.contains(&member.id) {
            continue;
        }
        let discipline = primary_discipline(member, task_disciplines);
        let mut week = first_week;
        for _ in 0..=800 {
            if week > max_finish {
                break;
            }
            let mut capacity = 0.0_f32;
            let mut booked = 0.0_f32;
            for offset in 0..7 {
                let day = add_days(week, offset);
                capacity += gross_capacity(member, calendar, day);
                booked += existing_booking_hours(member, calendar, day);
                booked += workload.get(&(member.id, day)).copied().unwrap_or(0.0);
            }
            cells.push(CapacityCell {
                resource_id: member.id,
                discipline: discipline.clone(),
                week_start: week,
                capacity_hours: round2(capacity),
                booked_hours: round2(booked),
                remaining_hours: round2((capacity - booked).max(0.0)),
            });
            week = add_days(week, 7);
        }
    }
    cells
}
