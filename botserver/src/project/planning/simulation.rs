//! #4293 — "deliver three months earlier without hiring" simulation. Purely a
//! comparison over legal alternatives: no roster growth, no overtime, no dropped
//! deliverables and no change to the approved baseline or project rows.

use std::collections::{HashMap, HashSet};

use chrono::{NaiveDate, Utc};
use uuid::Uuid;

use crate::project::{DependencyType, ProjectSettings};

use super::calendar::{subtract_months, whole_months_between, WorkCalendar};
use super::roster::{member_base_capacity, member_qualifies};
use super::scheduler::{calculate_schedule, round2, round2_f64, task_work_hours};
use super::types::*;

fn days_between(calendar: &WorkCalendar, start: NaiveDate, finish: NaiveDate) -> Vec<NaiveDate> {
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

fn sorted_members(roster: Option<&RosterSnapshot>, calendar: &WorkCalendar, day: NaiveDate) -> Vec<RosterMember> {
    let mut members: Vec<RosterMember> = roster
        .map(|s| s.members.clone())
        .unwrap_or_default();
    members.retain(|m| !m.excluded && member_base_capacity(m, calendar, day) > 0.0);
    members.sort_by_key(|m| m.id);
    members
}

fn task_is_indivisible(task: &PlanningTask) -> bool {
    task.notes
        .as_deref()
        .map(|n| n.to_lowercase().contains("indivisible"))
        .unwrap_or(false)
        || task
            .required_disciplines
            .iter()
            .any(|d| d.eq_ignore_ascii_case("indivisible"))
}

struct CapacityRun {
    schedule: ScheduleOutput,
    task_members: HashMap<Uuid, HashSet<Uuid>>,
    peak_load: f32,
    proposed_tasks: Vec<PlanningTask>,
}

fn run_capacity_schedule(
    tasks: &[PlanningTask],
    settings: &ProjectSettings,
    project_start: NaiveDate,
    target_finish: Option<NaiveDate>,
    roster: Option<&RosterSnapshot>,
    allow_reassign: bool,
    revision: u32,
) -> CapacityRun {
    let calendar = WorkCalendar::from_settings(settings);
    let mut working = tasks.to_vec();
    let mut schedule = calculate_schedule(&working, settings, project_start, target_finish, roster, None, revision);
    let max_iterations = (working.len() * 2).max(8);
    for _ in 0..max_iterations {
        let entry_by_task: HashMap<Uuid, &TaskScheduleEntry> =
            schedule.tasks.iter().map(|e| (e.task_id, e)).collect();
        let mut ordered: Vec<Uuid> = working
            .iter()
            .filter(|t| t.kind == PlanningTaskKind::Work && t.percent_complete < 100 && t.actual_finish.is_none())
            .map(|t| t.id)
            .collect();
        ordered.sort_by_key(|id| {
            let task = working.iter().find(|t| t.id == *id);
            let start = entry_by_task.get(id).map(|e| e.early_start).unwrap_or(NaiveDate::MAX);
            (start, task.map(|t| t.wbs.clone()).unwrap_or_default(), *id)
        });
        let member_by_id: HashMap<Uuid, RosterMember> = roster
            .map(|s| s.members.iter().map(|m| (m.id, m.clone())).collect())
            .unwrap_or_default();
        let mut workload: HashMap<(Uuid, NaiveDate), f32> = HashMap::new();
        let mut delayed = false;
        for task_id in &ordered {
            let Some(task) = working.iter().find(|t| t.id == *task_id).cloned() else {
                continue;
            };
            let Some(entry) = entry_by_task.get(task_id).copied() else {
                continue;
            };
            let duration = task.duration_days.unwrap_or(entry.duration_days.max(1));
            let required = if entry.work_hours > 0.0 {
                entry.work_hours
            } else {
                task_work_hours(&task, duration, &calendar)
            };
            if required <= 0.0 {
                continue;
            }
            let member_pool = |day: NaiveDate, workload: &HashMap<(Uuid, NaiveDate), f32>| -> Vec<Uuid> {
                let mut pool: Vec<Uuid> = roster
                    .map(|s| s.members.clone())
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|m| !m.excluded && member_qualifies(m, &task))
                    .map(|m| m.id)
                    .collect();
                if let Some(owner) = task.owner_id {
                    if member_by_id.contains_key(&owner) && !allow_reassign {
                        pool.retain(|id| *id == owner);
                    } else if member_by_id.contains_key(&owner) && allow_reassign {
                        // Keep the owner as continuity preference unless capacity is exhausted.
                        pool.sort_by_key(|id| {
                            let m = member_by_id.get(id);
                            let cap = m
                                .map(|member| member_base_capacity(member, &calendar, day))
                                .unwrap_or(0.0);
                            let used = workload.get(&(*id, day)).copied().unwrap_or(0.0);
                            let remaining = (cap - used).max(0.0);
                            (*id != owner, -((remaining * 100.0) as i64), *id)
                        });
                        return pool;
                    }
                }
                pool.sort_by_key(|id| {
                    let m = member_by_id.get(id);
                    let cap = m
                        .map(|member| member_base_capacity(member, &calendar, day))
                        .unwrap_or(0.0);
                    let used = workload.get(&(*id, day)).copied().unwrap_or(0.0);
                    let remaining = (cap - used).max(0.0);
                    (-((remaining * 100.0) as i64), *id)
                });
                pool
            };
            let try_days = |start: NaiveDate,
                            workload: &mut HashMap<(Uuid, NaiveDate), f32>,
                            record: bool|
             -> bool {
                let finish = calendar.shift(start, i64::from(entry.duration_days.max(1).saturating_sub(1)));
                let days = days_between(&calendar, start, finish);
                let mut left = required;
                let indivisible = task_is_indivisible(&task);
                if indivisible {
                    let mut chosen: Option<Uuid> = None;
                    for day in &days {
                        for id in member_pool(*day, workload) {
                            let Some(member) = member_by_id.get(&id) else { continue };
                            let available = (member_base_capacity(member, &calendar, *day)
                                - workload.get(&(id, *day)).copied().unwrap_or(0.0))
                                .max(0.0);
                            if available + 0.0001 >= left {
                                chosen = Some(id);
                                break;
                            }
                        }
                        if chosen.is_some() {
                            break;
                        }
                    }
                    let Some(chosen_id) = chosen else { return false };
                    let Some(member) = member_by_id.get(&chosen_id) else { return false };
                    let mut remaining = required;
                    for day in &days {
                        let available = (member_base_capacity(member, &calendar, *day)
                            - workload.get(&(chosen_id, *day)).copied().unwrap_or(0.0))
                            .max(0.0);
                        let take = remaining.min(available);
                        if take > 0.0 {
                            if record {
                                *workload.entry((chosen_id, *day)).or_insert(0.0) += take;
                            }
                            remaining -= take;
                        }
                    }
                    return remaining <= 0.01;
                }
                for day in &days {
                    if left <= 0.0001 {
                        break;
                    }
                    for id in member_pool(*day, workload) {
                        if left <= 0.0001 {
                            break;
                        }
                        let Some(member) = member_by_id.get(&id) else { continue };
                        let available = (member_base_capacity(member, &calendar, *day)
                            - workload.get(&(id, *day)).copied().unwrap_or(0.0))
                            .max(0.0);
                        if available <= 0.0 {
                            continue;
                        }
                        let take = left.min(available);
                        if record {
                            *workload.entry((id, *day)).or_insert(0.0) += take;
                        }
                        left -= take;
                    }
                }
                left <= 0.01
            };
            if try_days(entry.early_start, &mut workload, true) {
                continue;
            }
            // Delay the task to the first working day where capacity fits.
            let mut candidate_start = calendar.next_after(entry.early_start);
            let mut delayed_start = None;
            for _ in 0..400 {
                let mut probe = workload.clone();
                if try_days(candidate_start, &mut probe, false) {
                    delayed_start = Some(candidate_start);
                    let _ = try_days(candidate_start, &mut workload, true);
                    break;
                }
                candidate_start = calendar.next_after(candidate_start);
            }
            let Some(delay_start) = delayed_start else {
                let _ = try_days(entry.early_start, &mut workload, true);
                continue;
            };
            if let Some(target_task) = working.iter_mut().find(|t| t.id == *task_id) {
                target_task.start_constraint = Some(delay_start);
            }
            delayed = true;
            break;
        }
        schedule = calculate_schedule(&working, settings, project_start, target_finish, roster, None, revision);
        if !delayed {
            break;
        }
    }
    // Final assignment map and peak load for explanation.
    let calendar = WorkCalendar::from_settings(settings);
    let entry_by_task: HashMap<Uuid, &TaskScheduleEntry> =
        schedule.tasks.iter().map(|e| (e.task_id, e)).collect();
    let mut task_members: HashMap<Uuid, HashSet<Uuid>> = HashMap::new();
    let mut total_load: HashMap<(Uuid, NaiveDate), f32> = HashMap::new();
    let member_by_id: HashMap<Uuid, RosterMember> = roster
        .map(|s| s.members.iter().map(|m| (m.id, m.clone())).collect())
        .unwrap_or_default();
    for task in &working {
        if task.kind != PlanningTaskKind::Work {
            continue;
        }
        let Some(entry) = entry_by_task.get(&task.id).copied() else {
            continue;
        };
        let duration = task.duration_days.unwrap_or(entry.duration_days.max(1));
        let required = if entry.work_hours > 0.0 {
            entry.work_hours
        } else {
            task_work_hours(task, duration, &calendar)
        };
        if required <= 0.0 {
            continue;
        }
        let days = days_between(&calendar, entry.early_start, entry.early_finish);
        let per_day = required / days.len().max(1) as f32;
        let mut pool: Vec<Uuid> = roster
            .map(|s| s.members.clone())
            .unwrap_or_default()
            .into_iter()
            .filter(|m| !m.excluded && member_qualifies(m, task))
            .map(|m| m.id)
            .collect();
        if let Some(owner) = task.owner_id {
            if !allow_reassign && member_by_id.contains_key(&owner) {
                pool.retain(|id| *id == owner);
            } else if member_by_id.contains_key(&owner) {
                pool.sort_by_key(|id| (*id != owner, *id));
            }
        }
        pool.sort();
        if pool.is_empty() {
            continue;
        }
        let share = per_day / pool.len() as f32;
        for day in days {
            for id in &pool {
                let member = match member_by_id.get(id) {
                    Some(member) => member,
                    None => continue,
                };
                let cap = member_base_capacity(member, &calendar, day);
                let used = total_load.get(&(*id, day)).copied().unwrap_or(0.0);
                if used >= cap {
                    continue;
                }
                let take = share.min(cap - used);
                if take > 0.0 {
                    *total_load.entry((*id, day)).or_insert(0.0) += take;
                    task_members.entry(task.id).or_default().insert(*id);
                }
            }
        }
    }
    let peak_load = total_load
        .values()
        .copied()
        .fold(0.0_f32, f32::max);
    let _ = sorted_members(roster, &calendar, project_start);
    CapacityRun {
        schedule,
        task_members,
        peak_load: round2(peak_load),
        proposed_tasks: working,
    }
}

