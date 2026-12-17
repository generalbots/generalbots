//! #4293 — legal alternative builders and explanations for acceleration.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, NaiveDate};
use uuid::Uuid;

use super::engine;
use super::types::*;
use crate::types::*;
use crate::work_time::is_working_day;

pub(super) struct BuiltPlan {
    pub(super) id: String,
    pub(super) kind: String,
    pub(super) label: String,
    pub(super) description: String,
    pub(super) tasks: Vec<ProjectTask>,
    pub(super) assignments: Vec<ResourceAssignment>,
    pub(super) moves: Vec<AccelerationMove>,
    pub(super) pinned: bool,
}

pub(super) fn task_name(task: &ProjectTask) -> String {
    if task.name.trim().is_empty() {
        task.id.to_string()
    } else {
        task.name.clone()
    }
}

pub(super) fn resource_name(resources: &HashMap<Uuid, &Resource>, id: &Uuid) -> String {
    resources
        .get(id)
        .map(|resource| resource.name.clone())
        .unwrap_or_else(|| id.to_string())
}

pub(super) fn assignment_cost(assignment: &ResourceAssignment, resource: Option<&Resource>) -> f64 {
    match resource.and_then(|value| value.standard_rate) {
        Some(rate) if assignment.work_hours > 0.0 => {
            rate.max(0.0) * f64::from(assignment.work_hours)
        }
        _ => assignment.cost.max(0.0),
    }
}

pub(super) fn reallocate_moves(
    project: &Project,
    base_tasks: &[ProjectTask],
    base_assignments: &[ResourceAssignment],
    resources: &[Resource],
    pinned: &HashSet<Uuid>,
    limit: usize,
) -> Option<(Vec<ProjectTask>, Vec<ResourceAssignment>, Vec<AccelerationMove>)> {
    let resource_map: HashMap<Uuid, &Resource> =
        resources.iter().map(|resource| (resource.id, resource)).collect();
    let task_map: HashMap<Uuid, &ProjectTask> =
        base_tasks.iter().map(|task| (task.id, task)).collect();
    let tasks = base_tasks.to_vec();
    let mut assignments = base_assignments.to_vec();
    let mut moves = Vec::new();
    let settings = &project.settings;
    for _ in 0..limit {
        let current = engine::evaluate(project, &tasks, resources, &assignments);
        let critical: HashSet<Uuid> = current.driving_path.iter().copied().collect();
        let mut order: Vec<usize> = (0..assignments.len()).collect();
        order.sort_by(|left, right| {
            let a = &assignments[*left];
            let b = &assignments[*right];
            let a_critical = critical.contains(&a.task_id);
            let b_critical = critical.contains(&b.task_id);
            b_critical
                .cmp(&a_critical)
                .then_with(|| a.task_id.cmp(&b.task_id))
                .then_with(|| a.id.cmp(&b.id))
        });
        let mut best: Option<(NaiveDate, f64, usize, Uuid, ResourceAssignment)> = None;
        for index in order {
            let assignment = &assignments[index];
            let Some(task) = task_map.get(&assignment.task_id).copied() else {
                continue;
            };
            if engine::is_locked(task) || task.is_summary || task.is_milestone {
                continue;
            }
            if pinned.contains(&task.id) {
                continue;
            }
            let Some(old_resource) = resource_map.get(&assignment.resource_id).copied() else {
                continue;
            };
            let already: HashSet<Uuid> = assignments
                .iter()
                .filter(|item| item.task_id == assignment.task_id)
                .map(|item| item.resource_id)
                .collect();
            let mut best_resource: Option<(f64, Uuid)> = None;
            for candidate in resources {
                if candidate.id == old_resource.id
                    || candidate.resource_type != ResourceType::Work
                    || candidate.max_units <= 0.0
                    || already.contains(&candidate.id)
                {
                    continue;
                }
                let load: f64 = assignments
                    .iter()
                    .filter(|item| item.resource_id == candidate.id)
                    .map(|item| f64::from(item.work_hours.max(0.0)))
                    .sum();
                let replace = match best_resource {
                    None => true,
                    Some((best_load, best_id)) => {
                        load < best_load || (load == best_load && candidate.id < best_id)
                    }
                };
                if replace {
                    best_resource = Some((load, candidate.id));
                }
            }
            let Some((_, new_resource_id)) = best_resource else {
                continue;
            };
            let Some(new_resource) = resource_map.get(&new_resource_id).copied() else {
                continue;
            };
            let mut trial = assignments.clone();
            let mut updated = trial[index].clone();
            updated.resource_id = new_resource_id;
            updated.cost = assignment_cost(&updated, Some(new_resource));
            trial[index] = updated.clone();
            let evaluated = engine::evaluate(project, &tasks, resources, &trial);
            let better = evaluated.finish < current.finish
                || (evaluated.finish == current.finish
                    && evaluated.peak_overload + 0.01 < current.peak_overload);
            if !better {
                continue;
            }
            let replace = match &best {
                None => true,
                Some((finish, overload, _, _, _)) => {
                    evaluated.finish < *finish
                        || (evaluated.finish == *finish && evaluated.peak_overload < *overload)
                }
            };
            if replace {
                best = Some((
                    evaluated.finish,
                    evaluated.peak_overload,
                    index,
                    old_resource.id,
                    updated,
                ));
            }
        }
        let Some((_, _, index, from_id, updated)) = best else {
            break;
        };
        let task_id = updated.task_id;
        let old_cost = assignment_cost(&assignments[index], resource_map.get(&from_id).copied());
        let new_cost = assignment_cost(&updated, resource_map.get(&updated.resource_id).copied());
        let from_name = resource_name(&resource_map, &from_id);
        let to_name = resource_name(&resource_map, &updated.resource_id);
        let new_resource_id = updated.resource_id;
        let work_hours = updated.work_hours.max(0.0);
        assignments[index] = updated;
        let name = task_map
            .get(&task_id)
            .map(|task| task_name(task))
            .unwrap_or_else(|| task_id.to_string());
        moves.push(AccelerationMove {
            kind: "reallocate_staff".to_string(),
            task_id,
            task_name: name,
            from_resource_id: Some(from_id),
            from_resource_name: Some(from_name),
            to_resource_id: Some(new_resource_id),
            to_resource_name: Some(to_name),
            from_date: None,
            to_date: None,
            hours: work_hours,
            cost_delta: new_cost - old_cost,
        });
    }
    if moves.is_empty() {
        None
    } else {
        Some((tasks, assignments, moves))
    }
}

