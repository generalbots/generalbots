//! #4290 — deterministic roster allocation engine.
//!
//! Preview only: no personnel record, notification or persisted assignment is
//! written here. Every hard restriction (exclusion, qualification, absence,
//! availability, existing bookings, locked assignments) is applied before
//! ranking; ties break deterministically by continuity, available capacity,
//! authorized cost and finally resource id.

mod profile;
mod support;

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use uuid::Uuid;

use super::super::calendar::WorkCalendar;
use super::super::scheduler::round2;
use super::super::types::*;
use super::capacity::{
    add_assignment_workload, member_base_capacity, member_qualifies, normalize_token,
    task_is_indivisible, working_days_between,
};
use support::{
    add_assignment_hours, build_capacity_table, group_intervals, normalize_owners, ordered_tasks,
    proposal_id, required_hours, role_for_task, role_only_plan, sort_candidates, task_locked,
    unique_members, Candidate, EPSILON,
};

pub(super) use profile::resource_profile_finish_impl;

pub(super) fn allocate_roster_impl(
    tasks: &[PlanningTask],
    entries: &[TaskScheduleEntry],
    calendar: &WorkCalendar,
    roster: Option<&RosterSnapshot>,
    previous: Option<&AllocationPlan>,
    excluded: &[Uuid],
    pinned: &[ProposedAssignment],
    rerun_task_ids: &[Uuid],
    revision: u32,
    headcount_ceiling: Option<u32>,
) -> AllocationPlan {
    let Some(snapshot) = roster else {
        return role_only_plan(tasks, entries, calendar, revision, "no_roster");
    };
    let members = unique_members(snapshot);
    if snapshot.stale {
        return role_only_plan(tasks, entries, calendar, revision, "stale_roster");
    }
    if members.is_empty() {
        return role_only_plan(tasks, entries, calendar, revision, "no_roster");
    }

    let excluded_set: HashSet<Uuid> = excluded
        .iter()
        .copied()
        .chain(members.iter().filter(|member| member.excluded).map(|member| member.id))
        .collect();
    let member_by_id: HashMap<Uuid, &RosterMember> = members
        .iter()
        .map(|member| (member.id, *member))
        .collect();
    let entry_by_task: HashMap<Uuid, &TaskScheduleEntry> =
        entries.iter().map(|entry| (entry.task_id, entry)).collect();
    let ordered = ordered_tasks(tasks, &entry_by_task);
    let mut assignments: Vec<ProposedAssignment> = Vec::new();
    let mut unfilled: Vec<UnfilledWork> = Vec::new();
    let mut workload: HashMap<(Uuid, NaiveDate), f32> = HashMap::new();
    let mut task_hours_done: HashMap<Uuid, f32> = HashMap::new();

    let has_changes = !excluded.is_empty() || !pinned.is_empty() || !rerun_task_ids.is_empty();
    let preserve_mode = previous
        .map(|plan| plan.reason == "allocated")
        .unwrap_or(false)
        && has_changes;
    if !preserve_mode {
        if let Some(plan) = previous.filter(|plan| plan.reason == "allocated") {
            for assignment in &plan.assignments {
                if !assignment.locked && !task_locked(tasks, assignment.task_id) {
                    continue;
                }
                if assignments.iter().any(|existing| existing.id == assignment.id) {
                    continue;
                }
                assignments.push(assignment.clone());
                add_assignment_hours(assignment, &mut task_hours_done);
                let member = member_by_id.get(&assignment.resource_id).copied();
                add_assignment_workload(assignment, member, calendar, &mut workload);
            }
        }
    }
    let mut affected: HashSet<Uuid> = HashSet::new();
    if preserve_mode {
        affected.extend(rerun_task_ids.iter().copied());
        for assignment in pinned {
            affected.insert(assignment.task_id);
        }
        if let Some(plan) = previous {
            for assignment in &plan.assignments {
                if excluded_set.contains(&assignment.resource_id)
                    || !member_by_id.contains_key(&assignment.resource_id)
                {
                    affected.insert(assignment.task_id);
                }
            }
        }
    }

    if preserve_mode {
        if let Some(plan) = previous {
            for assignment in &plan.assignments {
                let protected = assignment.locked || task_locked(tasks, assignment.task_id);
                if affected.contains(&assignment.task_id) && !protected {
                    continue;
                }
                if excluded_set.contains(&assignment.resource_id) && !protected {
                    continue;
                }
                if !member_by_id.contains_key(&assignment.resource_id) && !protected {
                    continue;
                }
                if assignments.iter().any(|existing| existing.id == assignment.id) {
                    continue;
                }
                assignments.push(assignment.clone());
                add_assignment_hours(assignment, &mut task_hours_done);
                let member = member_by_id.get(&assignment.resource_id).copied();
                add_assignment_workload(assignment, member, calendar, &mut workload);
            }
            for item in &plan.unfilled {
                if !affected.contains(&item.task_id) {
                    unfilled.push(item.clone());
                }
            }
        }
    }

    for pin in pinned {
        if !pin.locked && excluded_set.contains(&pin.resource_id) {
            continue;
        }
        if assignments.iter().any(|existing| existing.id == pin.id) {
            continue;
        }
        if assignments
            .iter()
            .any(|existing| existing.task_id == pin.task_id && existing.resource_id == pin.resource_id)
        {
            continue;
        }
        let mut assignment = pin.clone();
        assignment.locked = true;
        assignments.push(assignment.clone());
        add_assignment_hours(&assignment, &mut task_hours_done);
        let member = member_by_id.get(&assignment.resource_id).copied();
        add_assignment_workload(&assignment, member, calendar, &mut workload);
    }

    let seed = format!("allocation:{revision}");
    let mut assigned_headcount: HashSet<Uuid> = assignments
        .iter()
        .map(|assignment| assignment.resource_id)
        .collect();

    for task in &ordered {
        if preserve_mode && !affected.contains(&task.id) {
            continue;
        }
        let entry = entry_by_task.get(&task.id).copied();
        let required = required_hours(task, entry, calendar);
        if required <= 0.0 {
            continue;
        }
        let already = task_hours_done.get(&task.id).copied().unwrap_or(0.0);
        let mut remaining = (required - already).max(0.0);
        if remaining <= EPSILON {
            continue;
        }
        let (start, finish) = match entry {
            Some(item) => (item.early_start, item.early_finish),
            None => (NaiveDate::MAX, NaiveDate::MAX),
        };
        let days = if entry.is_some() {
            working_days_between(calendar, &members, start, finish)
        } else {
            Vec::new()
        };
        let role = role_for_task(task);
        let assignment_start = assignments.len();
        let ceiling_reached = headcount_ceiling
            .map(|limit| assigned_headcount.len() as u32 >= limit)
            .unwrap_or(false);
        let mut eligible: Vec<Candidate> = members
            .iter()
            .filter(|member| !excluded_set.contains(&member.id))
            .filter(|member| member_qualifies(member, task))
            .filter(|member| !ceiling_reached || assigned_headcount.contains(&member.id))
            .map(|member| {
                let available: f32 = days
                    .iter()
                    .map(|day| {
                        let used = workload
                            .get(&(member.id, *day))
                            .copied()
                            .unwrap_or(0.0);
                        (member_base_capacity(member, calendar, *day) - used).max(0.0)
                    })
                    .sum();
                Candidate {
                    member: (*member).clone(),
                    available,
                    rate: member.cost_rate,
                }
            })
            .collect();
        if eligible.is_empty() {
            let assigned_new: f32 = assignments[assignment_start..]
                .iter()
                .map(|assignment| assignment.hours)
                .sum();
            let residual = round2((required - already - assigned_new).max(0.0));
            unfilled.push(UnfilledWork {
                task_id: task.id,
                role_or_skill: role,
                hours: if residual > 0.0 { residual } else { round2(remaining) },
                reason: if ceiling_reached {
                    "headcount_ceiling".to_string()
                } else {
                    "no_qualified_resource".to_string()
                },
            });
            continue;
        }
        sort_candidates(&mut eligible, task);
        let indivisible = task_is_indivisible(task);
        let alternatives_for = |resource_id: Uuid| -> Vec<Uuid> {
            eligible
                .iter()
                .filter(|candidate| candidate.member.id != resource_id)
                .map(|candidate| candidate.member.id)
                .collect()
        };

        if indivisible {
            let chosen = eligible
                .iter()
                .position(|candidate| candidate.available + EPSILON >= remaining);
            if let Some(index) = chosen {
                let candidate = &eligible[index];
                let mut daily: Vec<(NaiveDate, f32)> = Vec::new();
                let mut assigned = 0.0_f32;
                for day in &days {
                    if remaining <= EPSILON {
                        break;
                    }
                    let key = (candidate.member.id, *day);
                    let used = workload.get(&key).copied().unwrap_or(0.0);
                    let available =
                        (member_base_capacity(&candidate.member, calendar, *day) - used).max(0.0);
                    let take = remaining.min(available);
                    if take <= 0.0 {
                        continue;
                    }
                    *workload.entry(key).or_insert(0.0) += take;
                    daily.push((*day, take));
                    assigned += take;
                    remaining = (remaining - take).max(0.0);
                }
                if assigned > 0.0 {
                    assigned_headcount.insert(candidate.member.id);
                    let intervals = group_intervals(&daily, calendar, Some(&candidate.member));
                    assignments.push(ProposedAssignment {
                        id: proposal_id(&seed, task.id, candidate.member.id),
                        task_id: task.id,
                        resource_id: candidate.member.id,
                        owner: true,
                        hours: round2(assigned),
                        units: candidate.member.capacity_percent,
                        intervals,
                        reason: "indivisible task kept on one qualified owner by continuity, available capacity and cost".to_string(),
                        alternatives: alternatives_for(candidate.member.id),
                        locked: false,
                    });
                }
            }
            if remaining > EPSILON {
                let assigned_new: f32 = assignments[assignment_start..]
                    .iter()
                    .map(|assignment| assignment.hours)
                    .sum();
                let residual = round2((required - already - assigned_new).max(0.0));
                unfilled.push(UnfilledWork {
                    task_id: task.id,
                    role_or_skill: role,
                    hours: if residual > 0.0 { residual } else { round2(remaining) },
                    reason: "indivisible_capacity_shortfall".to_string(),
                });
            }
            continue;
        }

        let mut allocations_by_member: Vec<(Uuid, Vec<(NaiveDate, f32)>)> = Vec::new();
        for candidate in &eligible {
            if remaining <= EPSILON {
                break;
            }
            if headcount_ceiling
                .map(|limit| {
                    assigned_headcount.len() as u32 >= limit
                        && !assigned_headcount.contains(&candidate.member.id)
                })
                .unwrap_or(false)
            {
                continue;
            }
            let mut daily: Vec<(NaiveDate, f32)> = Vec::new();
            for day in &days {
                if remaining <= EPSILON {
                    break;
                }
                let key = (candidate.member.id, *day);
                let used = workload.get(&key).copied().unwrap_or(0.0);
                let available =
                    (member_base_capacity(&candidate.member, calendar, *day) - used).max(0.0);
                if available <= EPSILON {
                    continue;
                }
                let take = remaining.min(available);
                if take <= EPSILON {
                    continue;
                }
                *workload.entry(key).or_insert(0.0) += take;
                daily.push((*day, take));
                remaining = (remaining - take).max(0.0);
            }
            if !daily.is_empty() {
                assigned_headcount.insert(candidate.member.id);
                allocations_by_member.push((candidate.member.id, daily));
            }
        }
        for (index, (resource_id, daily)) in allocations_by_member.iter().enumerate() {
            let Some(member) = member_by_id.get(resource_id).copied() else {
                continue;
            };
            let hours: f32 = daily.iter().map(|(_, value)| *value).sum();
            assignments.push(ProposedAssignment {
                id: proposal_id(&seed, task.id, *resource_id),
                task_id: task.id,
                resource_id: *resource_id,
                owner: index == 0,
                hours: round2(hours),
                units: member.capacity_percent,
                intervals: group_intervals(daily, calendar, Some(member)),
                reason: "deterministic match: qualified, ranked by continuity, available capacity and authorized cost".to_string(),
                alternatives: alternatives_for(*resource_id),
                locked: false,
            });
        }
        if remaining > EPSILON {
            let assigned_new: f32 = assignments[assignment_start..]
                .iter()
                .map(|assignment| assignment.hours)
                .sum();
            let residual = round2((required - already - assigned_new).max(0.0));
            unfilled.push(UnfilledWork {
                task_id: task.id,
                role_or_skill: role,
                hours: if residual > 0.0 { residual } else { round2(remaining) },
                reason: "capacity_insufficient".to_string(),
            });
        }
    }

    normalize_owners(&mut assignments, tasks, &excluded_set);
    let task_disciplines: HashSet<String> = tasks
        .iter()
        .flat_map(|task| task.required_disciplines.iter())
        .map(|value| normalize_token(value))
        .filter(|value| !value.is_empty())
        .collect();
    let capacity = build_capacity_table(
        &members,
        calendar,
        &excluded_set,
        &workload,
        &entry_by_task,
        &task_disciplines,
    );
    let total_assigned: f32 = assignments.iter().map(|assignment| assignment.hours).sum();
    let total_unfilled: f32 = unfilled.iter().map(|item| item.hours).sum();
    let mut eligible_ids: HashSet<Uuid> = HashSet::new();
    for member in &members {
        if excluded_set.contains(&member.id)
            || !member.capacity_percent.is_finite()
            || member.capacity_percent <= 0.0
        {
            continue;
        }
        if ordered.is_empty() || ordered.iter().any(|task| member_qualifies(member, task)) {
            eligible_ids.insert(member.id);
        }
    }
    let mut eligible_headcount = eligible_ids.len() as u32;
    if let Some(limit) = headcount_ceiling {
        eligible_headcount = eligible_headcount.min(limit);
    }
    AllocationPlan {
        revision,
        assignments,
        unfilled,
        vacancies: Vec::new(),
        capacity,
        total_assigned_hours: round2(total_assigned),
        total_unfilled_hours: round2(total_unfilled),
        eligible_headcount,
        reason: "allocated".to_string(),
    }
}