fn baseline_member_map(tasks: &[PlanningTask], allocations: Option<&AllocationPlan>) -> HashMap<Uuid, HashSet<Uuid>> {
    let mut map: HashMap<Uuid, HashSet<Uuid>> = HashMap::new();
    if let Some(plan) = allocations {
        for assignment in &plan.assignments {
            map.entry(assignment.task_id)
                .or_default()
                .insert(assignment.resource_id);
        }
    }
    for task in tasks {
        if let Some(owner) = task.owner_id {
            map.entry(task.id).or_default().insert(owner);
        }
    }
    map
}

fn moved_people(
    baseline: &HashMap<Uuid, HashSet<Uuid>>,
    alternative: &HashMap<Uuid, HashSet<Uuid>>,
) -> Vec<Uuid> {
    let mut moved = HashSet::new();
    let mut keys: HashSet<Uuid> = baseline.keys().copied().collect();
    keys.extend(alternative.keys().copied());
    for key in keys {
        let before = baseline.get(&key).cloned().unwrap_or_default();
        let after = alternative.get(&key).cloned().unwrap_or_default();
        if before != after {
            for id in before.symmetric_difference(&after) {
                moved.insert(*id);
            }
        }
    }
    let mut out: Vec<Uuid> = moved.into_iter().collect();
    out.sort();
    out
}

