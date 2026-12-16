//! #4290 — deterministic roster allocation. Proposals only: no personnel
//! record, notification or persisted assignment is changed by this module.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use chrono::{Datelike, NaiveDate, Weekday as ChronoWeekday};
use uuid::Uuid;

use super::calendar::{add_days, WorkCalendar};
use super::scheduler::{round2, task_work_hours};
use super::types::*;

pub fn member_base_capacity(member: &RosterMember, calendar: &WorkCalendar, date: NaiveDate) -> f32 {
    if member.excluded || member.capacity_percent <= 0.0 {
        return 0.0;
    }
    if !availability_allows(member, date) {
        return 0.0;
    }
    if member.absences.iter().any(|range| date >= range.start && date <= range.end) {
        return 0.0;
    }
    let base_hours = member.hours_per_day.unwrap_or(calendar.hours_per_day);
    let mut hours = base_hours * member.capacity_percent / 100.0;
    if hours <= 0.0 || !calendar.is_working(date) {
        return 0.0;
    }
    for booking in &member.existing_bookings {
        if date >= booking.start_date && date <= booking.end_date {
            hours -= booking.hours_per_day.max(0.0);
        }
    }
    hours.max(0.0)
}

fn availability_allows(member: &RosterMember, date: NaiveDate) -> bool {
    if member.availability.is_empty() {
        return true;
    }
    member
        .availability
        .iter()
        .any(|range| date >= range.start && date <= range.end)
}

pub fn member_qualifies(member: &RosterMember, task: &PlanningTask) -> bool {
    if member.excluded {
        return false;
    }
    if !task.required_qualifications.is_empty() {
        let has_all = task.required_qualifications.iter().all(|q| {
            let needle = q.to_lowercase();
            member.qualifications.iter().any(|m| m.to_lowercase() == needle)
                || member.skills.iter().any(|m| m.to_lowercase() == needle)
        });
        if !has_all {
            return false;
        }
    }
    if task.required_disciplines.is_empty() {
        return true;
    }
    let member_tokens: Vec<String> = member
        .skills
        .iter()
        .cloned()
        .chain(member.qualifications.iter().cloned())
        .chain(std::iter::once(member.role.clone()))
        .map(|s| s.to_lowercase())
        .collect();
    task.required_disciplines.iter().any(|discipline| {
        let needle = discipline.to_lowercase();
        member_tokens.iter().any(|token| *token == needle || token.contains(&needle) || needle.contains(token))
    })
}

fn task_interval(entry: &TaskScheduleEntry) -> (NaiveDate, NaiveDate) {
    (entry.early_start, entry.early_finish)
}

