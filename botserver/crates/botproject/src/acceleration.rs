//! #4293 — simulate delivering earlier without hiring or changing the
//! approved plan. The simulator is pure and deterministic: it never mutates
//! the project, preserves actuals and approved scope, and only proposes
//! alternatives that stay within the existing roster. A proposal becomes a
//! change only through explicit approval of the selected revision.

mod engine;
mod months;
mod planner;
mod types;

pub use months::subtract_calendar_months;
pub use types::*;

use std::collections::{HashMap, HashSet};
use std::fmt;

use chrono::Datelike;
use uuid::Uuid;

use crate::types::*;
use crate::work_time::working_duration_days;

#[derive(Debug, Clone)]
pub enum AccelerationError {
    StaleRevision { expected: u64, actual: u64 },
    InvalidInput(String),
}

impl fmt::Display for AccelerationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StaleRevision { expected, actual } => write!(
                formatter,
                "The project changed elsewhere (expected revision {expected}, current {actual}). Reload before simulating."
            ),
            Self::InvalidInput(message) => write!(formatter, "{message}"),
        }
    }
}

/// Simulate delivering earlier by reallocating existing qualified staff,
/// resequencing independent work and overlapping packages only where the
/// dependencies allow. The original project/tasks/assignments are untouched.
pub fn simulate_acceleration(
    project: &Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    assignments: &[ResourceAssignment],
    request: &AccelerationRequest,
) -> Result<AccelerationSimulation, AccelerationError> {
    if let Some(expected) = request.base_revision {
        if expected != project.revision {
            return Err(AccelerationError::StaleRevision {
                expected,
                actual: project.revision,
            });
        }
    }
    let months = request.months.unwrap_or(3);
    if months == 0 || months > 24 {
        return Err(AccelerationError::InvalidInput(
            "months must be between 1 and 24".to_string(),
        ));
    }
    crate::resource_units::validate_resource_units(project, resources, assignments)
        .map_err(|error| AccelerationError::InvalidInput(error.to_string()))?;
    let resource_map: HashMap<Uuid, &Resource> =
        resources.iter().map(|resource| (resource.id, resource)).collect();
    let task_map: HashMap<Uuid, &ProjectTask> =
        tasks.iter().map(|task| (task.id, task)).collect();
    let settings = &project.settings;
    let reporting_date = request.reporting_date.or(project.status_date);
    let base_eval = engine::evaluate(project, tasks, resources, assignments);
    let original_finish = base_eval.finish;
    let requested_finish = subtract_calendar_months(original_finish, months);
    let pinned: HashSet<Uuid> = request.pinned_task_ids.iter().copied().collect();
    let rejected: HashSet<String> = request.rejected_candidate_ids.iter().cloned().collect();
    let baseline_slot = request.baseline_slot.unwrap_or(0).min(10);
    let baseline = project
        .baselines
        .iter()
        .find(|slot| slot.slot == baseline_slot)
        .and_then(|slot| slot.latest().map(|revision| (slot.name.clone(), revision.clone())));

    let mut plans: Vec<planner::BuiltPlan> = Vec::new();
    plans.push(planner::BuiltPlan {
        id: "unchanged".to_string(),
        kind: "unchanged".to_string(),
        label: "Unchanged plan".to_string(),
        description: "Current resource-constrained schedule with no changes.".to_string(),
        tasks: tasks.to_vec(),
        assignments: assignments.to_vec(),
        moves: Vec::new(),
        pinned: false,
    });
    if let Some((resequenced, moves)) = planner::resequence_plan(project, tasks, &pinned) {
        plans.push(planner::BuiltPlan {
            id: "resequence-independent".to_string(),
            kind: "resequence".to_string(),
            label: "Resequence independent work".to_string(),
            description: "Start independent packages at their legal earliest date without changing dependencies."
                .to_string(),
            tasks: resequenced,
            assignments: assignments.to_vec(),
            moves,
            pinned: false,
        });
    }
    if let Some((new_tasks, new_assignments, moves)) =
        planner::reallocate_moves(project, tasks, assignments, resources, &pinned, 12)
    {
        plans.push(planner::BuiltPlan {
            id: "reallocate-staff".to_string(),
            kind: "reallocate_staff".to_string(),
            label: "Reallocate existing staff".to_string(),
            description: "Move assignments to idle qualified people already on the roster, keeping headcount and scope."
                .to_string(),
            tasks: new_tasks,
            assignments: new_assignments,
            moves,
            pinned: false,
        });
    }
    if let Some((minimal_tasks, minimal_assignments, moves)) =
        planner::reallocate_moves(project, tasks, assignments, resources, &pinned, 1)
    {
        plans.push(planner::BuiltPlan {
            id: "reallocate-staff-minimal".to_string(),
            kind: "reallocate_staff".to_string(),
            label: "Single staffing change".to_string(),
            description: "Smallest staffing move that improves the resource-constrained finish."
                .to_string(),
            tasks: minimal_tasks,
            assignments: minimal_assignments,
            moves,
            pinned: false,
        });
    }
    if let Some((resequenced, mut moves)) = planner::resequence_plan(project, tasks, &pinned) {
        if let Some((combined_tasks, combined_assignments, staff_moves)) =
            planner::reallocate_moves(project, &resequenced, assignments, resources, &pinned, 12)
        {
            moves.extend(staff_moves);
            plans.push(planner::BuiltPlan {
                id: "combined-alternative".to_string(),
                kind: "combined".to_string(),
                label: "Combined legal alternative".to_string(),
                description: "Resequence independent packages and reallocate existing staff together."
                    .to_string(),
                tasks: combined_tasks,
                assignments: combined_assignments,
                moves,
                pinned: false,
            });
        }
    }

    let mut candidates = Vec::new();
    let mut earliest = original_finish;
    for plan in plans {
        if rejected.contains(&plan.id) {
            continue;
        }
        if plan.id != "unchanged" && plan.id != "resequence-independent" && plan.moves.is_empty() {
            continue;
        }
        let evaluation = engine::evaluate(project, &plan.tasks, resources, &plan.assignments);
        if evaluation.finish < earliest {
            earliest = evaluation.finish;
        }
        let gap = if evaluation.finish > requested_finish {
            i64::from(working_duration_days(
                settings,
                requested_finish,
                evaluation.finish,
            ))
        } else {
            0
        };
        let driving_path: Vec<String> = evaluation
            .driving_path
            .iter()
            .map(|id| {
                plan.tasks
                    .iter()
                    .find(|task| task.id == *id)
                    .map(planner::task_name)
                    .unwrap_or_else(|| id.to_string())
            })
            .collect();
        let mut task_updates = Vec::new();
        for task in &plan.tasks {
            if engine::is_locked(task) || task.is_summary {
                continue;
            }
            let Some(row) = evaluation.schedule.tasks.get(&task.id) else {
                continue;
            };
            let Some(original) = task_map.get(&task.id).copied() else {
                continue;
            };
            if row.early_start != original.start_date || row.early_finish != original.end_date {
                task_updates.push(AccelerationTaskUpdate {
                    task_id: task.id,
                    name: planner::task_name(task),
                    start_date: row.early_start,
                    end_date: row.early_finish,
                });
            }
        }
        let mut assignment_updates = Vec::new();
        for assignment in &plan.assignments {
            let Some(original) = assignments.iter().find(|item| item.id == assignment.id) else {
                continue;
            };
            let row = evaluation.schedule.tasks.get(&assignment.task_id);
            let start_date = row.map(|value| value.early_start).unwrap_or(assignment.start_date);
            let end_date = row.map(|value| value.early_finish).unwrap_or(assignment.end_date);
            if original.resource_id != assignment.resource_id
                || original.start_date != start_date
                || original.end_date != end_date
            {
                let resource = resource_map
                    .get(&assignment.resource_id)
                    .map(|value| value.name.clone())
                    .unwrap_or_else(|| assignment.resource_id.to_string());
                assignment_updates.push(AccelerationAssignmentUpdate {
                    assignment_id: assignment.id,
                    task_id: assignment.task_id,
                    resource_id: assignment.resource_id,
                    resource_name: resource,
                    start_date,
                    end_date,
                    units: assignment.units,
                    work_hours: assignment.work_hours,
                    cost: planner::assignment_cost(
                        assignment,
                        resource_map.get(&assignment.resource_id).copied(),
                    ),
                });
            }
        }
        let assumptions = vec![
            "Durations, dependencies and approved scope are unchanged; no deliverable or review is dropped."
                .to_string(),
            format!(
                "Headcount stays at {} existing people; no overtime, contractors or new commitments are introduced.",
                resources.len()
            ),
            format!(
                "Target subtracts {months} calendar months with month-end clamping (day {day} is capped at the target month's last day).",
                day = original_finish.day()
            ),
            "The simulation binds to this project revision, roster, calendar and approved baseline; it does not write."
                .to_string(),
        ];
        let risks = planner::residual_risks(
            project,
            &plan.tasks,
            &plan.assignments,
            reporting_date,
            requested_finish,
            evaluation.finish,
        );
        let goal_milestones = planner::goal_impacts(
            &request.linked_goals,
            &base_eval.schedule,
            &evaluation.schedule,
            &plan.tasks,
            requested_finish,
            settings,
        );
        let peak_resource_name = evaluation
            .peak_resource
            .map(|id| planner::resource_name(&resource_map, &id));
        candidates.push(AccelerationCandidate {
            id: plan.id,
            kind: plan.kind,
            label: plan.label,
            description: plan.description,
            finish_date: evaluation.finish,
            feasible: gap == 0,
            meets_target: evaluation.finish <= requested_finish,
            gap_working_days: gap,
            roster_increase: 0,
            new_commitments: 0,
            moves: plan.moves,
            driving_path_ids: evaluation.driving_path.clone(),
            driving_path,
            bottleneck: planner::bottleneck_for(&evaluation, &resource_map, &task_map),
            peak_load: PeakLoad {
                before_hours: base_eval.peak_allocated,
                before_capacity: base_eval.peak_capacity,
                after_hours: evaluation.peak_allocated,
                after_capacity: evaluation.peak_capacity,
                overload_hours: evaluation.peak_overload,
                resource_id: evaluation.peak_resource,
                resource_name: peak_resource_name,
                date: evaluation.peak_day,
            },
            cost_delta: evaluation.cost - base_eval.cost,
            residual_risks: risks,
            assumptions,
            goal_milestones,
            pinned: plan.pinned,
            rejected: false,
            approved: false,
            task_updates,
            assignment_updates,
        });
    }
    candidates.sort_by(|a, b| {
        a.finish_date
            .cmp(&b.finish_date)
            .then_with(|| a.id.cmp(&b.id))
    });

    let feasible = candidates
        .iter()
        .any(|candidate| candidate.meets_target && candidate.id != "unchanged");
    let gap_working_days = if earliest > requested_finish {
        i64::from(working_duration_days(settings, requested_finish, earliest))
    } else {
        0
    };
    let gap_months = months::calendar_months_between(requested_finish, earliest);
    let controlling_activities: Vec<ControllingActivity> = base_eval
        .driving_path
        .iter()
        .filter_map(|id| {
            let task = task_map.get(id).copied()?;
            let row = base_eval.schedule.tasks.get(id)?;
            Some(ControllingActivity {
                task_id: *id,
                name: planner::task_name(task),
                start_date: row.early_start,
                finish_date: row.early_finish,
                duration_days: task.duration_days,
                reason: if base_eval.peak_overload > 0.01 {
                    "Critical path controlled by resource capacity".to_string()
                } else {
                    "Serial dependency chain".to_string()
                },
            })
        })
        .collect();
    let mut why_not_earlier = Vec::new();
    if !feasible {
        let names: Vec<String> = controlling_activities
            .iter()
            .map(|activity| activity.name.clone())
            .collect();
        if !names.is_empty() {
            why_not_earlier.push(format!(
                "Controlling activities {} run in sequence and finish on {earliest}; the requested {requested_finish} leaves a gap of {gap_working_days} working days (~{gap_months} months).",
                names.join(" → ")
            ));
        }
        if base_eval.peak_overload > 0.01 {
            if let Some(id) = base_eval.peak_resource {
                why_not_earlier.push(format!(
                    "{} remains a bottleneck at {:.2}h peak load against {:.2}h capacity; existing staff cannot be moved further without overtime or new hires.",
                    planner::resource_name(&resource_map, &id),
                    base_eval.peak_allocated,
                    base_eval.peak_capacity
                ));
            }
        }
        why_not_earlier.push(
            "The remaining alternatives would require overtime, contractors, dropped scope or relaxed constraints, which are excluded."
                .to_string(),
        );
    }
    let residual_risks = planner::residual_risks(
        project,
        tasks,
        assignments,
        reporting_date,
        requested_finish,
        earliest,
    );
    let assumptions = vec![
        format!("Roster: {} existing people; no headcount increase.", resources.len()),
        format!(
            "Reporting date: {}; approved baseline slot {baseline_slot} is preserved.",
            reporting_date
                .map(|date| date.to_string())
                .unwrap_or_else(|| "not set".to_string())
        ),
        "Actuals and completed work are preserved; only future assignments and dates may change."
            .to_string(),
        "Explicit approval of one selected revision is required before any change is saved."
            .to_string(),
    ];
    let linked_goals = candidates
        .iter()
        .min_by_key(|candidate| (candidate.finish_date, candidate.id.clone()))
        .map(|candidate| candidate.goal_milestones.clone())
        .unwrap_or_default();
    Ok(AccelerationSimulation {
        project_id: project.id,
        project_name: project.name.clone(),
        revision: project.revision,
        revision_bound: true,
        baseline_preserved: true,
        actuals_preserved: true,
        scope_preserved: true,
        roster_count: resources.len(),
        reporting_date,
        baseline_slot,
        baseline_name: baseline.as_ref().map(|(name, _)| name.clone()),
        baseline_revision: baseline.as_ref().map(|(_, revision)| revision.revision),
        baseline_finish: baseline.as_ref().and_then(|(_, revision)| revision.project_finish),
        original_finish,
        requested_finish,
        original_date: original_finish,
        requested_date: requested_finish,
        months_requested: months,
        month_end_rule: "same day of month clamped to the last day of the target month".to_string(),
        feasible,
        earliest_feasible_finish: earliest,
        gap_working_days,
        gap_months,
        why_not_earlier,
        controlling_activities,
        candidates,
        assumptions: assumptions.clone(),
        evidence_assumptions: assumptions,
        linked_goals,
        residual_risks,
        approval_required: true,
        proposed_change: false,
    })
}

/// Produce the explicit approved change set for one candidate. The caller still
/// has to persist it; simulation results are never applied implicitly.
pub fn approved_candidate<'a>(
    simulation: &'a AccelerationSimulation,
    candidate_id: &str,
) -> Result<&'a AccelerationCandidate, AccelerationError> {
    simulation
        .candidates
        .iter()
        .find(|candidate| candidate.id == candidate_id && !candidate.rejected)
        .ok_or_else(|| AccelerationError::InvalidInput("Unknown acceleration candidate".to_string()))
}
