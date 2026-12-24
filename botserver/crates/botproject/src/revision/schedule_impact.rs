//! P05/P06 — expected affected task set and pre-apply schedule/unit guards.

use std::collections::{HashMap, HashSet, VecDeque};

use uuid::Uuid;

use crate::import::ImportResult;
use crate::resource_units::validate_units_version;
use crate::types::{Project, ProjectTask, Resource, ResourceAssignment};

use super::types::{AffectedTask, RevisionIssue, RevisionRow};

const BLOCKING_SCHEDULE_CODES: [&str; 4] = [
    "CONSTRAINT_CONFLICT",
    "START_NO_LATER_CONFLICT",
    "FINISH_NO_LATER_CONFLICT",
    "CONSTRAINT_DATE_MISSING",
];

fn successors_by_task(tasks: &[ProjectTask]) -> HashMap<Uuid, Vec<Uuid>> {
    let ids: HashSet<Uuid> = tasks.iter().map(|task| task.id).collect();
    let mut map: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for task in tasks {
        for dependency in &task.dependencies {
            if ids.contains(&dependency.predecessor_id) {
                map.entry(dependency.predecessor_id).or_default().push(task.id);
            }
        }
    }
    map
}

pub(super) fn build_affected_tasks(
    rows: &[RevisionRow],
    incoming: &ImportResult,
    current_tasks: &[ProjectTask],
) -> Vec<AffectedTask> {
    let schedule = crate::analysis::schedule::build_schedule_with_finish(
        &incoming.tasks,
        &incoming.project.settings,
        incoming.project.start_date,
        incoming.project.end_date,
    );
    let incoming_by_id: HashMap<Uuid, &ProjectTask> = incoming
        .tasks
        .iter()
        .map(|task| (task.id, task))
        .collect();
    let current_by_id: HashMap<Uuid, &ProjectTask> = current_tasks
        .iter()
        .map(|task| (task.id, task))
        .collect();
    let incoming_successors = successors_by_task(&incoming.tasks);
    let current_successors = successors_by_task(current_tasks);
    let mut incoming_to_current: HashMap<Uuid, Uuid> = HashMap::new();
    let mut current_to_incoming: HashMap<Uuid, Uuid> = HashMap::new();
    for row in rows {
        if row.entity != "task" {
            continue;
        }
        if let (Some(incoming_id), Some(current_id)) = (row.incoming_id, row.current_id) {
            incoming_to_current.entry(incoming_id).or_insert(current_id);
            current_to_incoming.entry(current_id).or_insert(incoming_id);
        }
    }

    let mut affected: Vec<AffectedTask> = Vec::new();
    let mut included: HashSet<Uuid> = HashSet::new();
    let mut queue: VecDeque<(Uuid, Option<i64>)> = VecDeque::new();

    for row in rows {
        if row.entity != "task" || row.kind == "unchanged" {
            continue;
        }
        if let Some(id) = row.incoming_id {
            if let Some(task) = incoming_by_id.get(&id) {
                if included.insert(id) {
                    let scheduled = schedule.tasks.get(&id);
                    affected.push(AffectedTask {
                        source_uid: row.source_uid,
                        name: task.name.clone(),
                        kind: row.kind.clone(),
                        reason: format!("direct_{}", row.kind),
                        expected_start_date: scheduled
                            .map(|entry| entry.early_start)
                            .or(Some(task.start_date)),
                        expected_finish_date: scheduled
                            .map(|entry| entry.early_finish)
                            .or(Some(task.end_date)),
                    });
                    queue.push_back((id, row.source_uid));
                }
                continue;
            }
        }
        if let Some(id) = row.current_id {
            if let Some(task) = current_by_id.get(&id) {
                let key = current_to_incoming.get(&id).copied().unwrap_or(id);
                if included.insert(key) {
                    affected.push(AffectedTask {
                        source_uid: row.source_uid,
                        name: task.name.clone(),
                        kind: row.kind.clone(),
                        reason: format!("direct_{}", row.kind),
                        expected_start_date: Some(task.start_date),
                        expected_finish_date: Some(task.end_date),
                    });
                    queue.push_back((key, row.source_uid));
                }
            }
        }
    }

    while let Some((task_key, origin_uid)) = queue.pop_front() {
        let mut successors: Vec<Uuid> = Vec::new();
        if incoming_by_id.contains_key(&task_key) {
            if let Some(nexts) = incoming_successors.get(&task_key) {
                successors.extend(nexts.iter().copied());
            }
        }
        let current_id = incoming_to_current
            .get(&task_key)
            .copied()
            .or_else(|| current_by_id.contains_key(&task_key).then_some(task_key));
        if let Some(current_id) = current_id {
            if let Some(nexts) = current_successors.get(&current_id) {
                for next in nexts {
                    let key = current_to_incoming.get(next).copied().unwrap_or(*next);
                    successors.push(key);
                }
            }
        }
        for successor_key in successors {
            if !included.insert(successor_key) {
                continue;
            }
            let origin = origin_uid
                .map(|uid| uid.to_string())
                .unwrap_or_else(|| "local".to_string());
            let reason = format!("dependency_successor_of:{origin}");
            if let Some(task) = incoming_by_id.get(&successor_key) {
                let scheduled = schedule.tasks.get(&successor_key);
                affected.push(AffectedTask {
                    source_uid: task.meta.source.source_uid,
                    name: task.name.clone(),
                    kind: "dependency_impact".to_string(),
                    reason,
                    expected_start_date: scheduled
                        .map(|entry| entry.early_start)
                        .or(Some(task.start_date)),
                    expected_finish_date: scheduled
                        .map(|entry| entry.early_finish)
                        .or(Some(task.end_date)),
                });
                queue.push_back((successor_key, origin_uid));
            } else if let Some(task) = current_by_id.get(&successor_key) {
                affected.push(AffectedTask {
                    source_uid: task.meta.source.source_uid,
                    name: task.name.clone(),
                    kind: "dependency_impact".to_string(),
                    reason,
                    expected_start_date: Some(task.start_date),
                    expected_finish_date: Some(task.end_date),
                });
                queue.push_back((successor_key, origin_uid));
            }
        }
    }

    affected
}