fn working_days_between(calendar: &WorkCalendar, start: NaiveDate, finish: NaiveDate) -> Vec<NaiveDate> {
    let mut days = Vec::new();
    let mut cursor = start;
    for _ in 0..20_000 {
        if cursor > finish {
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

fn is_runnable(task: &PlanningTask) -> bool {
    task.kind == PlanningTaskKind::Work
        && task.percent_complete < 100
        && task.actual_finish.is_none()
}

struct Candidate {
    member: RosterMember,
    available: f32,
    rate: Option<f64>,
}

fn sort_candidates(candidates: &mut [Candidate], task: &PlanningTask) {
    candidates.sort_by(|a, b| {
        let a_owner = task.owner_id == Some(a.member.id);
        let b_owner = task.owner_id == Some(b.member.id);
        b_owner
            .cmp(&a_owner)
            .then_with(|| b.available.partial_cmp(&a.available).unwrap_or(Ordering::Equal))
            .then_with(|| match (a.rate, b.rate) {
                (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            })
            .then_with(|| a.member.id.cmp(&b.member.id))
    });
}

pub fn allocate_roster(
    tasks: &[PlanningTask],
    entries: &[TaskScheduleEntry],
    calendar: &WorkCalendar,
    roster: Option<&RosterSnapshot>,
    previous: Option<&AllocationPlan>,
    excluded: &[Uuid],
    pinned: &[ProposedAssignment],
    rerun_task_ids: &[Uuid],
    revision: u32,
) -> AllocationPlan {
    let Some(snapshot) = roster else {
        return role_only_plan(tasks, entries, calendar, previous, revision, "no_roster");
    };
    if snapshot.stale {
        return role_only_plan(tasks, entries, calendar, previous, revision, "stale_roster");
    }
    let excluded_set: HashSet<Uuid> = excluded.iter().copied().collect();
    let member_by_id: HashMap<Uuid, &RosterMember> = snapshot
        .members
        .iter()
        .map(|m| (m.id, m))
        .collect();
    let entry_by_task: HashMap<Uuid, &TaskScheduleEntry> =
        entries.iter().map(|e| (e.task_id, e)).collect();
    let mut ordered: Vec<&PlanningTask> = tasks.iter().filter(|t| is_runnable(t)).collect();
    ordered.sort_by_key(|t| {
        let start = entry_by_task.get(&t.id).map(|e| e.early_start).unwrap_or(NaiveDate::MAX);
        (start, t.wbs.clone(), t.id)
    });

    let mut assignments: Vec<ProposedAssignment> = Vec::new();
    let mut unfilled: Vec<UnfilledWork> = Vec::new();
    let mut workload: HashMap<(Uuid, NaiveDate), f32> = HashMap::new();
    let mut task_hours_done: HashMap<Uuid, f32> = HashMap::new();

    // Preserve prior allocations for tasks that were not selected for a rerun.
    if let Some(prev) = previous {
        let rerun: HashSet<Uuid> = rerun_task_ids.iter().copied().collect();
        if !rerun.is_empty() {
            for assignment in &prev.assignments {
                if rerun.contains(&assignment.task_id) {
                    continue;
                }
                if excluded_set.contains(&assignment.resource_id) || assignment.locked {
                    if !assignment.locked {
                        continue;
                    }
                }
                if !member_by_id.contains_key(&assignment.resource_id) && !assignment.locked {
                    continue;
                }
                assignments.push(assignment.clone());
                *task_hours_done.entry(assignment.task_id).or_insert(0.0) += assignment.hours;
                for interval in &assignment.intervals {
                    let mut cursor = interval.start;
                    while cursor <= interval.end {
                        *workload.entry((assignment.resource_id, cursor)).or_insert(0.0) +=
                            interval.hours_per_day;
                        cursor = add_days(cursor, 1);
                    }
                }
            }
        }
    }

    // Pinned proposals are kept even when their member has limited capacity.
    for pinned_assignment in pinned {
        if excluded_set.contains(&pinned_assignment.resource_id) && !pinned_assignment.locked {
            continue;
        }
        if !member_by_id.contains_key(&pinned_assignment.resource_id) && !pinned_assignment.locked {
            continue;
        }
        if task_hours_done.contains_key(&pinned_assignment.task_id)
            && assignments.iter().any(|a| a.id == pinned_assignment.id)
        {
            continue;
        }
        let mut assignment = pinned_assignment.clone();
        assignment.locked = true;
        *task_hours_done.entry(assignment.task_id).or_insert(0.0) += assignment.hours;
        for interval in &assignment.intervals {
            let mut cursor = interval.start;
            while cursor <= interval.end {
                *workload.entry((assignment.resource_id, cursor)).or_insert(0.0) +=
                    interval.hours_per_day;
                cursor = add_days(cursor, 1);
            }
        }
        assignments.push(assignment);
    }

    for task in &ordered {
        let entry = match entry_by_task.get(&task.id) {
            Some(entry) => *entry,
            None => continue,
        };
        let (start, finish) = task_interval(entry);
        let days = working_days_between(calendar, start, finish);
        let duration = task.duration_days.unwrap_or(entry.duration_days.max(1));
        let required = if entry.work_hours > 0.0 {
            entry.work_hours
        } else {
            task_work_hours(task, duration, calendar)
        };
        let already = task_hours_done.get(&task.id).copied().unwrap_or(0.0);
        let mut remaining = (required - already).max(0.0);
        if required <= 0.0 {
            continue;
        }
        let mut eligible: Vec<Candidate> = snapshot
            .members
            .iter()
            .filter(|member| !excluded_set.contains(&member.id))
            .filter(|member| member_qualifies(member, task))
            .map(|member| {
                let available: f32 = days
                    .iter()
                    .map(|day| {
                        let key = (member.id, *day);
                        let used = workload.get(&key).copied().unwrap_or(0.0);
                        (member_base_capacity(member, calendar, *day) - used).max(0.0)
                    })
                    .sum();
                Candidate {
                    member: member.clone(),
                    available,
                    rate: member.cost_rate,
                }
            })
            .collect();
        if eligible.is_empty() {
            unfilled.push(UnfilledWork {
                task_id: task.id,
                role_or_skill: task
                    .required_qualifications
                    .first()
                    .cloned()
                    .or_else(|| task.required_disciplines.first().cloned())
                    .unwrap_or_else(|| "qualified".to_string()),
                hours: round2(remaining),
                reason: "no_qualified_resource".to_string(),
            });
            continue;
        }
        sort_candidates(&mut eligible, task);

        let existing_for_task = assignments.iter().any(|a| a.task_id == task.id);
        if task.locked && existing_for_task && remaining <= 0.0 {
            continue;
        }
        let indivisible = task
            .notes
            .as_deref()
            .map(|n| n.to_lowercase().contains("indivisible"))
            .unwrap_or(false)
            || task.required_disciplines.iter().any(|d| d.eq_ignore_ascii_case("indivisible"));

        if indivisible {
            let mut chosen: Option<usize> = None;
            for (index, candidate) in eligible.iter().enumerate() {
                if candidate.available + 0.0001 >= remaining {
                    chosen = Some(index);
                    break;
                }
            }
            match chosen {
                Some(index) => {
                    let candidate = &eligible[index];
                    let mut left = remaining;
                    let mut daily: Vec<(NaiveDate, f32)> = Vec::new();
                    for day in &days {
                        if left <= 0.0001 {
                            break;
                        }
                        let key = (candidate.member.id, *day);
                        let used = workload.get(&key).copied().unwrap_or(0.0);
                        let available =
                            (member_base_capacity(&candidate.member, calendar, *day) - used).max(0.0);
                        let take = left.min(available);
                        if take <= 0.0 {
                            continue;
                        }
                        *workload.entry(key).or_insert(0.0) += take;
                        daily.push((*day, take));
                        left -= take;
                    }
                    let assigned: f32 = daily.iter().map(|(_, h)| *h).sum();
                    if assigned > 0.0 {
                        let intervals = group_intervals(&daily, calendar);
                        assignments.push(ProposedAssignment {
                            id: Uuid::new_v4(),
                            task_id: task.id,
                            resource_id: candidate.member.id,
                            owner: true,
                            hours: round2(assigned),
                            units: candidate.member.capacity_percent,
                            intervals,
                            reason: "indivisible task assigned to one qualified owner".to_string(),
                            alternatives: eligible
                                .iter()
                                .filter(|c| c.member.id != candidate.member.id)
                                .map(|c| c.member.id)
                                .collect(),
                            locked: false,
                        });
                        remaining = (remaining - assigned).max(0.0);
                    }
                }
                None => {}
            }
            if remaining > 0.0 {
                unfilled.push(UnfilledWork {
                    task_id: task.id,
                    role_or_skill: task
                        .required_qualifications
                        .first()
                        .cloned()
                        .or_else(|| task.required_disciplines.first().cloned())
                        .unwrap_or_else(|| "qualified".to_string()),
                    hours: round2(remaining),
                    reason: "indivisible_capacity_shortfall".to_string(),
                });
            }
            continue;
        }

        let mut allocated_by_resource: HashMap<Uuid, Vec<(NaiveDate, f32)>> = HashMap::new();
        let mut owner_choice: Option<Uuid> = if task.owner_id.map(|id| eligible.iter().any(|c| c.member.id == id)).unwrap_or(false) {
            task.owner_id
        } else {
            eligible.first().map(|c| c.member.id)
        };
        for day in &days {
            if remaining <= 0.0001 {
                break;
            }
            for candidate in &eligible {
                if remaining <= 0.0001 {
                    break;
                }
                let key = (candidate.member.id, *day);
                let used = workload.get(&key).copied().unwrap_or(0.0);
                let available = (member_base_capacity(&candidate.member, calendar, *day) - used).max(0.0);
                if available <= 0.0 {
                    continue;
                }
                let take = remaining.min(available);
                if take <= 0.0 {
                    continue;
                }
                *workload.entry(key).or_insert(0.0) += take;
                allocated_by_resource
                    .entry(candidate.member.id)
                    .or_default()
                    .push((*day, take));
                remaining = (remaining - take).max(0.0);
            }
        }
        for candidate in &eligible {
            let daily = allocated_by_resource.get(&candidate.member.id).cloned().unwrap_or_default();
            if daily.is_empty() {
                continue;
            }
            let hours = daily.iter().map(|(_, h)| *h).sum::<f32>();
            let intervals = group_intervals(&daily, calendar);
            if owner_choice.is_none() {
                owner_choice = Some(candidate.member.id);
            }
            assignments.push(ProposedAssignment {
                id: Uuid::new_v4(),
                task_id: task.id,
                resource_id: candidate.member.id,
                owner: false,
                hours: round2(hours),
                units: candidate.member.capacity_percent,
                intervals,
                reason: "deterministic capacity match by qualification, continuity and availability".to_string(),
                alternatives: eligible
                    .iter()
                    .filter(|c| c.member.id != candidate.member.id)
                    .map(|c| c.member.id)
                    .collect(),
                locked: false,
            });
        }
        if let Some(owner_id) = owner_choice {
            let mut owner_assigned = false;
            for assignment in assignments.iter_mut().rev() {
                if assignment.task_id == task.id {
                    if assignment.resource_id == owner_id {
                        assignment.owner = true;
                        owner_assigned = true;
                        break;
                    }
                }
            }
            if !owner_assigned {
                if let Some(first) = assignments.iter_mut().rev().find(|a| a.task_id == task.id) {
                    first.owner = true;
                }
            }
        }
        if remaining > 0.0 {
            unfilled.push(UnfilledWork {
                task_id: task.id,
                role_or_skill: task
                    .required_qualifications
                    .first()
                    .cloned()
                    .or_else(|| task.required_disciplines.first().cloned())
                    .unwrap_or_else(|| "qualified".to_string()),
                hours: round2(remaining),
                reason: "capacity_insufficient".to_string(),
            });
        }
    }

    let capacity = build_capacity_table(&snapshot.members, calendar, &workload, &entry_by_task);
    let total_assigned: f32 = assignments.iter().map(|a| a.hours).sum();
    let total_unfilled: f32 = unfilled.iter().map(|u| u.hours).sum();
    let eligible_headcount = snapshot
        .members
        .iter()
        .filter(|m| !m.excluded && !excluded_set.contains(&m.id))
        .count() as u32;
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

fn group_intervals(daily: &[(NaiveDate, f32)], calendar: &WorkCalendar) -> Vec<AllocationInterval> {
    let mut out: Vec<AllocationInterval> = Vec::new();
    let mut sorted = daily.to_vec();
    sorted.sort_by_key(|(date, _)| *date);
    for (date, hours) in sorted {
        if hours <= 0.0 {
            continue;
        }
        let mut merged = false;
        if let Some(last) = out.last_mut() {
            if (last.hours_per_day - hours).abs() < 0.01 && calendar.next_after(last.end) == date {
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

fn role_only_plan(
    tasks: &[PlanningTask],
    entries: &[TaskScheduleEntry],
    calendar: &WorkCalendar,
    previous: Option<&AllocationPlan>,
    revision: u32,
    reason: &str,
) -> AllocationPlan {
    let entry_by_task: HashMap<Uuid, &TaskScheduleEntry> =
        entries.iter().map(|e| (e.task_id, e)).collect();
    let mut vacancies = Vec::new();
    let mut unfilled = Vec::new();
    let mut total = 0.0_f32;
    for task in tasks.iter().filter(|t| is_runnable(t)) {
        let duration = task.duration_days.unwrap_or(1);
        let hours = entry_by_task
            .get(&task.id)
            .map(|e| if e.work_hours > 0.0 { e.work_hours } else { task_work_hours(task, duration, calendar) })
            .unwrap_or_else(|| task_work_hours(task, duration, calendar));
        if hours <= 0.0 {
            continue;
        }
        total += hours;
        let role = task
            .required_disciplines
            .first()
            .cloned()
            .unwrap_or_else(|| "unassigned".to_string());
        let item = UnfilledWork {
            task_id: task.id,
            role_or_skill: role,
            hours: round2(hours),
            reason: reason.to_string(),
        };
        vacancies.push(item.clone());
        unfilled.push(item);
    }
    let _ = previous;
    AllocationPlan {
        revision,
        assignments: Vec::new(),
        unfilled,
        vacancies,
        capacity: Vec::new(),
        total_assigned_hours: 0.0,
        total_unfilled_hours: round2(total),
        eligible_headcount: 0,
        reason: reason.to_string(),
    }
}

fn build_capacity_table(
    members: &[RosterMember],
    calendar: &WorkCalendar,
    workload: &HashMap<(Uuid, NaiveDate), f32>,
    entries: &HashMap<Uuid, &TaskScheduleEntry>,
) -> Vec<CapacityCell> {
    let min_start = entries
        .values()
        .map(|e| e.early_start)
        .min()
        .unwrap_or_else(|| chrono::Utc::now().date_naive());
    let max_finish = entries
        .values()
        .map(|e| e.early_finish)
        .max()
        .unwrap_or(min_start);
    let week_start = |date: NaiveDate| -> NaiveDate {
        let offset = match date.weekday() {
            ChronoWeekday::Mon => 0,
            ChronoWeekday::Tue => 1,
            ChronoWeekday::Wed => 2,
            ChronoWeekday::Thu => 3,
            ChronoWeekday::Fri => 4,
            ChronoWeekday::Sat => 5,
            ChronoWeekday::Sun => 6,
        };
        add_days(date, -offset)
    };
    let first_week = week_start(min_start);
    let mut cells = Vec::new();
    for member in members {
        if member.excluded {
            continue;
        }
        let discipline = member
            .skills
            .first()
            .cloned()
            .unwrap_or_else(|| member.role.clone());
        let mut week = first_week;
        while week <= max_finish {
            let mut capacity = 0.0_f32;
            let mut booked = 0.0_f32;
            for offset in 0..7 {
                let day = add_days(week, offset);
                capacity += member_base_capacity(member, calendar, day);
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

/// Used by the scheduler for resource-constrained finish and overload totals.
pub fn resource_profile_finish(
    tasks: &[PlanningTask],
    entries: &[TaskScheduleEntry],
    roster: Option<&RosterSnapshot>,
    calendar: &WorkCalendar,
    allocations: Option<&AllocationPlan>,
) -> (Option<NaiveDate>, f32) {
    let Some(snapshot) = roster else {
        return (None, 0.0);
    };
    if snapshot.members.is_empty() {
        return (None, 0.0);
    }
    let entry_by_task: HashMap<Uuid, &TaskScheduleEntry> =
        entries.iter().map(|e| (e.task_id, e)).collect();
    let member_by_id: HashMap<Uuid, &RosterMember> = snapshot.members.iter().map(|m| (m.id, m)).collect();
    let mut workload: HashMap<(Uuid, NaiveDate), f32> = HashMap::new();
    let assignments: Vec<ProposedAssignment> = allocations
        .map(|plan| plan.assignments.clone())
        .unwrap_or_default();
    if !assignments.is_empty() {
        for assignment in &assignments {
            for interval in &assignment.intervals {
                let mut cursor = interval.start;
                while cursor <= interval.end {
                    *workload.entry((assignment.resource_id, cursor)).or_insert(0.0) +=
                        interval.hours_per_day;
                    cursor = add_days(cursor, 1);
                }
            }
        }
    } else {
        for task in tasks.iter().filter(|t| is_runnable(t)) {
            let Some(entry) = entry_by_task.get(&task.id).copied() else {
                continue;
            };
            let Some(owner) = task.owner_id else {
                continue;
            };
            if !member_by_id.contains_key(&owner) {
                continue;
            }
            let days = working_days_between(calendar, entry.early_start, entry.early_finish);
            let hours = if entry.work_hours > 0.0 {
                entry.work_hours
            } else {
                task_work_hours(task, task.duration_days.unwrap_or(1), calendar)
            };
            let per_day = hours / days.len().max(1) as f32;
            for day in days {
                *workload.entry((owner, day)).or_insert(0.0) += per_day;
            }
        }
    }
    let mut overload = 0.0_f32;
    let mut total_capacity = 0.0_f32;
    let mut dates: Vec<NaiveDate> = workload.keys().map(|(_, d)| *d).collect();
    dates.sort();
    dates.dedup();
    for (resource_id, day) in workload.keys() {
        let Some(member) = member_by_id.get(resource_id).copied() else {
            continue;
        };
        let capacity = member_base_capacity(member, calendar, *day);
        let allocated = workload.get(&(*resource_id, *day)).copied().unwrap_or(0.0);
        overload += (allocated - capacity).max(0.0);
        total_capacity += capacity;
    }
    let _ = dates;
    let finish = if overload <= 0.0 {
        entries.iter().map(|e| e.early_finish).max()
    } else {
        let average_capacity = if snapshot.members.is_empty() {
            1.0
        } else {
            (total_capacity / snapshot.members.len() as f32).max(1.0)
        };
        let extra_days = (overload / average_capacity).ceil() as i64;
        entries
            .iter()
            .map(|e| e.early_finish)
            .max()
            .map(|finish| calendar.shift(finish, extra_days.max(1)))
    };
    (finish, round2(overload))
}
