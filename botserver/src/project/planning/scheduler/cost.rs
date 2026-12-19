//! #4288 — dated effort and cost roll-up for the planning calculation result.
//! Summary rows never contribute effort; missing rates stay explicit as
//! unrated hours and missing people stay explicit as unstaffed hours.

use std::collections::HashMap;

use uuid::Uuid;

use crate::project::ProjectSettings;

use super::super::calendar::WorkCalendar;
use super::super::types::*;
use super::{round2, round2_f64, task_work_hours};

pub(super) struct CostCalculation {
    pub(super) summary: CostSummary,
    pub(super) effort_by_discipline: Vec<DisciplineEffort>,
    pub(super) unstaffed_effort: Vec<DisciplineEffort>,
}

fn valid_rate(rate: Option<f64>) -> Option<f64> {
    rate.filter(|value| value.is_finite() && *value >= 0.0)
}

fn task_effort_range(task: &PlanningTask, hours: f32) -> (f32, f32) {
    match &task.effort {
        Some(range) if range.low_hours.is_finite() && range.high_hours.is_finite() => {
            let low = range.low_hours.max(0.0);
            let high = range.high_hours.max(low);
            (low, high)
        }
        _ => (hours.max(0.0), hours.max(0.0)),
    }
}

pub(super) fn calculate_cost(
    tasks: &[PlanningTask],
    work_hours_by_task: &HashMap<Uuid, f32>,
    calendar: &WorkCalendar,
    settings: &ProjectSettings,
    roster: Option<&RosterSnapshot>,
    allocations: Option<&AllocationPlan>,
) -> CostCalculation {
    let resource_by_id: HashMap<Uuid, &RosterMember> = roster
        .map(|snapshot| snapshot.members.iter().map(|member| (member.id, member)).collect())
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

    let mut discipline_hours: HashMap<String, f32> = HashMap::new();
    let mut unstaffed_by_discipline: HashMap<String, f32> = HashMap::new();
    let mut known_cost = 0.0_f64;
    let mut low_cost = 0.0_f64;
    let mut high_cost = 0.0_f64;
    let mut unrated_hours = 0.0_f32;
    let mut unstaffed_hours = 0.0_f32;
    let mut total_effort = 0.0_f32;

    for task in tasks {
        // Summary rows are roll-ups, never effort or cost sources.
        if task.kind != PlanningTaskKind::Work {
            continue;
        }
        let hours = work_hours_by_task
            .get(&task.id)
            .copied()
            .map(|value| value.max(0.0))
            .unwrap_or_else(|| {
                task_work_hours(
                    task,
                    task.duration_days.unwrap_or(1),
                    calendar,
                )
                .max(0.0)
            });
        let disciplines = if task.required_disciplines.is_empty() {
            vec!["unassigned".to_string()]
        } else {
            task.required_disciplines.clone()
        };
        let share = hours / disciplines.len().max(1) as f32;
        for discipline in &disciplines {
            *discipline_hours.entry(discipline.clone()).or_insert(0.0) += share;
        }
        total_effort += hours;
        let (low_hours, high_hours) = task_effort_range(task, hours);
        let mid = (low_hours + high_hours) * 0.5;
        let ratio_low = if mid > 0.0 { low_hours / mid } else { 1.0 };
        let ratio_high = if mid > 0.0 { high_hours / mid } else { 1.0 };

        let task_assignments = assignments_by_task.get(&task.id).cloned().unwrap_or_default();
        if !task_assignments.is_empty() {
            let mut assigned_hours = 0.0_f32;
            for assignment in task_assignments {
                let hours_on_assignment = assignment.hours.max(0.0);
                if hours_on_assignment <= 0.0 {
                    continue;
                }
                assigned_hours += hours_on_assignment;
                let rate = resource_by_id
                    .get(&assignment.resource_id)
                    .and_then(|member| valid_rate(member.cost_rate));
                match rate {
                    Some(value) => {
                        let known = f64::from(hours_on_assignment) * value;
                        known_cost += known;
                        low_cost += known * f64::from(ratio_low);
                        high_cost += known * f64::from(ratio_high);
                    }
                    None => unrated_hours += hours_on_assignment,
                }
            }
            let uncovered = (hours - assigned_hours).max(0.0);
            if uncovered > 0.0001 {
                unstaffed_hours += uncovered;
                for discipline in &disciplines {
                    *unstaffed_by_discipline.entry(discipline.clone()).or_insert(0.0) +=
                        uncovered / disciplines.len().max(1) as f32;
                }
            }
        } else if let Some(owner) = task.owner_id {
            let member = resource_by_id.get(&owner).copied();
            match member.and_then(|m| valid_rate(m.cost_rate)) {
                Some(rate) => {
                    let known = f64::from(hours) * rate;
                    known_cost += known;
                    low_cost += f64::from(low_hours) * rate;
                    high_cost += f64::from(high_hours) * rate;
                }
                None => {
                    if member.is_some() {
                        unrated_hours += hours;
                    } else {
                        unstaffed_hours += hours;
                        for discipline in &disciplines {
                            *unstaffed_by_discipline.entry(discipline.clone()).or_insert(0.0) += share;
                        }
                    }
                }
            }
        } else {
            unstaffed_hours += hours;
            for discipline in &disciplines {
                *unstaffed_by_discipline.entry(discipline.clone()).or_insert(0.0) += share;
            }
        }
    }

    let mut effort_by_discipline: Vec<DisciplineEffort> = discipline_hours
        .into_iter()
        .map(|(discipline, hours)| DisciplineEffort {
            discipline,
            hours: round2(hours),
        })
        .collect();
    effort_by_discipline.sort_by(|a, b| a.discipline.cmp(&b.discipline));
    let mut unstaffed_effort: Vec<DisciplineEffort> = unstaffed_by_discipline
        .into_iter()
        .filter(|(_, hours)| *hours > 0.0)
        .map(|(discipline, hours)| DisciplineEffort {
            discipline,
            hours: round2(hours),
        })
        .collect();
    unstaffed_effort.sort_by(|a, b| a.discipline.cmp(&b.discipline));

    let currency = if settings.currency.trim().is_empty() {
        "USD".to_string()
    } else {
        settings.currency.trim().to_string()
    };
    let partial = unrated_hours > 0.0001 || unstaffed_hours > 0.0001;
    let summary = CostSummary {
        currency,
        known_cost: round2_f64(known_cost),
        unrated_hours: round2(unrated_hours),
        unstaffed_hours: round2(unstaffed_hours),
        total_hours: round2(total_effort),
        partial,
        low_cost: round2_f64(low_cost),
        high_cost: round2_f64(high_cost),
        summary_rows_excluded: true,
        approved_baseline: false,
    };
    CostCalculation {
        summary,
        effort_by_discipline,
        unstaffed_effort,
    }
}
