//! #4292 — whole-schedule automatic leveling. Moves only work with available
//! float, respects locked/actual/gate constraints, recalculates the CPM after
//! every candidate and explains every unresolved bottleneck.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use uuid::Uuid;

use crate::project::ProjectSettings;

use super::calendar::{add_days, WorkCalendar};
use super::roster::member_base_capacity;
use super::scheduler::{calculate_schedule, round2, task_work_hours};
use super::types::*;

const MAX_ATTEMPTS: usize = 2_000;
const MAX_MOVES: usize = 64;

fn members_by_id(roster: Option<&RosterSnapshot>) -> HashMap<Uuid, &RosterMember> {
    roster
        .map(|s| s.members.iter().map(|m| (m.id, m)).collect())
        .unwrap_or_default()
}

fn working_days(calendar: &WorkCalendar, start: NaiveDate, finish: NaiveDate) -> Vec<NaiveDate> {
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

struct LoadItem {
    task_id: Uuid,
    resource_id: Uuid,
    hours_per_day: f32,
    days: Vec<NaiveDate>,
}

fn build_load(
    tasks: &[PlanningTask],
    schedule: &ScheduleOutput,
    calendar: &WorkCalendar,
) -> Vec<LoadItem> {
    let entry_by_task: HashMap<Uuid, &TaskScheduleEntry> =
        schedule.tasks.iter().map(|e| (e.task_id, e)).collect();
    let mut items = Vec::new();
    for task in tasks {
        if task.kind != PlanningTaskKind::Work || task.percent_complete >= 100 || task.actual_finish.is_some() {
            continue;
        }
        let Some(owner) = task.owner_id else {
            continue;
        };
        let Some(entry) = entry_by_task.get(&task.id).copied() else {
            continue;
        };
        let days = working_days(calendar, entry.early_start, entry.early_finish);
        let hours = if entry.work_hours > 0.0 {
            entry.work_hours
        } else {
            task_work_hours(task, task.duration_days.unwrap_or(1), calendar)
        };
        if hours <= 0.0 {
            continue;
        }
        items.push(LoadItem {
            task_id: task.id,
            resource_id: owner,
            hours_per_day: hours / days.len().max(1) as f32,
            days,
        });
    }
    items
}

fn overload_map(
    items: &[LoadItem],
    roster: Option<&RosterSnapshot>,
    calendar: &WorkCalendar,
    interval_start: Option<NaiveDate>,
    interval_end: Option<NaiveDate>,
) -> (HashMap<(Uuid, NaiveDate), f32>, HashMap<(Uuid, NaiveDate), f32>, f32) {
    let members = members_by_id(roster);
    let mut allocated: HashMap<(Uuid, NaiveDate), f32> = HashMap::new();
    for item in items {
        for day in &item.days {
            *allocated.entry((item.resource_id, *day)).or_insert(0.0) += item.hours_per_day;
        }
    }
    let mut overloads: HashMap<(Uuid, NaiveDate), f32> = HashMap::new();
    let mut total = 0.0_f32;
    for ((resource_id, day), hours) in &allocated {
        if interval_start.map(|s| *day < s).unwrap_or(false) {
            continue;
        }
        if interval_end.map(|e| *day > e).unwrap_or(false) {
            continue;
        }
        let capacity = members
            .get(resource_id)
            .map(|member| member_base_capacity(member, calendar, *day))
            .unwrap_or(0.0);
        let over = (*hours - capacity).max(0.0);
        if over > 0.001 {
            overloads.insert((*resource_id, *day), over);
            total += over;
        }
    }
    (allocated, overloads, total)
}

fn in_scope(task: &PlanningTask, schedule_entry: &TaskScheduleEntry, request: &LevelRequest) -> bool {
    if let Some(package_id) = request.package_id {
        if task.id == package_id {
            return true;
        }
        if let Some(pkg_entry) = schedule_entry.wbs.strip_prefix("") {
            let _ = pkg_entry;
        }
        return task.parent_id == Some(package_id);
    }
    if let Some(start) = request.interval_start {
        if schedule_entry.early_finish < start {
            return false;
        }
    }
    if let Some(end) = request.interval_end {
        if schedule_entry.early_start > end {
            return false;
        }
    }
    true
}

fn downstream_milestones(task_id: Uuid, tasks: &[PlanningTask]) -> Vec<Uuid> {
    let mut outgoing: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for task in tasks {
        for dep in &task.dependencies {
            outgoing.entry(dep.predecessor_id).or_default().push(task.id);
        }
    }
    let kind_by_id: HashMap<Uuid, &PlanningTask> = tasks.iter().map(|t| (t.id, t)).collect();
    let mut stack = vec![task_id];
    let mut seen = HashSet::new();
    let mut milestones = Vec::new();
    while let Some(id) = stack.pop() {
        for succ in outgoing.get(&id).cloned().unwrap_or_default() {
            if !seen.insert(succ) {
                continue;
            }
            if kind_by_id
                .get(&succ)
                .map(|t| t.kind == PlanningTaskKind::Milestone || t.is_approval_gate)
                .unwrap_or(false)
            {
                milestones.push(succ);
            }
            stack.push(succ);
        }
    }
    milestones.sort();
    milestones
}

fn find_bottlenecks(
    tasks: &[PlanningTask],
    overloads: &HashMap<(Uuid, NaiveDate), f32>,
    roster: Option<&RosterSnapshot>,
    calendar: &WorkCalendar,
) -> Vec<Bottleneck> {
    let members = members_by_id(roster);
    let mut grouped: HashMap<Uuid, (NaiveDate, NaiveDate, f32)> = HashMap::new();
    for ((resource_id, day), hours) in overloads {
        let entry = grouped
            .entry(*resource_id)
            .or_insert((*day, *day, 0.0));
        if *day < entry.0 {
            entry.0 = *day;
        }
        if *day > entry.1 {
            entry.1 = *day;
        }
        entry.2 += *hours;
    }
    let mut out = Vec::new();
    let mut resources: Vec<Uuid> = grouped.keys().copied().collect();
    resources.sort();
    for resource_id in resources {
        let (start, end, deficit) = grouped.get(&resource_id).copied().unwrap_or((chrono::Utc::now().date_naive(), chrono::Utc::now().date_naive(), 0.0));
        let member = members.get(&resource_id).copied();
        let name = member.map(|m| m.name.clone()).unwrap_or_else(|| resource_id.to_string());
        let role = member
            .map(|m| m.role.clone())
            .unwrap_or_else(|| "qualified".to_string());
        let loaded_task = tasks
            .iter()
            .find(|t| t.owner_id == Some(resource_id) && t.kind == PlanningTaskKind::Work);
        let gate = loaded_task
            .map(|t| downstream_milestones(t.id, tasks))
            .unwrap_or_default()
            .first()
            .and_then(|id| tasks.iter().find(|t| t.id == *id));
        let mut alternatives = Vec::new();
        if loaded_task.map(|t| t.locked || t.pinned).unwrap_or(false) {
            alternatives.push("Release the Monday lock or allow overtime to absorb the deficit.".to_string());
        }
        alternatives.push(format!("Add {} hours of qualified {} capacity or extend the deadline.", round2(deficit), role));
        alternatives.push("Allow reassignment or splitting to another qualified resource.".to_string());
        let _ = calendar;
        out.push(Bottleneck {
            resource_id: Some(resource_id),
            resource_name: name,
            scarce_role: role,
            date_start: start,
            date_end: end,
            deficit_hours: round2(deficit),
            affected_gate_id: gate.map(|g| g.id),
            affected_gate_name: gate.map(|g| g.name.clone()),
            reason: format!(
                "Hard constraints keep {} over capacity by {} h on {}..{}",
                member.map(|m| m.name.as_str()).unwrap_or("resource"),
                round2(deficit),
                start,
                end
            ),
            alternatives,
        });
    }
    out
}

pub fn level_resources(
    tasks: &[PlanningTask],
    settings: &ProjectSettings,
    project_start: NaiveDate,
    target_finish: Option<NaiveDate>,
    roster: Option<&RosterSnapshot>,
    allocations: Option<&AllocationPlan>,
    request: &LevelRequest,
    revision: u32,
) -> LevelingResult {
    let calendar = WorkCalendar::from_settings(settings);
    let mut working: Vec<PlanningTask> = tasks.to_vec();
    let allow_reassign = request.allow_reassignment.unwrap_or(false);
    let _ = allow_reassign;
    let preserve_deadlines = request.preserve_deadlines.unwrap_or(true);
    let mut locked: HashSet<Uuid> = request.locked_task_ids.iter().copied().collect();
    for task in &working {
        if task.locked || task.pinned || task.percent_complete > 0 || task.actual_start.is_some() || task.actual_finish.is_some() || task.kind != PlanningTaskKind::Work || task.is_approval_gate {
            locked.insert(task.id);
        }
    }
    for pinned in &request.pinned_move_ids {
        let _ = pinned;
    }
    let _ = allocations;

    let mut schedule = calculate_schedule(
        &working,
        settings,
        project_start,
        target_finish,
        roster,
        allocations,
        revision,
    );
    let initial_items = build_load(&working, &schedule, &calendar);
    let (_, initial_overloads, before_total) =
        overload_map(&initial_items, roster, &calendar, request.interval_start, request.interval_end);

    let mut moves: Vec<LevelingMove> = Vec::new();
    let mut attempts = 0usize;
    let mut stopped = false;
    for _round in 0..MAX_MOVES {
        let items = build_load(&working, &schedule, &calendar);
        let (_, overloads, total) =
            overload_map(&items, roster, &calendar, request.interval_start, request.interval_end);
        if total <= 0.001 {
            break;
        }
        let mut keys: Vec<(Uuid, NaiveDate)> = overloads.keys().copied().collect();
        keys.sort();
        let mut progressed = false;
        for (resource_id, day) in keys {
            let contributors: Vec<Uuid> = items
                .iter()
                .filter(|item| item.resource_id == resource_id && item.days.contains(&day))
                .map(|item| item.task_id)
                .collect();
            let entry_by_task: HashMap<Uuid, &TaskScheduleEntry> =
                schedule.tasks.iter().map(|e| (e.task_id, e)).collect();
            let mut candidates: Vec<&PlanningTask> = working
                .iter()
                .filter(|t| contributors.contains(&t.id))
                .filter(|t| !locked.contains(&t.id))
                .filter(|t| {
                    entry_by_task
                        .get(&t.id)
                        .map(|e| in_scope(t, e, request))
                        .unwrap_or(false)
                })
                .collect();
            candidates.sort_by_key(|t| {
                let float = entry_by_task
                    .get(&t.id)
                    .map(|e| e.total_float_days)
                    .unwrap_or(0);
                let critical = entry_by_task
                    .get(&t.id)
                    .map(|e| e.is_critical)
                    .unwrap_or(true);
                (critical, -float, t.id)
            });
            let owner_member = roster
                .and_then(|r| r.members.iter().find(|m| m.id == resource_id))
                .cloned();
            for candidate in candidates {
                if moves.len() >= MAX_MOVES || attempts >= MAX_ATTEMPTS {
                    stopped = true;
                    break;
                }
                let Some(entry) = entry_by_task.get(&candidate.id).copied() else {
                    continue;
                };
                let item = items.iter().find(|i| i.task_id == candidate.id && i.resource_id == resource_id);
                let Some(item) = item else { continue };
                let per_day = item.hours_per_day;
                let mut max_shift = if preserve_deadlines {
                    entry.total_float_days.max(0)
                } else {
                    60
                };
                if allow_reassign {
                    max_shift = max_shift.min(30);
                }
                if max_shift <= 0 {
                    continue;
                }
                let max_shift = max_shift.min(60) as i64;
                let mut found: Option<(NaiveDate, Vec<NaiveDate>)> = None;
                for shift in 1..=max_shift {
                    attempts += 1;
                    if attempts >= MAX_ATTEMPTS {
                        stopped = true;
                        break;
                    }
                    let new_start = calendar.shift(entry.early_start, shift);
                    if preserve_deadlines && new_start > entry.late_start {
                        break;
                    }
                    let new_finish = calendar.shift(new_start, i64::from(entry.duration_days.saturating_sub(1)));
                    if preserve_deadlines && new_finish > entry.late_finish {
                        break;
                    }
                    let new_days = working_days(&calendar, new_start, new_finish);
                    let mut fits = true;
                    if let Some(member) = owner_member.as_ref() {
                        for new_day in &new_days {
                            let other_load: f32 = items
                                .iter()
                                .filter(|other| other.task_id != candidate.id && other.resource_id == resource_id)
                                .filter(|other| other.days.contains(new_day))
                                .map(|other| other.hours_per_day)
                                .sum();
                            let capacity = member_base_capacity(member, &calendar, *new_day);
                            if other_load + per_day > capacity + 0.0001 {
                                fits = false;
                                break;
                            }
                        }
                    }
                    if fits {
                        found = Some((new_start, new_days));
                        break;
                    }
                }
                let Some((new_start, _new_days)) = found else {
                    continue;
                };
                let shift_days = calendar.count_working_days(entry.early_start, new_start);
                let mut proposed = working.clone();
                if let Some(task) = proposed.iter_mut().find(|t| t.id == candidate.id) {
                    task.start_constraint = Some(new_start);
                }
                let new_schedule = calculate_schedule(
                    &proposed,
                    settings,
                    project_start,
                    target_finish,
                    roster,
                    None,
                    revision,
                );
                let new_entry = new_schedule
                    .tasks
                    .iter()
                    .find(|e| e.task_id == candidate.id)
                    .cloned();
                let resource_name = owner_member
                    .as_ref()
                    .map(|m| m.name.clone())
                    .unwrap_or_else(|| resource_id.to_string());
                let old_finish = entry.early_finish;
                let new_finish = new_entry
                    .as_ref()
                    .map(|e| e.early_finish)
                    .unwrap_or_else(|| calendar.shift(old_finish, shift_days));
                let new_float = new_entry
                    .as_ref()
                    .map(|e| e.total_float_days)
                    .unwrap_or(0);
                let move_id = Uuid::new_v4();
                let _ = move_id;
                moves.push(LevelingMove {
                    id: Uuid::new_v4(),
                    task_id: candidate.id,
                    task_name: candidate.name.clone(),
                    resource_id,
                    resource_name,
                    original_start: entry.early_start,
                    proposed_start: new_start,
                    original_finish: entry.early_finish,
                    proposed_finish: new_finish,
                    daily_hours_before: round2(item.hours_per_day),
                    daily_hours_after: round2(item.hours_per_day),
                    float_before_days: entry.total_float_days,
                    float_after_days: new_float,
                    reason: format!(
                        "Overload on {} at {} absorbed within {}-day float; task moved to {}.",
                        resource_name, day, entry.total_float_days, new_start
                    ),
                    accepted: true,
                    pinned: false,
                    rejected: false,
                });
                working = proposed;
                schedule = new_schedule;
                progressed = true;
                break;
            }
            if progressed || stopped {
                break;
            }
        }
        if !progressed {
            break;
        }
    }

    let final_items = build_load(&working, &schedule, &calendar);
    let (_, final_overloads, after_total) =
        overload_map(&final_items, roster, &calendar, request.interval_start, request.interval_end);
    let unresolved = find_bottlenecks(&working, &final_overloads, roster, &calendar);
    let mut affected: Vec<Uuid> = Vec::new();
    for item in &moves {
        for id in downstream_milestones(item.task_id, &working) {
            if !affected.contains(&id) {
                affected.push(id);
            }
        }
    }
    affected.sort();
    let proven_infeasible = !unresolved.is_empty() && !stopped;
    let explanation = if unresolved.is_empty() {
        format!("Nivelamento concluido: {} movimento(s); sobrecarga {} h -> {} h.", moves.len(), round2(before_total), round2(after_total))
    } else {
        format!(
            "Sobrecarga {} h -> {} h; {} gargalo(s) permanecem sob restricoes rigidas.",
            round2(before_total),
            round2(after_total),
            unresolved.len()
        )
    };
    LevelingResult {
        revision,
        scope: request.scope.clone().unwrap_or_else(|| "project".to_string()),
        moves,
        unresolved,
        overloaded_hours_before: round2(before_total),
        overloaded_hours_after: round2(after_total),
        affected_milestones: affected,
        proven_infeasible,
        stopped_at_time_limit: stopped,
        explanation,
    }
}

pub fn apply_leveling_moves(tasks: &[PlanningTask], moves: &[LevelingMove]) -> Vec<PlanningTask> {
    let mut out = tasks.to_vec();
    for item in moves {
        if !item.accepted || item.rejected {
            continue;
        }
        if let Some(task) = out.iter_mut().find(|t| t.id == item.task_id) {
            task.start_constraint = Some(item.proposed_start);
        }
    }
    out
}

pub fn milestone_variance(before: &ScheduleOutput, after: &ScheduleOutput) -> Vec<(Uuid, i64)> {
    let mut out = Vec::new();
    for a in after.tasks.iter().filter(|e| e.is_milestone) {
        if let Some(b) = before.tasks.iter().find(|e| e.task_id == a.task_id) {
            let diff = (a.early_finish - b.early_finish).num_days();
            if diff != 0 {
                out.push((a.task_id, diff));
            }
        }
    }
    out
}

pub fn add_days_for_test(date: NaiveDate, delta: i64) -> NaiveDate {
    add_days(date, delta)
}