pub(super) fn resequence_plan(
    project: &Project,
    base_tasks: &[ProjectTask],
    pinned: &HashSet<Uuid>,
) -> Option<(Vec<ProjectTask>, Vec<AccelerationMove>)> {
    let settings = &project.settings;
    let origin = engine::snap_forward(settings, project.start_date);
    let mut tasks = base_tasks.to_vec();
    let mut moves = Vec::new();
    for task in &mut tasks {
        if engine::is_locked(task)
            || task.is_summary
            || task.is_milestone
            || pinned.contains(&task.id)
            || !task.dependencies.is_empty()
            || task.meta.task_mode == Some(TaskMode::Manual)
            || task
                .meta
                .constraint_type
                .map(|kind| kind != TaskConstraintType::AsSoonAsPossible)
                .unwrap_or(false)
        {
            continue;
        }
        let start = engine::snap_forward(settings, task.start_date);
        if start <= origin {
            continue;
        }
        let old_start = task.start_date;
        engine::move_task_to(task, settings, origin);
        moves.push(AccelerationMove {
            kind: "resequence_independent_work".to_string(),
            task_id: task.id,
            task_name: task_name(task),
            from_resource_id: None,
            from_resource_name: None,
            to_resource_id: None,
            to_resource_name: None,
            from_date: Some(old_start),
            to_date: Some(task.start_date),
            hours: 0.0,
            cost_delta: 0.0,
        });
    }
    if moves.is_empty() {
        None
    } else {
        Some((tasks, moves))
    }
}

pub(super) fn goal_impacts(
    goals: &[LinkedGoalMilestone],
    base_schedule: &crate::analysis::schedule::ScheduleResult,
    candidate_schedule: &crate::analysis::schedule::ScheduleResult,
    tasks: &[ProjectTask],
    requested_finish: NaiveDate,
    settings: &ProjectSettings,
) -> Vec<GoalMilestoneImpact> {
    let milestone_tasks: Vec<&ProjectTask> = tasks
        .iter()
        .filter(|task| task.is_milestone || matches!(task.task_type, TaskType::Milestone))
        .collect();
    goals
        .iter()
        .map(|goal| {
            let task_id = goal.milestone_task_id.or_else(|| {
                milestone_tasks
                    .iter()
                    .filter_map(|task| {
                        candidate_schedule
                            .tasks
                            .get(&task.id)
                            .map(|row| (task.id, row.early_finish))
                    })
                    .max_by_key(|(_, date)| *date)
                    .map(|(id, _)| id)
            });
            let baseline = task_id
                .and_then(|id| base_schedule.tasks.get(&id))
                .map(|row| row.early_finish);
            let projected = task_id
                .and_then(|id| candidate_schedule.tasks.get(&id))
                .map(|row| row.early_finish);
            let shift = match (baseline, projected) {
                (Some(from), Some(to)) => engine::signed_working_days(settings, from, to),
                _ => 0,
            };
            let at_risk = projected.map(|date| date > requested_finish).unwrap_or(false);
            GoalMilestoneImpact {
                goal_id: goal.goal_id.clone(),
                title: goal.title.clone(),
                milestone_task_id: task_id,
                baseline_date: baseline,
                projected_date: projected,
                shift_working_days: shift,
                at_risk,
            }
        })
        .collect()
}