fn input_hash(
    tasks: &[PlanningTask],
    settings: &ProjectSettings,
    roster: Option<&RosterSnapshot>,
    months: i32,
) -> String {
    let mut parts = Vec::new();
    parts.push(format!("m:{months}"));
    parts.push(format!("d:{:?}", settings.working_days));
    let mut holidays: Vec<String> = settings.holidays.iter().map(|d| d.to_string()).collect();
    holidays.sort();
    parts.push(format!("h:{}", holidays.join(",")));
    parts.push(format!("r:{}", roster.map(|r| r.revision.clone()).unwrap_or_default()));
    for task in tasks {
        let deps: Vec<String> = task
            .dependencies
            .iter()
            .map(|d| format!("{}:{:?}:{}", d.predecessor_id, d.dependency_type, d.lag_days))
            .collect();
        parts.push(format!(
            "{}:{}:{:?}:{}:{}:{}:{:?}",
            task.id,
            task.name,
            task.kind,
            task.duration_days.unwrap_or(0),
            task.percent_complete,
            task.start_constraint.map(|d| d.to_string()).unwrap_or_default(),
            deps
        ));
    }
    let text = parts.join("|");
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn next_calendar_month_boundary(target: NaiveDate, finish: NaiveDate, calendar: &WorkCalendar) -> f32 {
    if finish <= target {
        return 0.0;
    }
    let months = whole_months_between(target, finish);
    let plus_two = super::calendar::add_calendar_months(target, 2);
    if finish >= calendar.snap(plus_two) && months < 2.0 {
        2.0
    } else {
        months
    }
}

fn serial_bottleneck(
    tasks: &[PlanningTask],
    schedule: &ScheduleOutput,
    role_hint: &str,
    deficit_days: i64,
) -> Option<Bottleneck> {
    let mut critical: Vec<&TaskScheduleEntry> = schedule
        .tasks
        .iter()
        .filter(|e| e.is_critical && !e.is_milestone)
        .collect();
    if critical.is_empty() {
        return None;
    }
    critical.sort_by_key(|e| (e.early_start, e.early_finish, e.wbs.clone()));
    let first = critical.first()?.clone();
    let last = critical.last()?;
    let names: Vec<String> = critical.iter().map(|e| e.name.clone()).collect();
    let gate = tasks
        .iter()
        .filter(|t| t.kind == PlanningTaskKind::Milestone)
        .max_by_key(|t| t.wbs.clone());
    let _ = last;
    Some(Bottleneck {
        resource_id: None,
        resource_name: "dependency chain".to_string(),
        scarce_role: role_hint.to_string(),
        date_start: first.early_start,
        date_end: schedule.project_finish,
        deficit_hours: round2(deficit_days.max(0) as f32 * 8.0),
        affected_gate_id: gate.map(|g| g.id),
        affected_gate_name: gate.map(|g| g.name.clone()),
        reason: format!("Controlling serial activities: {}", names.join(" -> ")),
        alternatives: vec![
            "Extend the requested date or reduce approved scope; no qualified resource change shortens a hard dependency chain.".to_string(),
        ],
    })
}

pub fn simulate_earlier(
    tasks: &[PlanningTask],
    settings: &ProjectSettings,
    project_start: NaiveDate,
    roster: Option<&RosterSnapshot>,
    allocations: Option<&AllocationPlan>,
    request: &SimulateEarlierRequest,
    revision: u32,
) -> SimulationResult {
    let calendar = WorkCalendar::from_settings(settings);
    let months = request.months.unwrap_or(3).clamp(1, 60);
    let dep_schedule = calculate_schedule(tasks, settings, project_start, None, roster, allocations, revision);
    let baseline_run = if roster.is_some() {
        run_capacity_schedule(tasks, settings, project_start, None, roster, false, revision)
    } else {
        CapacityRun {
            schedule: dep_schedule.clone(),
            task_members: baseline_member_map(tasks, allocations),
            peak_load: 0.0,
            proposed_tasks: tasks.to_vec(),
        }
    };
    let original_finish = if roster.is_some() {
        baseline_run.schedule.project_finish
    } else {
        dep_schedule.project_finish
    };
    let requested_target = subtract_months(original_finish, months);
    let target_option = Some(requested_target);
    let baseline_members = baseline_member_map(tasks, allocations);
    let mut risks = Vec::new();
    if let Some(report) = request.reporting_date {
        for task in tasks {
            if let Some(actual) = task.actual_finish {
                if actual > report {
                    risks.push(format!(
                        "stale_actuals: '{}' has actual finish {} after reporting date {}; review before relying on forecast.",
                        task.name, actual, report
                    ));
                }
            }
            if task.percent_complete > 0 && task.actual_start.is_none() {
                risks.push(format!(
                    "stale_actuals: '{}' is {}% complete without an actual start; preserved as reported.",
                    task.name, task.percent_complete
                ));
            }
        }
    }
    risks.sort();
    risks.dedup();
    let goal_milestones: Vec<&PlanningTask> = tasks
        .iter()
        .filter(|t| t.goal_id.is_some() && (t.kind == PlanningTaskKind::Milestone || t.is_approval_gate))
        .collect();

    let mut alternatives: Vec<SimulationAlternative> = Vec::new();
    let unchanged_finish = baseline_run.schedule.project_finish;
    let unchanged_gap_days = if unchanged_finish > requested_target {
        calendar.count_working_days(requested_target, unchanged_finish)
    } else {
        0
    };
    alternatives.push(SimulationAlternative {
        id: "unchanged".to_string(),
        label: "Plano aprovado sem alteracoes".to_string(),
        feasible: unchanged_finish <= requested_target,
        finish_date: unchanged_finish,
        gap_months: next_calendar_month_boundary(requested_target, unchanged_finish, &calendar),
        gap_days: unchanged_gap_days,
        moved_people: Vec::new(),
        peak_load: baseline_run.peak_load,
        cost_delta: 0.0,
        driving_path: baseline_run.schedule.critical_path.clone(),
        controlling_activities: baseline_run
            .schedule
            .tasks
            .iter()
            .filter(|e| e.is_critical && !e.is_milestone)
            .map(|e| e.name.clone())
            .collect(),
        bottleneck: if unchanged_finish > requested_target {
            serial_bottleneck(
                tasks,
                &baseline_run.schedule,
                "approved plan",
                unchanged_gap_days,
            )
        } else {
            None
        },
        residual_risks: risks.clone(),
        assumptions: vec![
            "Baseline and approved scope preserved.".to_string(),
            "No overtime, contractors or roster growth.".to_string(),
        ],
        goals_effects: goal_effects(tasks, &baseline_run.schedule, &baseline_run.schedule, &goal_milestones),
        explanation: format!(
            "Plano atual termina em {}; alvo solicitado e {}.",
            unchanged_finish, requested_target
        ),
        proposed_tasks: Vec::new(),
    });

    // Alternative 1 — reallocate existing qualified staff.
    let realloc_run = run_capacity_schedule(tasks, settings, project_start, target_option, roster, true, revision);
    let realloc_finish = realloc_run.schedule.project_finish;
    let realloc_gap_days = if realloc_finish > requested_target {
        calendar.count_working_days(requested_target, realloc_finish)
    } else {
        0
    };
    let realloc_moved = moved_people(&baseline_members, &realloc_run.task_members);
    let realloc_cost_delta = round2_f64(realloc_run.schedule.cost.known_cost - baseline_run.schedule.cost.known_cost);
    let realloc_feasible = realloc_finish <= requested_target;
    alternatives.push(SimulationAlternative {
        id: "reallocate".to_string(),
        label: "Realocar equipe existente qualificada".to_string(),
        feasible: realloc_feasible,
        finish_date: realloc_finish,
        gap_months: next_calendar_month_boundary(requested_target, realloc_finish, &calendar),
        gap_days: realloc_gap_days,
        moved_people: realloc_moved.clone(),
        peak_load: realloc_run.peak_load,
        cost_delta: if roster.is_some() { realloc_cost_delta } else { 0.0 },
        driving_path: realloc_run.schedule.critical_path.clone(),
        controlling_activities: realloc_run
            .schedule
            .tasks
            .iter()
            .filter(|e| e.is_critical && !e.is_milestone)
            .map(|e| e.name.clone())
            .collect(),
        bottleneck: if realloc_feasible {
            None
        } else {
            serial_bottleneck(tasks, &realloc_run.schedule, "existing roster", realloc_gap_days)
        },
        residual_risks: risks.clone(),
        assumptions: vec![
            "Only existing roster members; no hiring, no overtime, no dropped deliverables.".to_string(),
            format!("Roster headcount ceiling preserved at {}.", roster.map(|r| r.members.len()).unwrap_or(0)),
            "Approval milestones and hard dependencies remain fixed.".to_string(),
        ],
        goals_effects: goal_effects(tasks, &baseline_run.schedule, &realloc_run.schedule, &goal_milestones),
        explanation: if realloc_feasible {
            format!("Realocando {} pessoa(s) qualificada(s), entrega em {} (alvo {}).", realloc_moved.len(), realloc_finish, requested_target)
        } else {
            format!("Mesmo realocando equipe, entrega em {}; faltam {} dias uteis para o alvo {}.", realloc_finish, realloc_gap_days, requested_target)
        },
        proposed_tasks: realloc_run.proposed_tasks,
    });

    // Alternative 2 — overlap only packages whose dependencies explicitly allow it.
    let mut overlapped: Vec<PlanningTask> = tasks.to_vec();
    let mut changed_overlap = false;
    for task in &mut overlapped {
        if task.kind != PlanningTaskKind::Work || task.is_approval_gate {
            continue;
        }
        for dep in &mut task.dependencies {
            if dep.allow_overlap && dep.hard {
                dep.dependency_type = DependencyType::StartToStart;
                dep.lag_days = 0;
                changed_overlap = true;
            }
        }
    }
    if changed_overlap {
        let overlap_run = run_capacity_schedule(
            &overlapped,
            settings,
            project_start,
            target_option,
            roster,
            true,
            revision,
        );
        let overlap_finish = overlap_run.schedule.project_finish;
        let overlap_gap_days = if overlap_finish > requested_target {
            calendar.count_working_days(requested_target, overlap_finish)
        } else {
            0
        };
        let overlap_feasible = overlap_finish <= requested_target;
        let overlap_moved = moved_people(&baseline_members, &overlap_run.task_members);
        let overlap_cost = round2_f64(overlap_run.schedule.cost.known_cost - baseline_run.schedule.cost.known_cost);
        alternatives.push(SimulationAlternative {
            id: "overlap".to_string(),
            label: "Sobrepor pacotes com dependencia permissiva".to_string(),
            feasible: overlap_feasible,
            finish_date: overlap_finish,
            gap_months: next_calendar_month_boundary(requested_target, overlap_finish, &calendar),
            gap_days: overlap_gap_days,
            moved_people: overlap_moved.clone(),
            peak_load: overlap_run.peak_load,
            cost_delta: if roster.is_some() { overlap_cost } else { 0.0 },
            driving_path: overlap_run.schedule.critical_path.clone(),
            controlling_activities: overlap_run
                .schedule
                .tasks
                .iter()
                .filter(|e| e.is_critical && !e.is_milestone)
                .map(|e| e.name.clone())
                .collect(),
            bottleneck: if overlap_feasible {
                None
            } else {
                serial_bottleneck(tasks, &overlap_run.schedule, "dependency chain", overlap_gap_days)
            },
            residual_risks: risks.clone(),
            assumptions: vec![
                "Only links marked allow_overlap were overlapped; mandatory review gates untouched.".to_string(),
                "Same roster, no overtime and no scope change.".to_string(),
            ],
            goals_effects: goal_effects(tasks, &baseline_run.schedule, &overlap_run.schedule, &goal_milestones),
            explanation: if overlap_feasible {
                format!("Sobrepondo pacotes permitidos, entrega em {} (alvo {}).", overlap_finish, requested_target)
            } else {
                format!("Sobreposicao permitida ainda termina em {}; faltam {} dias uteis.", overlap_finish, overlap_gap_days)
            },
            proposed_tasks: overlap_run.proposed_tasks,
        });
    }

    let feasible_count = alternatives.iter().filter(|a| a.feasible).count();
    let explanation = if feasible_count > 0 {
        format!(
            "Alvo {} viavel por {} alternativa(s) dentro do quadro atual de {} pessoa(s).",
            requested_target,
            feasible_count,
            roster.map(|r| r.members.len()).unwrap_or(0)
        )
    } else {
        let best = alternatives
            .iter()
            .filter(|a| a.id != "unchanged")
            .min_by_key(|a| a.finish_date)
            .cloned()
            .unwrap_or_else(|| alternatives.first().cloned().unwrap_or_else(|| SimulationAlternative {
                id: String::new(),
                label: String::new(),
                feasible: false,
                finish_date: original_finish,
                gap_months: 0.0,
                gap_days: 0,
                moved_people: Vec::new(),
                peak_load: 0.0,
                cost_delta: 0.0,
                driving_path: Vec::new(),
                controlling_activities: Vec::new(),
                bottleneck: None,
                residual_risks: Vec::new(),
                assumptions: Vec::new(),
                goals_effects: Vec::new(),
                explanation: String::new(),
                proposed_tasks: Vec::new(),
            }));
        format!(
            "Alvo {} inviavel sem contratar ou alterar o plano aprovado: melhor alternativa termina em {} ({} meses de diferenca).",
            requested_target, best.finish_date, best.gap_months
        )
    };
    let selected = if request.reject_all.unwrap_or(false) {
        None
    } else {
        request.selected_alternative_id.clone().filter(|id| {
            alternatives
                .iter()
                .any(|a| a.id == *id && a.feasible)
        })
    };
    let _ = sorted_members(roster, &calendar, project_start);
    SimulationResult {
        revision,
        input_hash: input_hash(tasks, settings, roster, months),
        original_finish,
        requested_target,
        months_earlier: months,
        baseline_preserved: selected.is_none(),
        roster_headcount: roster.map(|r| r.members.len() as u32).unwrap_or(0),
        alternatives,
        selected_alternative_id: selected,
        explanation,
    }
}

fn goal_effects(
    tasks: &[PlanningTask],
    before: &ScheduleOutput,
    after: &ScheduleOutput,
    milestones: &[&PlanningTask],
) -> Vec<GoalEffect> {
    let mut out = Vec::new();
    for milestone in milestones {
        let Some(goal_id) = milestone.goal_id else {
            continue;
        };
        let before_entry = before.tasks.iter().find(|e| e.task_id == milestone.id);
        let after_entry = after.tasks.iter().find(|e| e.task_id == milestone.id);
        if let (Some(b), Some(a)) = (before_entry, after_entry) {
            out.push(GoalEffect {
                milestone_id: milestone.id,
                goal_id,
                original_date: b.early_finish,
                proposed_date: a.early_finish,
                delta_days: (a.early_finish - b.early_finish).num_days(),
            });
        }
    }
    let _ = tasks;
    out
}
