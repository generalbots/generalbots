//! #4288 — versioned planning CPM. Distinct from the persisted Gantt helper:
//! this engine consumes typed planning drafts, preserves zero-duration
//! milestones (a review gate lands on the predecessor finish boundary), tracks
//! effort/cost with partial totals and returns early/late dates + float.

use std::collections::{HashMap, HashSet, VecDeque};

use chrono::NaiveDate;
use uuid::Uuid;

use crate::project::{DependencyType, ProjectSettings};

use super::calendar::WorkCalendar;
use super::types::*;

#[derive(Debug, Clone, Copy)]
struct Dates {
    early_start: NaiveDate,
    early_finish: NaiveDate,
    late_start: NaiveDate,
    late_finish: NaiveDate,
}

#[derive(Debug, Clone, Copy)]
struct Edge {
    pred: Uuid,
    succ: Uuid,
    kind: DependencyType,
    lag: i32,
}

fn elapsed_days(task: &PlanningTask, calendar: &WorkCalendar) -> u32 {
    if task.kind == PlanningTaskKind::Milestone || task.is_approval_gate {
        return 0;
    }
    let duration = match task.duration_days {
        Some(days) if days > 0 => days,
        Some(_) => 1,
        None => {
            let hours = task
                .effort
                .as_ref()
                .map(|range| (range.low_hours + range.high_hours) * 0.5)
                .unwrap_or(calendar.hours_per_day);
            (hours / calendar.hours_per_day.max(0.1)).ceil().max(1.0) as u32
        }
    };
    duration.saturating_add(task.lead_time_days)
}

pub fn task_work_hours(task: &PlanningTask, duration_days: u32, calendar: &WorkCalendar) -> f32 {
    if task.kind != PlanningTaskKind::Work {
        return 0.0;
    }
    match &task.effort {
        Some(range) => ((range.low_hours + range.high_hours) * 0.5).max(0.0),
        None => duration_days as f32 * calendar.hours_per_day,
    }
}

fn finish_from_start(calendar: &WorkCalendar, start: NaiveDate, elapsed: u32) -> NaiveDate {
    if elapsed == 0 {
        start
    } else {
        calendar.shift(start, i64::from(elapsed) - 1)
    }
}

fn start_from_finish(calendar: &WorkCalendar, finish: NaiveDate, elapsed: u32) -> NaiveDate {
    if elapsed == 0 {
        finish
    } else {
        calendar.shift(finish, -(i64::from(elapsed) - 1))
    }
}

fn base_start(
    calendar: &WorkCalendar,
    origin: NaiveDate,
    task: &PlanningTask,
) -> NaiveDate {
    let projected = task
        .start_constraint
        .into_iter()
        .chain(task.actual_start)
        .max()
        .unwrap_or(origin);
    calendar.snap(projected.max(origin))
}

fn need_start_for_edge(
    calendar: &WorkCalendar,
    edge: &Edge,
    pred_start: NaiveDate,
    pred_finish: NaiveDate,
    succ_is_milestone: bool,
    succ_elapsed: u32,
) -> NaiveDate {
    match edge.kind {
        DependencyType::FinishToStart => {
            if succ_is_milestone {
                calendar.shift(pred_finish, i64::from(edge.lag))
            } else {
                calendar.shift(pred_finish, 1 + i64::from(edge.lag))
            }
        }
        DependencyType::StartToStart => calendar.shift(pred_start, i64::from(edge.lag)),
        DependencyType::FinishToFinish => {
            let need_finish = calendar.shift(pred_finish, i64::from(edge.lag));
            if succ_is_milestone {
                need_finish
            } else {
                start_from_finish(calendar, need_finish, succ_elapsed)
            }
        }
        DependencyType::StartToFinish => {
            let need_finish = calendar.shift(pred_start, i64::from(edge.lag));
            if succ_is_milestone {
                need_finish
            } else {
                start_from_finish(calendar, need_finish, succ_elapsed)
            }
        }
    }
}