pub(super) fn bottleneck_for(
    evaluation: &engine::Evaluation,
    resources: &HashMap<Uuid, &Resource>,
    tasks: &HashMap<Uuid, &ProjectTask>,
) -> Option<AccelerationBottleneck> {
    if evaluation.peak_overload > 0.01 {
        let resource_id = evaluation.peak_resource;
        let name = resource_id
            .map(|id| resource_name(resources, &id))
            .unwrap_or_default();
        let date = evaluation.peak_day;
        return Some(AccelerationBottleneck {
            kind: "resource_overload".to_string(),
            task_id: None,
            task_name: None,
            resource_id,
            resource_name: Some(name.clone()),
            date,
            message: format!(
                "{name} carries {:.2}h peak against {:.2}h capacity on {}; the roster cannot absorb it without overtime or extra staff.",
                evaluation.peak_allocated,
                evaluation.peak_capacity,
                date.map(|value| value.to_string()).unwrap_or_default()
            ),
        });
    }
    let mut critical: Vec<(NaiveDate, Uuid)> = evaluation
        .driving_path
        .iter()
        .filter_map(|id| {
            evaluation
                .schedule
                .tasks
                .get(id)
                .map(|row| (row.early_finish, *id))
        })
        .collect();
    critical.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let first = critical.first().map(|(_, id)| *id)?;
    let last = critical.last().map(|(_, id)| *id)?;
    let last_row = evaluation.schedule.tasks.get(&last)?;
    let last_name = tasks
        .get(&last)
        .map(|task| task_name(task))
        .unwrap_or_else(|| last.to_string());
    Some(AccelerationBottleneck {
        kind: "serial_chain".to_string(),
        task_id: Some(last),
        task_name: Some(last_name.clone()),
        resource_id: None,
        resource_name: None,
        date: Some(last_row.early_finish),
        message: format!(
            "The dependency chain from {} ends with {last_name} on {}; packages cannot overlap without changing dependencies.",
            first, last_row.early_finish
        ),
    })
}

fn weekday_of(date: NaiveDate) -> Weekday {
    match date.weekday() {
        chrono::Weekday::Mon => Weekday::Monday,
        chrono::Weekday::Tue => Weekday::Tuesday,
        chrono::Weekday::Wed => Weekday::Wednesday,
        chrono::Weekday::Thu => Weekday::Thursday,
        chrono::Weekday::Fri => Weekday::Friday,
        chrono::Weekday::Sat => Weekday::Saturday,
        chrono::Weekday::Sun => Weekday::Sunday,
    }
}

pub(super) fn residual_risks(
    project: &Project,
    tasks: &[ProjectTask],
    assignments: &[ResourceAssignment],
    reporting_date: Option<NaiveDate>,
    requested_finish: NaiveDate,
    finish: NaiveDate,
) -> Vec<String> {
    let mut risks = Vec::new();
    let stale_date = reporting_date.or(project.status_date);
    let stale_actual = tasks.iter().any(|task| {
        task.actual_work.iter().any(|entry| {
            entry.hours > 0.0
                && stale_date
                    .map(|date| entry.date > date)
                    .unwrap_or(false)
        }) || task
            .actual_finish
            .zip(stale_date)
            .map(|(actual, date)| actual > date)
            .unwrap_or(false)
    });
    if stale_actual {
        risks.push(
            "Stale actuals after the reporting date are preserved unchanged; refresh them before approving a revision."
                .to_string(),
        );
    }
    let missing: Vec<String> = tasks
        .iter()
        .filter(|task| !engine::is_locked(task) && !task.is_milestone && !task.is_summary)
        .filter(|task| {
            let has_assignment = assignments.iter().any(|a| a.task_id == task.id);
            !has_assignment && task.estimated_hours.map(|hours| hours <= 0.0).unwrap_or(true)
        })
        .map(task_name)
        .collect();
    if !missing.is_empty() {
        risks.push(format!("Missing effort estimates on: {}.", missing.join(", ")));
    }
    if finish > requested_finish {
        risks.push(format!(
            "Residual gap: the resource-constrained finish {finish} remains after the requested {requested_finish}."
        ));
    }
    let mut cursor = requested_finish;
    let mut shutdown_hits = false;
    for _ in 0..3660 {
        if cursor > finish {
            break;
        }
        if !is_working_day(&project.settings, cursor)
            && project.settings.working_days.contains(&weekday_of(cursor))
        {
            shutdown_hits = true;
            break;
        }
        cursor = match cursor.succ_opt() {
            Some(next) => next,
            None => break,
        };
    }
    if shutdown_hits {
        risks.push(
            "Calendar shutdowns and non-working days between the requested and current finish reduce available slack."
                .to_string(),
        );
    }
    risks
}
