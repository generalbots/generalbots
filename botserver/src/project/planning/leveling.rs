//! #4292 — whole-schedule automatic leveling. Moves only work with available
//! float, respects locked/actual/gate constraints, recalculates the CPM after
//! every candidate and explains every unresolved bottleneck.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use uuid::Uuid;

use crate::project::ProjectSettings;

use super::calendar::WorkCalendar;
use super::leveling_bottleneck::find_bottlenecks;
use super::leveling_load::{build_load, overload_map, working_days};
use super::leveling_support::{
    affected_milestones, baseline_maps, collect_gate_ids, deadlines_preserved, explanation_text,
    in_scope, locked_tasks, package_scope, signature,
};
use super::roster::{member_base_capacity, member_qualifies};
use super::scheduler::{calculate_schedule, round2};
use super::types::*;
use super::wbs::stable_uuid;

pub use super::leveling_apply::{
    add_days_for_test, apply_leveling_moves, milestone_variance,
};

const MAX_ATTEMPTS: usize = 2_000;
const MAX_MOVES: usize = 64;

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
    let preserve_deadlines = request.preserve_deadlines.unwrap_or(true);
    let allow_reassign = request.allow_reassignment.unwrap_or(false);
    let _ = request.allow_overtime.unwrap_or(false);
    let _ = request.allow_splitting.unwrap_or(false);
    let scope_ids = request.package_id.map(|root| package_scope(tasks, root));
    let locked = locked_tasks(&working, request);
    let allocations_for_load = allocations.filter(|plan| plan.revision == 0 || plan.revision == revision || plan.revision.saturating_add(1) == revision);
    let gate_ids: HashSet<Uuid> = collect_gate_ids(&working);

    let mut schedule = calculate_schedule(
        &working,
        settings,
        project_start,
        target_finish,
        roster,
        allocations_for_load,
        revision,
    );
    let initial_finish = schedule.project_finish;
    let (initial_entries, initial_gate_dates) = baseline_maps(&schedule, &gate_ids);
    let initial_items = build_load(
        &working,
        &schedule,
        &calendar,
        allocations_for_load,
        &HashMap::new(),
    );
    let (_, _, before_total) = overload_map(
        &initial_items,
        roster,
        &calendar,
        request.interval_start,
        request.interval_end,
    );

    let mut moves: Vec<LevelingMove> = Vec::new();
    let mut attempts = 0usize;
    let mut stopped = false;
    let mut hit_round_limit = true;
    let mut visited: HashSet<String> = HashSet::new();
    visited.insert(signature(&working));
    for _round in 0..MAX_MOVES {
        let items = build_load(
            &working,
            &schedule,
            &calendar,
            allocations_for_load,
            &HashMap::new(),
        );
        let (_, overloads, total) = overload_map(
            &items,
            roster,
            &calendar,
            request.interval_start,
            request.interval_end,
        );
        if total <= 0.001 {
            hit_round_limit = false;
            break;
        }
        let mut keys: Vec<(Uuid, NaiveDate)> = overloads.keys().copied().collect();
        keys.sort_by_key(|(resource_id, day)| (*day, *resource_id));
        let entry_by_task: HashMap<Uuid, TaskScheduleEntry> = schedule
            .tasks
            .iter()
            .map(|entry| (entry.task_id, entry.clone()))
            .collect();
        let mut progressed = false;
        'search: for (resource_id, day) in keys {
            let mut contributors: Vec<Uuid> = items
                .iter()
                .filter(|item| item.resource_id == resource_id && item.days.contains(&day))
                .map(|item| item.task_id)
                .collect();
            contributors.sort();
            contributors.dedup();
            let mut candidates: Vec<Uuid> = working
                .iter()
                .filter(|task| contributors.contains(&task.id) && !locked.contains(&task.id))
                .filter(|task| {
                    entry_by_task
                        .get(&task.id)
                        .map(|entry| in_scope(task, entry, request, scope_ids.as_ref()))
                        .unwrap_or(false)
                })
                .map(|task| task.id)
                .collect();
            candidates.sort_by_key(|id| {
                let entry = entry_by_task.get(id);
                (
                    entry.map(|item| item.is_critical).unwrap_or(true),
                    -entry.map(|item| item.total_float_days).unwrap_or(0),
                    *id,
                )
            });
            let resource_member = roster
                .and_then(|snapshot| snapshot.members.iter().find(|member| member.id == resource_id))
                .cloned();
            for candidate_id in candidates {
                if attempts >= MAX_ATTEMPTS {
                    stopped = true;
                    break 'search;
                }
                let Some(candidate) = working.iter().find(|task| task.id == candidate_id).cloned() else {
                    continue;
                };
                let Some(entry) = entry_by_task.get(&candidate_id).cloned() else {
                    continue;
                };
                let per_day = items
                    .iter()
                    .filter(|item| item.task_id == candidate_id && item.resource_id == resource_id)
                    .map(|item| item.hours_per_day)
                    .fold(0.0_f32, |acc, value| acc.max(value));
                let overload_hours = overloads.get(&(resource_id, day)).copied().unwrap_or(0.0);
                let max_shift = if preserve_deadlines {
                    entry.total_float_days.max(0)
                } else {
                    60
                }
                .min(60) as i64;
                let mut accepted = false;
                for shift in 1..=max_shift {
                    if attempts >= MAX_ATTEMPTS {
                        stopped = true;
                        break;
                    }
                    attempts += 1;
                    let new_start = calendar.shift(entry.early_start, shift);
                    if preserve_deadlines && new_start > entry.late_start {
                        break;
                    }
                    let new_finish = calendar.shift(
                        new_start,
                        i64::from(entry.duration_days.max(1).saturating_sub(1)),
                    );
                    if preserve_deadlines && new_finish > entry.late_finish {
                        break;
                    }
                    let mut proposed = working.clone();
                    if let Some(task) = proposed.iter_mut().find(|task| task.id == candidate_id) {
                        task.start_constraint = Some(new_start);
                    }
                    let candidate_sig = signature(&proposed);
                    if visited.contains(&candidate_sig) {
                        continue;
                    }
                    let new_schedule = calculate_schedule(
                        &proposed,
                        settings,
                        project_start,
                        target_finish,
                        roster,
                        allocations_for_load,
                        revision,
                    );
                    if !deadlines_preserved(
                        &new_schedule,
                        initial_finish,
                        preserve_deadlines,
                        &gate_ids,
                        &initial_gate_dates,
                    ) {
                        continue;
                    }
                    let new_items = build_load(
                        &proposed,
                        &new_schedule,
                        &calendar,
                        allocations_for_load,
                        &HashMap::new(),
                    );
                    let (_, _, new_total) = overload_map(
                        &new_items,
                        roster,
                        &calendar,
                        request.interval_start,
                        request.interval_end,
                    );
                    if new_total + 0.001 >= total {
                        continue;
                    }
                    let new_entry = new_schedule.tasks.iter().find(|item| item.task_id == candidate_id);
                    let proposed_finish = new_entry.map(|item| item.early_finish).unwrap_or(new_finish);
                    let new_float = new_entry.map(|item| item.total_float_days).unwrap_or(entry.total_float_days);
                    let resource_name = resource_member.as_ref().map(|member| member.name.clone()).unwrap_or_else(|| resource_id.to_string());
                    let move_id = stable_uuid(
                        &format!("{revision}:{candidate_id}"),
                        &format!("shift:{new_start}:{resource_id}"),
                    );
                    moves.push(LevelingMove {
                        id: move_id, task_id: candidate_id, task_name: candidate.name.clone(),
                        resource_id, resource_name,
                        original_start: entry.early_start, proposed_start: new_start,
                        original_finish: entry.early_finish, proposed_finish,
                        daily_hours_before: round2(per_day), daily_hours_after: round2(per_day),
                        float_before_days: entry.total_float_days, float_after_days: new_float,
                        reason: format!(
                            "Moved {} within {}-day float to {} to remove {} h overload on {} (same resource and effort).",
                            candidate.name, entry.total_float_days, new_start, round2(overload_hours), day
                        ),
                        accepted: true, pinned: false, rejected: false,
                    });
                    visited.insert(candidate_sig);
                    working = proposed;
                    schedule = new_schedule;
                    progressed = true;
                    accepted = true;
                    break;
                }
                if accepted {
                    break 'search;
                }
                if stopped {
                    break 'search;
                }
                if !allow_reassign {
                    continue;
                }
                let Some(snapshot) = roster else {
                    continue;
                };
                let task_days = working_days(&calendar, entry.early_start, entry.early_finish);
                let mut substitutes: Vec<&RosterMember> = snapshot
                    .members
                    .iter()
                    .filter(|member| {
                        member.id != resource_id
                            && !member.excluded
                            && member_qualifies(*member, &candidate)
                    })
                    .collect();
                substitutes.sort_by(|a, b| {
                    let available = |member: &RosterMember| -> f32 {
                        task_days
                            .iter()
                            .map(|task_day| member_base_capacity(member, &calendar, *task_day))
                            .sum()
                    };
                    available(*b)
                        .partial_cmp(&available(*a))
                        .unwrap_or(Ordering::Equal)
                        .then_with(|| a.id.cmp(&b.id))
                });
                for substitute in substitutes {
                    if attempts >= MAX_ATTEMPTS {
                        stopped = true;
                        break;
                    }
                    attempts += 1;
                    let mut proposed = working.clone();
                    if let Some(task) = proposed.iter_mut().find(|task| task.id == candidate_id) {
                        task.owner_id = Some(substitute.id);
                    }
                    let candidate_sig = signature(&proposed);
                    if visited.contains(&candidate_sig) {
                        continue;
                    }
                    let new_schedule = calculate_schedule(
                        &proposed,
                        settings,
                        project_start,
                        target_finish,
                        roster,
                        allocations_for_load,
                        revision,
                    );
                    if !deadlines_preserved(
                        &new_schedule,
                        initial_finish,
                        preserve_deadlines,
                        &gate_ids,
                        &initial_gate_dates,
                    ) {
                        continue;
                    }
                    let mut overrides = HashMap::new();
                    overrides.insert(candidate_id, substitute.id);
                    let new_items = build_load(
                        &proposed,
                        &new_schedule,
                        &calendar,
                        allocations_for_load,
                        &overrides,
                    );
                    let (_, _, new_total) = overload_map(
                        &new_items,
                        roster,
                        &calendar,
                        request.interval_start,
                        request.interval_end,
                    );
                    if new_total + 0.001 >= total {
                        continue;
                    }
                    let new_entry = new_schedule.tasks.iter().find(|item| item.task_id == candidate_id);
                    let new_float = new_entry.map(|item| item.total_float_days).unwrap_or(entry.total_float_days);
                    let new_finish = new_entry.map(|item| item.early_finish).unwrap_or(entry.early_finish);
                    let old_name = resource_member
                        .as_ref()
                        .map(|member| member.name.as_str())
                        .unwrap_or("current owner");
                    let move_id = stable_uuid(
                        &format!("{revision}:{candidate_id}"),
                        &format!("reassign:{}:{resource_id}", substitute.id),
                    );
                    moves.push(LevelingMove {
                        id: move_id, task_id: candidate_id, task_name: candidate.name.clone(),
                        resource_id: substitute.id, resource_name: substitute.name.clone(),
                        original_start: entry.early_start, proposed_start: entry.early_start,
                        original_finish: entry.early_finish, proposed_finish: new_finish,
                        daily_hours_before: round2(per_day), daily_hours_after: round2(per_day),
                        float_before_days: entry.total_float_days, float_after_days: new_float,
                        reason: format!(
                            "Reassigned from {} to qualified {} to remove {} h overload on {} without changing dates.",
                            old_name, substitute.name, round2(overload_hours), day
                        ),
                        accepted: true, pinned: false, rejected: false,
                    });
                    visited.insert(candidate_sig);
                    working = proposed;
                    schedule = new_schedule;
                    progressed = true;
                    accepted = true;
                    break;
                }
                if accepted {
                    break 'search;
                }
                if stopped {
                    break 'search;
                }
            }
            if progressed || stopped {
                break;
            }
        }
        if !progressed {
            hit_round_limit = false;
            break;
        }
    }

    let final_items = build_load(
        &working,
        &schedule,
        &calendar,
        allocations_for_load,
        &HashMap::new(),
    );
    let (_, final_overloads, after_total) = overload_map(
        &final_items,
        roster,
        &calendar,
        request.interval_start,
        request.interval_end,
    );
    let unresolved = find_bottlenecks(
        &working,
        &final_items,
        &final_overloads,
        roster,
        request,
        &locked,
    );
    if !unresolved.is_empty() && hit_round_limit && !stopped {
        stopped = true;
    }
    let affected = affected_milestones(
        &schedule,
        &gate_ids,
        &initial_entries,
        &moves,
        &working,
    );
    let proven_infeasible = !unresolved.is_empty() && !stopped;
    let explanation = explanation_text(
        before_total,
        after_total,
        moves.len(),
        unresolved.len(),
        stopped,
    );
    let scope = request.scope.clone().unwrap_or_else(|| {
        if request.package_id.is_some() {
            "package".to_string()
        } else if request.interval_start.is_some() || request.interval_end.is_some() {
            "interval".to_string()
        } else {
            "project".to_string()
        }
    });
    LevelingResult {
        revision,
        scope,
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