fn pred_bound_from_succ(
    calendar: &WorkCalendar,
    edge: &Edge,
    pred_elapsed: u32,
    succ_late_start: NaiveDate,
    succ_late_finish: NaiveDate,
    succ_is_milestone: bool,
) -> (NaiveDate, Option<NaiveDate>) {
    // Returns (bound_finish, bound_start) — whichever is Some constrains pred.
    match edge.kind {
        DependencyType::FinishToStart => {
            let bound = if succ_is_milestone {
                calendar.shift(succ_late_start, -i64::from(edge.lag))
            } else {
                calendar.shift(succ_late_start, -(1 + i64::from(edge.lag)))
            };
            (bound, None)
        }
        DependencyType::StartToStart => {
            let bound_start = calendar.shift(succ_late_start, -i64::from(edge.lag));
            let bound_finish = finish_from_start(calendar, bound_start, pred_elapsed);
            (bound_finish, Some(bound_start))
        }
        DependencyType::FinishToFinish => {
            let bound = calendar.shift(succ_late_finish, -i64::from(edge.lag));
            (bound, None)
        }
        DependencyType::StartToFinish => {
            let bound_start = calendar.shift(succ_late_finish, -i64::from(edge.lag));
            let bound_finish = finish_from_start(calendar, bound_start, pred_elapsed);
            (bound_finish, Some(bound_start))
        }
    }
}

fn gather_edges(tasks: &[PlanningTask], summary_ids: &HashSet<Uuid>) -> Vec<Edge> {
    let known: HashSet<Uuid> = tasks
        .iter()
        .filter(|t| !summary_ids.contains(&t.id))
        .map(|t| t.id)
        .collect();
    let mut edges = Vec::new();
    for succ in tasks {
        if !known.contains(&succ.id) {
            continue;
        }
        for dep in &succ.dependencies {
            if dep.predecessor_id == succ.id || !known.contains(&dep.predecessor_id) {
                continue;
            }
            edges.push(Edge {
                pred: dep.predecessor_id,
                succ: succ.id,
                kind: dep.dependency_type,
                lag: dep.lag_days,
            });
        }
    }
    edges
}

