//! #4292 — unresolved bottleneck explanation for automatic leveling.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use uuid::Uuid;

use super::leveling_load::LoadItem;
use super::leveling_support::{downstream_milestones, members_by_id};
use super::scheduler::round2;
use super::types::*;

pub fn find_bottlenecks(
    tasks: &[PlanningTask],
    items: &[LoadItem],
    overloads: &HashMap<(Uuid, NaiveDate), f32>,
    roster: Option<&RosterSnapshot>,
    request: &LevelRequest,
    locked: &HashSet<Uuid>,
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
    let mut resources: Vec<Uuid> = grouped.keys().copied().collect();
    resources.sort();
    let mut out = Vec::new();
    for resource_id in resources {
        let Some((start, end, deficit)) = grouped.get(&resource_id).copied() else {
            continue;
        };
        let member = members.get(&resource_id);
        let name = member
            .map(|entry| entry.name.clone())
            .unwrap_or_else(|| resource_id.to_string());
        let mut contributor_ids: Vec<Uuid> = items
            .iter()
            .filter(|item| {
                item.resource_id == resource_id
                    && item.days.iter().any(|day| {
                        *day >= start
                            && *day <= end
                            && overloads.contains_key(&(resource_id, *day))
                    })
            })
            .map(|item| item.task_id)
            .collect();
        contributor_ids.sort();
        contributor_ids.dedup();
        let mut contributors: Vec<&PlanningTask> = contributor_ids
            .iter()
            .filter_map(|id| tasks.iter().find(|task| task.id == *id))
            .collect();
        contributors.sort_by_key(|task| (locked.contains(&task.id), task.name.clone(), task.id));
        let scarce_role = member
            .map(|entry| entry.role.clone())
            .filter(|role| !role.trim().is_empty())
            .or_else(|| {
                contributors.iter().find_map(|task| {
                    task.required_qualifications
                        .first()
                        .or_else(|| task.required_disciplines.first())
                        .cloned()
                })
            })
            .unwrap_or_else(|| "qualified".to_string());
        let gate_id = contributors
            .iter()
            .flat_map(|task| downstream_milestones(task.id, tasks))
            .find(|id| tasks.iter().any(|task| task.id == *id));
        let gate = gate_id.and_then(|id| tasks.iter().find(|task| task.id == id));
        let locked_contributor = contributors
            .iter()
            .find(|task| locked.contains(&task.id));
        let mut alternatives = Vec::new();
        if let Some(task) = locked_contributor {
            alternatives.push(format!(
                "Release the lock on '{}' or allow overtime to absorb the deficit.",
                task.name
            ));
        }
        if request.allow_reassignment.unwrap_or(false) {
            alternatives.push(format!(
                "No qualified substitute with available capacity was found for {}.",
                scarce_role
            ));
        } else {
            alternatives.push(format!(
                "Allow reassignment to a qualified substitute for {}.",
                scarce_role
            ));
        }
        if !request.allow_splitting.unwrap_or(false) {
            alternatives.push("Allow splitting the task across qualified resources.".to_string());
        }
        alternatives.push(format!(
            "Add {} hours of qualified {} capacity or extend the deadline.",
            round2(deficit),
            scarce_role
        ));
        out.push(Bottleneck {
            resource_id: Some(resource_id),
            resource_name: name.clone(),
            scarce_role,
            date_start: start,
            date_end: end,
            deficit_hours: round2(deficit),
            affected_gate_id: gate.map(|task| task.id),
            affected_gate_name: gate.map(|task| task.name.clone()),
            reason: format!(
                "Hard constraints keep {} over capacity by {} h on {}..{}.",
                name,
                round2(deficit),
                start,
                end
            ),
            alternatives,
        });
    }
    out
}
