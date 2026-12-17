//! #4288 — versioned planning CPM. Consumes the validated draft network,
//! preserves zero-duration milestones (a review gate lands on the predecessor
//! finish boundary), resolves calendars, lags and elapsed lead waits, tracks
//! effort/cost with partial totals and returns early/late dates + float plus
//! distinct final resource-constrained dates for Gantt, Chat and leveling.

mod cost;
mod resource;

use std::collections::{HashMap, HashSet, VecDeque};

use chrono::NaiveDate;
use uuid::Uuid;

use crate::project::{DependencyType, ProjectSettings};

use super::calendar::{add_days, WorkCalendar};
use super::types::*;

#[derive(Debug, Clone, Copy)]
struct Edge {
    pred: Uuid,
    succ: Uuid,
    kind: DependencyType,
    lag: i32,
}

/// Working duration in days. Zero-duration milestones and approval gates
/// occupy no working day; an explicit positive duration is fixed duration,
/// while no stored duration is effort-driven from the estimate range.
fn work_days(task: &PlanningTask, calendar: &WorkCalendar) -> u32 {
    if task.kind == PlanningTaskKind::Milestone || task.is_approval_gate {
        return 0;
    }
    match task.duration_days {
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
    }
}

/// Supplier/approval lead time is an elapsed calendar wait, not working effort.
fn wait_days(task: &PlanningTask) -> i64 {
    if task.kind == PlanningTaskKind::Milestone || task.is_approval_gate {
        0
    } else {
        i64::from(task.lead_time_days)
    }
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

fn finish_from_start(
    calendar: &WorkCalendar,
    start: NaiveDate,
    work: u32,
    wait: i64,
) -> NaiveDate {
    let work_finish = if work == 0 {
        start
    } else {
        calendar.shift(start, i64::from(work) - 1)
    };
    if wait > 0 {
        add_days(work_finish, wait)
    } else {
        work_finish
    }
}

fn start_from_finish(
    calendar: &WorkCalendar,
    finish: NaiveDate,
    work: u32,
    wait: i64,
) -> NaiveDate {
    let work_finish = if wait > 0 {
        add_days(finish, -wait)
    } else {
        finish
    };
    if work == 0 {
        work_finish
    } else {
        calendar.shift(work_finish, -(i64::from(work) - 1))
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
    succ_work: u32,
    succ_wait: i64,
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
                start_from_finish(calendar, need_finish, succ_work, succ_wait)
            }
        }
        DependencyType::StartToFinish => {
            let need_finish = calendar.shift(pred_start, i64::from(edge.lag));
            if succ_is_milestone {
                need_finish
            } else {
                start_from_finish(calendar, need_finish, succ_work, succ_wait)
            }
        }
    }
}