pub fn calculate_schedule(
    tasks: &[PlanningTask],
    settings: &ProjectSettings,
    project_start: NaiveDate,
    target_finish: Option<NaiveDate>,
    roster: Option<&RosterSnapshot>,
    allocations: Option<&AllocationPlan>,
    version: u32,
) -> ScheduleOutput {
    let calendar = WorkCalendar::from_settings(settings);
    let origin = calendar.snap(project_start);
    let summary_ids: HashSet<Uuid> = tasks
        .iter()
        .filter(|t| t.kind == PlanningTaskKind::Summary)
        .map(|t| t.id)
        .collect();
    let by_id: HashMap<Uuid, &PlanningTask> = tasks.iter().map(|t| (t.id, t)).collect();
    let mut order: Vec<Uuid> = Vec::new();
    for task in tasks {
        if !summary_ids.contains(&task.id) && !order.contains(&task.id) {
            order.push(task.id);
        }
    }
    let edges = gather_edges(tasks, &summary_ids);
    let mut incoming: HashMap<Uuid, Vec<Edge>> = HashMap::new();
    let mut outgoing: HashMap<Uuid, Vec<Edge>> = HashMap::new();
    let mut in_degree: HashMap<Uuid, usize> = order.iter().map(|id| (*id, 0)).collect();
    for edge in &edges {
        incoming.entry(edge.succ).or_default().push(*edge);
        outgoing.entry(edge.pred).or_default().push(*edge);
        if let Some(deg) = in_degree.get_mut(&edge.succ) {
            *deg += 1;
        }
    }
    let mut queue: VecDeque<Uuid> = order
        .iter()
        .filter(|id| in_degree.get(id).copied().unwrap_or(0) == 0)
        .copied()
        .collect();
    let mut processed: Vec<Uuid> = Vec::new();
    let mut early: HashMap<Uuid, (NaiveDate, NaiveDate)> = HashMap::new();
    let mut elapsed_map: HashMap<Uuid, u32> = HashMap::new();
    let mut driven_by: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    let mut eligible: Vec<Uuid> = Vec::new();

    while let Some(id) = queue.pop_front() {
        let Some(task) = by_id.get(&id).copied() else {
            continue;
        };
        let elapsed = elapsed_days(task, &calendar);
        elapsed_map.insert(id, elapsed);
        let base = base_start(&calendar, origin, task);
        let mut chosen = base;
        let mut drivers: Vec<(Uuid, NaiveDate)> = Vec::new();
        let is_milestone = elapsed == 0;
        for edge in incoming.get(&id).cloned().unwrap_or_default() {
            let Some((pred_start, pred_finish)) = early.get(&edge.pred).copied() else {
                continue;
            };
            let need = need_start_for_edge(
                &calendar,
                &edge,
                pred_start,
                pred_finish,
                is_milestone,
                elapsed,
            );
            let snapped = calendar.snap(need);
            if snapped > chosen {
                chosen = snapped;
            }
            drivers.push((edge.pred, snapped));
        }
        let finish = finish_from_start(&calendar, chosen, elapsed);
        let mut driving: Vec<Uuid> = drivers
            .iter()
            .filter(|(_, need)| *need == chosen && chosen > base)
            .map(|(pred, _)| *pred)
            .collect();
        if driving.is_empty() && chosen == base {
            // The base constraint drives the task; still record predecessors
            // that land on the same boundary so milestone traces stay useful.
            driving = drivers
                .iter()
                .filter(|(_, need)| *need == chosen)
                .map(|(pred, _)| *pred)
                .collect();
        }
        driving.sort();
        driving.dedup();
        driven_by.insert(id, driving);
        early.insert(id, (chosen, finish));
        eligible.push(id);
        processed.push(id);
        for edge in outgoing.get(&id).cloned().unwrap_or_default() {
            if let Some(deg) = in_degree.get_mut(&edge.succ) {
                *deg = deg.saturating_sub(1);
                if *deg == 0 {
                    queue.push_back(edge.succ);
                }
            }
        }
    }

    let processed_set: HashSet<Uuid> = processed.iter().copied().collect();
    let mut cycles: Vec<Uuid> = order
        .iter()
        .filter(|id| !processed_set.contains(*id))
        .copied()
        .collect();
    cycles.sort();
    let mut flags: HashMap<Uuid, String> = HashMap::new();
    for id in &cycles {
        if let Some(task) = by_id.get(id).copied() {
            let elapsed = elapsed_days(task, &calendar);
            elapsed_map.insert(*id, elapsed);
            let start = base_start(&calendar, origin, task);
            early.insert(*id, (start, finish_from_start(&calendar, start, elapsed)));
            flags.insert(*id, "dependency cycle".to_string());
        }
    }

    let project_start = early
        .values()
        .map(|(s, _)| *s)
        .min()
        .unwrap_or(origin);
    let project_finish = early
        .values()
        .map(|(_, f)| *f)
        .max()
        .unwrap_or(origin);

    let mut late: HashMap<Uuid, NaiveDate> = HashMap::new();
    for id in processed.iter().chain(cycles.iter()) {
        let Some((start, finish)) = early.get(id).copied() else {
            continue;
        };
        let elapsed = elapsed_map.get(id).copied().unwrap_or(0);
        let late_finish = if cycles.contains(id) {
            finish
        } else {
            project_finish
        };
        let late_start = start_from_finish(&calendar, late_finish, elapsed);
        let _ = start;
        late.insert(*id, late_finish);
        late.insert(
            *id,
            if late_start > late_finish {
                late_finish
            } else {
                late_start
            },
        );
        // Store late_start under a composite key via late_start_map.
    }

    // Separate map keeps late_start explicit.
    let mut late_starts: HashMap<Uuid, NaiveDate> = HashMap::new();
    let mut late_finishes: HashMap<Uuid, NaiveDate> = HashMap::new();
    for id in processed.iter().chain(cycles.iter()) {
        let Some((_, finish)) = early.get(id).copied() else {
            continue;
        };
        let elapsed = elapsed_map.get(id).copied().unwrap_or(0);
        let lf = if cycles.contains(id) { finish } else { project_finish };
        late_finishes.insert(*id, lf);
        late_starts.insert(*id, start_from_finish(&calendar, lf, elapsed));
    }
    for id in processed.iter().rev() {
        if cycles.contains(id) {
            continue;
        }
        let Some(succ_late_start) = late_starts.get(id).copied() else {
            continue;
        };
        let Some(succ_late_finish) = late_finishes.get(id).copied() else {
            continue;
        };
        let succ_is_milestone = elapsed_map.get(id).copied().unwrap_or(0) == 0;
        for edge in incoming.get(id).cloned().unwrap_or_default() {
            let pred_elapsed = elapsed_map.get(&edge.pred).copied().unwrap_or(0);
            let (bound_finish, bound_start) = pred_bound_from_succ(
                &calendar,
                &edge,
                pred_elapsed,
                succ_late_start,
                succ_late_finish,
                succ_is_milestone,
            );
            let old_finish = late_finishes.get(&edge.pred).copied().unwrap_or(bound_finish);
            let old_start = late_starts.get(&edge.pred).copied().unwrap_or(bound_start.unwrap_or(bound_finish));
            let new_finish = old_finish.min(bound_finish);
            let new_start = match bound_start {
                Some(start) => old_start.min(start),
                None => start_from_finish(&calendar, new_finish, pred_elapsed),
            };
            let new_finish = new_finish.max(new_start);
            late_finishes.insert(edge.pred, new_finish);
            late_starts.insert(edge.pred, new_start);
        }
    }
    let _ = late;

    let mut critical: Vec<Uuid> = Vec::new();
    let mut near_critical: Vec<Uuid> = Vec::new();
    let mut entries: Vec<TaskScheduleEntry> = Vec::new();
    let mut work_hours_by_task: HashMap<Uuid, f32> = HashMap::new();
    let mut total_work_hours = 0.0_f32;

    for id in order.iter().chain(cycles.iter().filter(|id| !order.contains(id))) {
        let Some(task) = by_id.get(id).copied() else {
            continue;
        };
        let Some((es, ef)) = early.get(id).copied() else {
            continue;
        };
        let ls = late_starts.get(id).copied().unwrap_or(es);
        let lf = late_finishes.get(id).copied().unwrap_or(ef);
        let total_float = calendar.count_working_days(es, ls).max(0);
        let is_cycle = cycles.contains(id);
        let is_critical = !is_cycle && total_float == 0;
        if is_critical {
            critical.push(*id);
        } else if !is_cycle && total_float <= 2 {
            near_critical.push(*id);
        }
        let elapsed = elapsed_map.get(id).copied().unwrap_or(0);
        let duration = if task.kind == PlanningTaskKind::Milestone {
            0
        } else {
            elapsed.saturating_sub(task.lead_time_days)
        };
        let work_hours = task_work_hours(task, duration, &calendar);
        work_hours_by_task.insert(*id, work_hours);
        total_work_hours += work_hours;
        let mut free_float = total_float;
        let outgoing_edges = outgoing.get(id).cloned().unwrap_or_default();
        if !outgoing_edges.is_empty() {
            let mut tightest = i64::MAX;
            for edge in &outgoing_edges {
                let Some((succ_es, _succ_ef)) = early.get(&edge.succ).copied() else {
                    continue;
                };
                let succ_milestone = elapsed_map.get(&edge.succ).copied().unwrap_or(0) == 0;
                let succ_elapsed = elapsed_map.get(&edge.succ).copied().unwrap_or(0);
                let slack = match edge.kind {
                    DependencyType::FinishToStart => {
                        let need = if succ_milestone {
                            calendar.shift(ef, i64::from(edge.lag))
                        } else {
                            calendar.shift(ef, 1 + i64::from(edge.lag))
                        };
                        calendar.count_working_days(need, succ_es).max(0)
                    }
                    DependencyType::StartToStart => {
                        let need = calendar.shift(es, 1 + i64::from(edge.lag));
                        calendar.count_working_days(need, succ_es).max(0)
                    }
                    DependencyType::FinishToFinish | DependencyType::StartToFinish => {
                        if succ_elapsed == 0 { total_float } else { total_float }
                    }
                };
                if slack < tightest {
                    tightest = slack;
                }
            }
            if tightest != i64::MAX {
                free_float = tightest.min(total_float).max(0);
            }
        }
        entries.push(TaskScheduleEntry {
            task_id: *id,
            name: task.name.clone(),
            wbs: task.wbs.clone(),
            early_start: es,
            early_finish: ef,
            late_start: ls,
            late_finish: lf,
            total_float_days: total_float,
            free_float_days: free_float,
            is_critical,
            is_near_critical: !is_cycle && total_float > 0 && total_float <= 2,
            is_milestone: task.kind == PlanningTaskKind::Milestone,
            duration_days: duration,
            work_hours,
            resource_constrained_start: None,
            resource_constrained_finish: None,
            driving_predecessors: driven_by.get(id).cloned().unwrap_or_default(),
            flagged: flags.get(id).cloned(),
        });
    }

    // Summaries roll up the leaf schedule bounds, never counted twice in effort.
    for task in tasks {
        if task.kind != PlanningTaskKind::Summary {
            continue;
        }
        let descendants = descendant_leaves(task.id, tasks);
        let starts: Vec<NaiveDate> = descendants
            .iter()
            .filter_map(|id| early.get(id).map(|(s, _)| *s))
            .collect();
        let finishes: Vec<NaiveDate> = descendants
            .iter()
            .filter_map(|id| early.get(id).map(|(_, f)| *f))
            .collect();
        let es = starts.iter().copied().min().unwrap_or(origin);
        let ef = finishes.iter().copied().max().unwrap_or(es);
        let ls = descendants
            .iter()
            .filter_map(|id| late_starts.get(id).copied())
            .min()
            .unwrap_or(es);
        let lf = descendants
            .iter()
            .filter_map(|id| late_finishes.get(id).copied())
            .max()
            .unwrap_or(ef);
        entries.push(TaskScheduleEntry {
            task_id: task.id,
            name: task.name.clone(),
            wbs: task.wbs.clone(),
            early_start: es,
            early_finish: ef,
            late_start: ls,
            late_finish: lf,
            total_float_days: 0,
            free_float_days: 0,
            is_critical: false,
            is_near_critical: false,
            is_milestone: false,
            duration_days: task.duration_days.unwrap_or(0),
            work_hours: 0.0,
            resource_constrained_start: None,
            resource_constrained_finish: None,
            driving_predecessors: Vec::new(),
            flagged: None,
        });
    }
    entries.sort_by(|a, b| a.wbs.cmp(&b.wbs));

    let mut critical_path: Vec<Uuid> = entries
        .iter()
        .filter(|e| e.is_critical && !summary_ids.contains(&e.task_id))
        .map(|e| e.task_id)
        .collect();
    critical_path.sort_by_key(|id| {
        entries
            .iter()
            .find(|e| e.task_id == *id)
            .map(|e| (e.early_start, e.early_finish, e.wbs.clone()))
            .unwrap_or((project_start, project_finish, String::new()))
    });
    let near_critical_path: Vec<Uuid> = near_critical;
    let _ = critical;

    let mut discipline_hours: HashMap<String, f32> = HashMap::new();
    let mut unstaffed_by_discipline: HashMap<String, f32> = HashMap::new();
    let resource_by_id: HashMap<Uuid, &RosterMember> = roster
        .map(|r| r.members.iter().map(|m| (m.id, m)).collect())
        .unwrap_or_default();
    let assignments_by_task: HashMap<Uuid, Vec<&ProposedAssignment>> = allocations
        .map(|plan| {
            let mut map: HashMap<Uuid, Vec<&ProposedAssignment>> = HashMap::new();
            for assignment in &plan.assignments {
                map.entry(assignment.task_id).or_default().push(assignment);
            }
            map
        })
        .unwrap_or_default();

    let mut known_cost = 0.0_f64;
    let mut unrated_hours = 0.0_f32;
    let mut unstaffed_hours = 0.0_f32;
    let mut total_low = 0.0_f32;
    let mut total_high = 0.0_f32;
    let mut total_effort = 0.0_f32;
    for task in tasks {
        if task.kind != PlanningTaskKind::Work {
            continue;
        }
        let hours = work_hours_by_task
            .get(&task.id)
            .copied()
            .map(|h| if h > 0.0 { h } else { task_work_hours(task, task.duration_days.unwrap_or(1), &calendar) })
            .unwrap_or(0.0);
        let disciplines = if task.required_disciplines.is_empty() {
            vec!["unassigned".to_string()]
        } else {
            task.required_disciplines.clone()
        };
        let share = hours / disciplines.len().max(1) as f32;
        for discipline in &disciplines {
            *discipline_hours.entry(discipline.clone()).or_insert(0.0) += share;
        }
        if let Some(effort) = &task.effort {
            total_low += effort.low_hours;
            total_high += effort.high_hours;
        } else {
            total_low += hours;
            total_high += hours;
        }
        total_effort += hours;
        let task_assignments = assignments_by_task.get(&task.id).cloned().unwrap_or_default();
        if !task_assignments.is_empty() {
            for assignment in task_assignments {
                let rate = resource_by_id
                    .get(&assignment.resource_id)
                    .and_then(|member| member.cost_rate);
                match rate {
                    Some(value) => known_cost += f64::from(assignment.hours) * value,
                    None => unrated_hours += assignment.hours,
                }
            }
        } else if let Some(owner) = task.owner_id {
            let member = resource_by_id.get(&owner).copied();
            match member.and_then(|m| m.cost_rate) {
                Some(rate) => known_cost += f64::from(hours) * rate,
                None => {
                    if member.is_some() {
                        unrated_hours += hours;
                    } else {
                        unstaffed_hours += hours;
                    }
                }
            }
        } else {
            unstaffed_hours += hours;
        }
        if task.owner_id.is_none() && task_assignments.is_empty() {
            for discipline in &disciplines {
                *unstaffed_by_discipline.entry(discipline.clone()).or_insert(0.0) += share;
            }
        }
    }
    let mut effort_by_discipline: Vec<DisciplineEffort> = discipline_hours
        .into_iter()
        .map(|(discipline, hours)| DisciplineEffort { discipline, hours: round2(hours) })
        .collect();
    effort_by_discipline.sort_by(|a, b| a.discipline.cmp(&b.discipline));
    let mut unstaffed_effort: Vec<DisciplineEffort> = unstaffed_by_discipline
        .into_iter()
        .filter(|(_, hours)| *hours > 0.0)
        .map(|(discipline, hours)| DisciplineEffort { discipline, hours: round2(hours) })
        .collect();
    unstaffed_effort.sort_by(|a, b| a.discipline.cmp(&b.discipline));

    let ratio_low = if total_effort > 0.0 { total_low / total_effort } else { 1.0 };
    let ratio_high = if total_effort > 0.0 { total_high / total_effort } else { 1.0 };
    let cost = CostSummary {
        currency: "USD".to_string(),
        known_cost: round2_f64(known_cost),
        unrated_hours: round2(unrated_hours),
        unstaffed_hours: round2(unstaffed_hours),
        total_hours: round2(total_effort),
        partial: unrated_hours > 0.0 || unstaffed_hours > 0.0,
        low_cost: round2_f64(known_cost * f64::from(ratio_low)),
        high_cost: round2_f64(known_cost * f64::from(ratio_high)),
        summary_rows_excluded: true,
        approved_baseline: false,
    };

    let shortfall = match target_finish {
        Some(target) if project_finish > target => calendar.count_working_days(target, project_finish),
        _ => 0,
    };
    let meets_target = target_finish.map(|t| project_finish <= t).unwrap_or(true);

    let (resource_finish, overload) = super::roster::resource_profile_finish(
        tasks,
        &entries,
        roster,
        &calendar,
        allocations,
    );

    let mut traces = Vec::new();
    for entry in &entries {
        if !entry.is_milestone {
            continue;
        }
        if let Some(task) = by_id.get(&entry.task_id).copied() {
            if task.kind != PlanningTaskKind::Milestone && !task.is_approval_gate {
                continue;
            }
            let chain = trace_chain(task.id, &driven_by, &by_id);
            let names: Vec<String> = chain
                .iter()
                .filter_map(|id| by_id.get(id).map(|t| t.name.clone()))
                .collect();
            traces.push(MilestoneTrace {
                milestone_id: task.id,
                milestone_name: task.name.clone(),
                date: entry.early_finish,
                chain: chain.clone(),
                explanation: format!(
                    "{} em {} dirigido por {}",
                    task.name,
                    entry.early_finish,
                    if names.is_empty() { "restricao inicial".to_string() } else { names.join(" -> ") }
                ),
            });
        }
    }

    let mut unsupported_constraints = Vec::new();
    for task in tasks {
        if task.kind == PlanningTaskKind::Summary && !task.dependencies.is_empty() {
            unsupported_constraints.push(format!(
                "Summary row '{}' has dependencies; only leaf tasks drive the schedule.",
                task.name
            ));
        }
    }

    ScheduleOutput {
        version,
        project_start,
        project_finish,
        target_finish,
        shortfall_working_days: shortfall,
        meets_target,
        resource_constrained_finish: resource_finish,
        tasks: entries,
        critical_path,
        near_critical_path,
        cycles,
        unsupported_constraints,
        effort_by_discipline,
        unstaffed_effort,
        cost,
        resource_overload_hours: overload,
        milestone_traces: traces,
    }
}