fn cycle_ids(tasks: &[ProjectTask]) -> (Vec<Uuid>, HashMap<Uuid, ProjectTask>) {
    let mut by_id: HashMap<Uuid, ProjectTask> = HashMap::new();
    let mut order = Vec::new();
    for task in tasks {
        if !by_id.contains_key(&task.id) {
            order.push(task.id);
        }
        by_id.insert(task.id, task.clone());
    }
    let ids: HashSet<Uuid> = order.iter().copied().collect();
    let mut in_degree: HashMap<Uuid, usize> = order.iter().map(|id| (*id, 0)).collect();
    let mut adjacency: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for task in tasks {
        for dependency in &task.dependencies {
            if ids.contains(&dependency.predecessor_id) {
                adjacency
                    .entry(dependency.predecessor_id)
                    .or_default()
                    .push(task.id);
                if let Some(degree) = in_degree.get_mut(&task.id) {
                    *degree += 1;
                }
            }
        }
    }
    let mut queue: VecDeque<Uuid> = order
        .iter()
        .filter(|id| in_degree.get(*id).copied().unwrap_or(0) == 0)
        .copied()
        .collect();
    let mut processed: HashSet<Uuid> = HashSet::new();
    while let Some(id) = queue.pop_front() {
        if !processed.insert(id) {
            continue;
        }
        if let Some(nexts) = adjacency.get(&id) {
            for next in nexts {
                if let Some(degree) = in_degree.get_mut(next) {
                    *degree = degree.saturating_sub(1);
                    if *degree == 0 {
                        queue.push_back(*next);
                    }
                }
            }
        }
    }
    let remaining: Vec<Uuid> = order
        .iter()
        .filter(|id| !processed.contains(*id))
        .copied()
        .collect();
    (remaining, by_id)
}