fn pred_bound_from_succ(
    calendar: &WorkCalendar,
    edge: &Edge,
    pred_work: u32,
    pred_wait: i64,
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
            let bound_finish =
                finish_from_start(calendar, bound_start, pred_work, pred_wait);
            (bound_finish, Some(bound_start))
        }
        DependencyType::FinishToFinish => {
            let bound = calendar.shift(succ_late_finish, -i64::from(edge.lag));
            (bound, None)
        }
        DependencyType::StartToFinish => {
            let bound_start = calendar.shift(succ_late_finish, -i64::from(edge.lag));
            let bound_finish =
                finish_from_start(calendar, bound_start, pred_work, pred_wait);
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

fn apply_resource_dates(
    tasks: &[PlanningTask],
    entries: &mut [TaskScheduleEntry],
    schedule: &resource::ResourceSchedule,
) {
    if schedule.finish.is_none() {
        return;
    }
    let early_by_id: HashMap<Uuid, (NaiveDate, NaiveDate)> = entries
        .iter()
        .map(|entry| (entry.task_id, (entry.early_start, entry.early_finish)))
        .collect();
    let by_id: HashMap<Uuid, &PlanningTask> =
        tasks.iter().map(|task| (task.id, task)).collect();
    let mut constrained: HashMap<Uuid, (NaiveDate, NaiveDate)> =
        schedule.task_dates.clone();

    let mut milestone_ids: Vec<Uuid> = tasks
        .iter()
        .filter(|task| task.kind == PlanningTaskKind::Milestone || task.is_approval_gate)
        .map(|task| task.id)
        .filter(|id| !constrained.contains_key(id))
        .collect();
    milestone_ids.sort_by_key(|id| {
        early_by_id
            .get(id)
            .map(|(start, _)| *start)
            .unwrap_or(NaiveDate::MAX)
    });
    for id in milestone_ids {
        let Some(task) = by_id.get(&id).copied() else {
            continue;
        };
        let driven = task
            .dependencies
            .iter()
            .filter_map(|dependency| {
                constrained
                    .get(&dependency.predecessor_id)
                    .map(|(_, finish)| *finish)
                    .or_else(|| {
                        early_by_id
                            .get(&dependency.predecessor_id)
                            .map(|(_, finish)| *finish)
                    })
            })
            .max()
            .or_else(|| early_by_id.get(&id).map(|(_, finish)| *finish));
        if let Some(date) = driven {
            constrained.insert(id, (date, date));
        }
    }

    for task in tasks
        .iter()
        .filter(|task| task.kind == PlanningTaskKind::Summary)
    {
        let descendants = descendant_leaves(task.id, tasks);
        let starts: Vec<NaiveDate> = descendants
            .iter()
            .filter_map(|id| constrained.get(id).map(|(start, _)| *start))
            .collect();
        let finishes: Vec<NaiveDate> = descendants
            .iter()
            .filter_map(|id| constrained.get(id).map(|(_, finish)| *finish))
            .collect();
        if let (Some(start), Some(finish)) = (
            starts.into_iter().min(),
            finishes.into_iter().max(),
        ) {
            constrained.insert(task.id, (start, finish));
        }
    }

    for entry in entries.iter_mut() {
        if let Some((start, finish)) = constrained.get(&entry.task_id).copied() {
            entry.resource_constrained_start = Some(start);
            entry.resource_constrained_finish = Some(finish);
        }
    }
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
    let mut work_map: HashMap<Uuid, u32> = HashMap::new();
    let mut driven_by: HashMap<Uuid, Vec<Uuid>> = HashMap::new();

    while let Some(id) = queue.pop_front() {
        let Some(task) = by_id.get(&id).copied() else {
            continue;
        };
        let work = work_days(task, &calendar);
        let wait = wait_days(task);
        work_map.insert(id, work);
        let base = base_start(&calendar, origin, task);
        let mut chosen = base;
        let mut drivers: Vec<(Uuid, NaiveDate)> = Vec::new();
        let is_milestone = work == 0;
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
                work,
                wait,
            );
            let snapped = calendar.snap(need);
            if snapped > chosen {
                chosen = snapped;
            }
            drivers.push((edge.pred, snapped));
        }
        let finish = finish_from_start(&calendar, chosen, work, wait);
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
            let work = work_days(task, &calendar);
            let wait = wait_days(task);
            work_map.insert(*id, work);
            let start = base_start(&calendar, origin, task);
            early.insert(*id, (start, finish_from_start(&calendar, start, work, wait)));
            flags.insert(*id, "dependency cycle".to_string());
        }
    }

    let mut unsupported_constraints = Vec::new();
    for task in tasks {
        if task.kind == PlanningTaskKind::Summary && !task.dependencies.is_empty() {
            let message = format!(
                "Summary row '{}' has dependencies; only leaf tasks drive the schedule.",
                task.name
            );
            unsupported_constraints.push(message);
            flags
                .entry(task.id)
                .or_insert_with(|| "unsupported constraint: summary dependencies".to_string());
        }
        if task.allow_overlap
            || task.dependencies.iter().any(|dep| dep.allow_overlap)
        {
            let message = format!(
                "Task '{}' requests dependency overlap; treated as standard links unless an explicit overlap simulation is selected.",
                task.name
            );
            unsupported_constraints.push(message);
            flags
                .entry(task.id)
                .or_insert_with(|| "unsupported constraint: dependency overlap".to_string());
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

    let mut late_starts: HashMap<Uuid, NaiveDate> = HashMap::new();
    let mut late_finishes: HashMap<Uuid, NaiveDate> = HashMap::new();
    for id in processed.iter().chain(cycles.iter()) {
        let Some((_, finish)) = early.get(id).copied() else {
            continue;
        };
        let work = work_map.get(id).copied().unwrap_or(0);
        let wait = by_id.get(id).map(|task| wait_days(task)).unwrap_or(0);
        let lf = if cycles.contains(id) { finish } else { project_finish };
        late_finishes.insert(*id, lf);
        late_starts.insert(*id, start_from_finish(&calendar, lf, work, wait));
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
        let succ_is_milestone = work_map.get(id).copied().unwrap_or(0) == 0;
        for edge in incoming.get(id).cloned().unwrap_or_default() {
            let pred_work = work_map.get(&edge.pred).copied().unwrap_or(0);
            let pred_wait = by_id
                .get(&edge.pred)
                .map(|task| wait_days(task))
                .unwrap_or(0);
            let (bound_finish, bound_start) = pred_bound_from_succ(
                &calendar,
                &edge,
                pred_work,
                pred_wait,
                succ_late_start,
                succ_late_finish,
                succ_is_milestone,
            );
            let old_finish = late_finishes
                .get(&edge.pred)
                .copied()
                .unwrap_or(bound_finish);
            let old_start = late_starts
                .get(&edge.pred)
                .copied()
                .unwrap_or(bound_start.unwrap_or(bound_finish));
            let new_finish = old_finish.min(bound_finish);
            let new_start = match bound_start {
                Some(start) => old_start.min(start),
                None => start_from_finish(&calendar, new_finish, pred_work, pred_wait),
            };
            let new_finish = new_finish.max(new_start);
            late_finishes.insert(edge.pred, new_finish);
            late_starts.insert(edge.pred, new_start);
        }
    }
    let mut near_critical: Vec<Uuid> = Vec::new();
    let mut entries: Vec<TaskScheduleEntry> = Vec::new();
    let mut work_hours_by_task: HashMap<Uuid, f32> = HashMap::new();

    for id in order
        .iter()
        .chain(cycles.iter().filter(|id| !order.contains(*id)))
    {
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
        if !is_critical && !is_cycle && total_float <= 2 {
            near_critical.push(*id);
        }
        let work = work_map.get(id).copied().unwrap_or(0);
        let duration = if task.kind == PlanningTaskKind::Milestone {
            0
        } else {
            work
        };
        let work_hours = task_work_hours(task, duration, &calendar);
        work_hours_by_task.insert(*id, work_hours);
        let mut free_float = total_float;
        let outgoing_edges = outgoing.get(id).cloned().unwrap_or_default();
        if !outgoing_edges.is_empty() {
            let mut tightest = i64::MAX;
            for edge in &outgoing_edges {
                let Some((succ_es, succ_ef)) = early.get(&edge.succ).copied() else {
                    continue;
                };
                let succ_milestone = work_map.get(&edge.succ).copied().unwrap_or(0) == 0;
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
                        let need = calendar.shift(es, i64::from(edge.lag));
                        calendar.count_working_days(need, succ_es).max(0)
                    }
                    DependencyType::FinishToFinish => {
                        let need_finish = calendar.shift(ef, i64::from(edge.lag));
                        calendar
                            .count_working_days(need_finish, succ_ef)
                            .max(0)
                    }
                    DependencyType::StartToFinish => {
                        let allowed_start =
                            calendar.shift(succ_ef, -i64::from(edge.lag));
                        calendar.count_working_days(es, allowed_start).max(0)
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
        let mut flagged = flags.get(id).cloned();
        if flagged.is_none() && ls < es {
            flagged = Some(format!(
                "negative slack: late start {} before early start {}",
                ls, es
            ));
        }
        if flagged.is_none() {
            if let Some(target) = target_finish {
                if ef > target {
                    flagged = Some(format!(
                        "finishes {} after requested target {}",
                        ef, target
                    ));
                }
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
            is_milestone: task.kind == PlanningTaskKind::Milestone
                || (task.is_approval_gate && work == 0),
            duration_days: duration,
            work_hours,
            resource_constrained_start: None,
            resource_constrained_finish: None,
            driving_predecessors: driven_by.get(id).cloned().unwrap_or_default(),
            flagged,
            source_start_constraint: task.start_constraint,
            user_locked: task.locked,
            pinned: task.pinned,
            manual: task.manual,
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
            flagged: flags.get(&task.id).cloned(),
            source_start_constraint: task.start_constraint,
            user_locked: task.locked,
            pinned: task.pinned,
            manual: task.manual,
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

    let cost_calculation = cost::calculate_cost(
        tasks,
        &work_hours_by_task,
        &calendar,
        settings,
        roster,
        allocations,
    );
    let cost = cost_calculation.summary;

    let shortfall = match target_finish {
        Some(target) if project_finish > target => {
            calendar.late_working_days(target, project_finish)
        }
        _ => 0,
    };
    let meets_target = target_finish.map(|t| project_finish <= t).unwrap_or(true);

    let resource_schedule =
        resource::calculate_resource_schedule(tasks, &entries, &calendar, roster, allocations);
    let resource_finish = resource_schedule.finish;
    let overload = resource_schedule.overload_hours;
    apply_resource_dates(tasks, &mut entries, &resource_schedule);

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
                .rev()
                .filter_map(|id| by_id.get(id).map(|t| t.name.clone()))
                .collect();
            traces.push(MilestoneTrace {
                milestone_id: task.id,
                milestone_name: task.name.clone(),
                date: entry.early_finish,
                chain: chain.clone(),
                explanation: format!(
                    "{} on {} is driven by {}",
                    task.name,
                    entry.early_finish,
                    if names.is_empty() {
                        "the initial restriction".to_string()
                    } else {
                        names.join(" -> ")
                    }
                ),
            });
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
        near_critical_path: near_critical,
        cycles,
        unsupported_constraints,
        effort_by_discipline: cost_calculation.effort_by_discipline,
        unstaffed_effort: cost_calculation.unstaffed_effort,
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