fn descendant_leaves(root: Uuid, tasks: &[PlanningTask]) -> Vec<Uuid> {
    let mut children: HashMap<Uuid, Vec<&PlanningTask>> = HashMap::new();
    for task in tasks {
        if let Some(parent) = task.parent_id {
            children.entry(parent).or_default().push(task);
        }
    }
    let mut out = Vec::new();
    let mut stack = vec![root];
    let mut seen = HashSet::new();
    while let Some(current) = stack.pop() {
        if !seen.insert(current) {
            continue;
        }
        let Some(list) = children.get(&current) else {
            continue;
        };
        for child in list {
            if child.kind == PlanningTaskKind::Summary {
                stack.push(child.id);
            } else {
                out.push(child.id);
            }
        }
    }
    out.sort();
    out
}

fn trace_chain(
    start: Uuid,
    driven_by: &HashMap<Uuid, Vec<Uuid>>,
    by_id: &HashMap<Uuid, &PlanningTask>,
) -> Vec<Uuid> {
    let mut chain = Vec::new();
    let mut stack = vec![start];
    let mut seen = HashSet::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        chain.push(id);
        let mut preds = driven_by.get(&id).cloned().unwrap_or_default();
        preds.sort();
        for pred in preds.into_iter().rev() {
            if by_id.contains_key(&pred) {
                stack.push(pred);
            }
        }
    }
    chain
}

pub fn round2(value: f32) -> f32 {
    (value * 100.0).round() / 100.0
}

pub fn round2_f64(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

pub fn schedule_entry_for<'a>(
    schedule: &'a ScheduleOutput,
    task_id: Uuid,
) -> Option<&'a TaskScheduleEntry> {
    schedule.tasks.iter().find(|entry| entry.task_id == task_id)
}