pub(super) fn blocking_issues(
    incoming: &ImportResult,
    current: Option<&Project>,
    current_resources: &[Resource],
    current_assignments: &[ResourceAssignment],
) -> Vec<RevisionIssue> {
    let mut issues = Vec::new();

    let incoming_version = incoming.project.settings.resource_units_version;
    if let Err(error) = validate_units_version(None, incoming_version) {
        issues.push(RevisionIssue {
            entity: "project".to_string(),
            source_uid: incoming.project.settings.source_plan_uid,
            code: "UNKNOWN_RESOURCE_UNITS_VERSION".to_string(),
            message: error.to_string(),
        });
    }
    for resource in &incoming.resources {
        if let Err(error) = validate_units_version(resource.meta.units_version, incoming_version) {
            issues.push(RevisionIssue {
                entity: "resource".to_string(),
                source_uid: resource.meta.source.source_uid,
                code: "UNKNOWN_RESOURCE_UNITS_VERSION".to_string(),
                message: format!("Resource '{}': {error}", resource.name),
            });
        }
    }
    for assignment in &incoming.assignments {
        if let Err(error) =
            validate_units_version(assignment.meta.units_version, incoming_version)
        {
            issues.push(RevisionIssue {
                entity: "assignment".to_string(),
                source_uid: assignment.meta.source.source_uid,
                code: "UNKNOWN_RESOURCE_UNITS_VERSION".to_string(),
                message: format!("Assignment: {error}"),
            });
        }
    }
    if let Some(project) = current {
        let project_version = project.settings.resource_units_version;
        if let Err(error) = validate_units_version(None, project_version) {
            issues.push(RevisionIssue {
                entity: "project".to_string(),
                source_uid: project.settings.source_plan_uid,
                code: "UNKNOWN_RESOURCE_UNITS_VERSION".to_string(),
                message: format!("Current project: {error}"),
            });
        }
        for resource in current_resources {
            if let Err(error) =
                validate_units_version(resource.meta.units_version, project_version)
            {
                issues.push(RevisionIssue {
                    entity: "resource".to_string(),
                    source_uid: resource.meta.source.source_uid,
                    code: "UNKNOWN_RESOURCE_UNITS_VERSION".to_string(),
                    message: format!("Current resource '{}': {error}", resource.name),
                });
            }
        }
        for assignment in current_assignments {
            if let Err(error) =
                validate_units_version(assignment.meta.units_version, project_version)
            {
                issues.push(RevisionIssue {
                    entity: "assignment".to_string(),
                    source_uid: assignment.meta.source.source_uid,
                    code: "UNKNOWN_RESOURCE_UNITS_VERSION".to_string(),
                    message: format!("Current assignment: {error}"),
                });
            }
        }
    }

    let incoming_ids: HashSet<Uuid> = incoming.tasks.iter().map(|task| task.id).collect();
    for task in &incoming.tasks {
        for dependency in &task.dependencies {
            if !incoming_ids.contains(&dependency.predecessor_id) {
                issues.push(RevisionIssue {
                    entity: "task".to_string(),
                    source_uid: task.meta.source.source_uid,
                    code: "UNRESOLVED_PREDECESSOR".to_string(),
                    message: format!(
                        "Task '{}' references a predecessor that is not in the imported file.",
                        task.name
                    ),
                });
            }
        }
    }
    for warning in &incoming.warnings {
        if warning.code == "PRED_NOT_FOUND" || warning.code == "UNRESOLVED_PREDECESSOR" {
            issues.push(RevisionIssue {
                entity: "task".to_string(),
                source_uid: None,
                code: "UNRESOLVED_PREDECESSOR".to_string(),
                message: warning.message.clone(),
            });
        }
    }

    let (remaining, by_id) = cycle_ids(&incoming.tasks);
    if !remaining.is_empty() {
        let names = remaining
            .iter()
            .filter_map(|id| by_id.get(id).map(|task| task.name.clone()))
            .collect::<Vec<_>>()
            .join(" → ");
        issues.push(RevisionIssue {
            entity: "project".to_string(),
            source_uid: None,
            code: "DEPENDENCY_CYCLE".to_string(),
            message: format!("Dependency cycle among tasks: {names}"),
        });
    }

    let schedule = crate::analysis::schedule::build_schedule_with_finish(
        &incoming.tasks,
        &incoming.project.settings,
        incoming.project.start_date,
        incoming.project.end_date,
    );
    for conflict in schedule.conflicts {
        if !BLOCKING_SCHEDULE_CODES.contains(&conflict.code.as_str()) {
            continue;
        }
        let source_uid = incoming
            .tasks
            .iter()
            .find(|task| task.id == conflict.task_id)
            .and_then(|task| task.meta.source.source_uid);
        issues.push(RevisionIssue {
            entity: "task".to_string(),
            source_uid,
            code: conflict.code,
            message: format!("Task '{}': {}", conflict.task_name, conflict.message),
        });
    }

    issues
}

pub(super) fn validate_final_schedule(
    project: &Project,
    tasks: &[ProjectTask],
) -> Result<(), String> {
    let ids: HashSet<Uuid> = tasks.iter().map(|task| task.id).collect();
    for task in tasks {
        for dependency in &task.dependencies {
            if !ids.contains(&dependency.predecessor_id) {
                return Err(format!(
                    "Task '{}' references missing predecessor {}; the proposed schedule is blocked.",
                    task.name, dependency.predecessor_id
                ));
            }
        }
    }
    let (remaining, by_id) = cycle_ids(tasks);
    if !remaining.is_empty() {
        let names = remaining
            .iter()
            .filter_map(|id| by_id.get(id).map(|task| task.name.clone()))
            .collect::<Vec<_>>()
            .join(" → ");
        return Err(format!(
            "Dependency cycle blocks applying the schedule: {names}"
        ));
    }
    let schedule = crate::analysis::schedule::build_schedule_with_finish(
        tasks,
        &project.settings,
        project.start_date,
        project.end_date,
    );
    if let Some(conflict) = schedule
        .conflicts
        .iter()
        .find(|conflict| BLOCKING_SCHEDULE_CODES.contains(&conflict.code.as_str()))
    {
        return Err(format!(
            "Task '{}' has an impossible constraint: {}",
            conflict.task_name, conflict.message
        ));
    }
    Ok(())
}
