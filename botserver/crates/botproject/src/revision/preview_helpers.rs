use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::import::ImportResult;
use crate::types::{Project, ProjectTask};

use super::types::{RevisionChangeSummary, RevisionIssue};

pub(super) fn task_uid(task: &ProjectTask) -> Option<i64> {
    task.meta.source.source_uid
}

pub(super) fn has_local_actuals(task: &ProjectTask) -> bool {
    task.actual_hours.unwrap_or(0.0) > 0.0
        || task.actual_start.is_some()
        || task.actual_finish.is_some()
        || !task.actual_work.is_empty()
        || task.percent_complete > 0
}

pub(super) fn incoming_has_actuals(task: &ProjectTask) -> bool {
    task.actual_hours.is_some()
        || task.actual_start.is_some()
        || task.actual_finish.is_some()
        || !task.actual_work.is_empty()
        || task.percent_complete > 0
}

fn f32_diff(left: Option<f32>, right: Option<f32>) -> bool {
    match (left, right) {
        (None, None) => false,
        (Some(a), Some(b)) => (a - b).abs() > 0.0001,
        _ => true,
    }
}

fn f64_diff(left: Option<f64>, right: Option<f64>) -> bool {
    match (left, right) {
        (None, None) => false,
        (Some(a), Some(b)) => (a - b).abs() > 0.0001,
        _ => true,
    }
}

pub(super) fn actuals_conflict(current: &ProjectTask, incoming: &ProjectTask) -> bool {
    if !has_local_actuals(current) || !incoming_has_actuals(incoming) {
        return false;
    }
    f32_diff(current.actual_hours, incoming.actual_hours)
        || current.actual_start != incoming.actual_start
        || current.actual_finish != incoming.actual_finish
        || current.actual_work != incoming.actual_work
        || current.percent_complete != incoming.percent_complete
}

pub(super) fn task_is_approved(project: &Project, task_id: Uuid) -> bool {
    project.baselines.iter().any(|slot| {
        slot.revisions
            .iter()
            .any(|revision| revision.tasks.iter().any(|task| task.task_id == task_id))
    })
}

pub(super) fn dependency_signature(
    dependency: &crate::types::TaskDependency,
    uid_by_id: &HashMap<Uuid, Option<i64>>,
) -> (Option<i64>, String, i32, Option<i32>) {
    (
        uid_by_id.get(&dependency.predecessor_id).copied().flatten(),
        format!("{:?}", dependency.dependency_type),
        dependency.lag_days,
        dependency.lag_working_ticks,
    )
}

pub(super) fn dependency_effects(
    current: &ProjectTask,
    incoming: &ProjectTask,
    current_uid_by_id: &HashMap<Uuid, Option<i64>>,
    incoming_uid_by_id: &HashMap<Uuid, Option<i64>>,
) -> Vec<String> {
    let mut left: Vec<_> = current
        .dependencies
        .iter()
        .map(|dep| dependency_signature(dep, current_uid_by_id))
        .collect();
    let mut right: Vec<_> = incoming
        .dependencies
        .iter()
        .map(|dep| dependency_signature(dep, incoming_uid_by_id))
        .collect();
    left.sort();
    right.sort();
    let mut effects = Vec::new();
    for edge in &right {
        if !left.contains(edge) {
            effects.push(format!(
                "dependency_added:predecessor={:?}:type={}:lag={}:ticks={:?}",
                edge.0, edge.1, edge.2, edge.3
            ));
        }
    }
    for edge in &left {
        if !right.contains(edge) {
            effects.push(format!(
                "dependency_removed:predecessor={:?}:type={}:lag={}:ticks={:?}",
                edge.0, edge.1, edge.2, edge.3
            ));
        }
    }
    if effects.is_empty() && left != right {
        effects.push("dependency_changed".to_string());
    }
    effects
}

pub(super) fn compare_task_fields(current: &ProjectTask, incoming: &ProjectTask) -> Vec<String> {
    let mut fields = Vec::new();
    let mut push = |name: &str, changed: bool| {
        if changed {
            fields.push(name.to_string());
        }
    };
    push("name", current.name != incoming.name);
    push("description", current.description != incoming.description);
    push("wbs", current.wbs != incoming.wbs);
    push("outline_level", current.outline_level != incoming.outline_level);
    push("task_type", current.task_type != incoming.task_type);
    push("start_date", current.start_date != incoming.start_date);
    push("end_date", current.end_date != incoming.end_date);
    push("duration_days", current.duration_days != incoming.duration_days);
    push(
        "duration_working_minutes",
        current.duration_working_minutes != incoming.duration_working_minutes,
    );
    push("percent_complete", current.percent_complete != incoming.percent_complete);
    push("status", current.status != incoming.status);
    push("priority", current.priority != incoming.priority);
    push("estimated_hours", f32_diff(current.estimated_hours, incoming.estimated_hours));
    push("actual_hours", f32_diff(current.actual_hours, incoming.actual_hours));
    push("cost", f64_diff(current.cost, incoming.cost));
    push("notes", current.notes != incoming.notes);
    push("is_milestone", current.is_milestone != incoming.is_milestone);
    push("is_summary", current.is_summary != incoming.is_summary);
    push("actual_start", current.actual_start != incoming.actual_start);
    push("actual_finish", current.actual_finish != incoming.actual_finish);
    push("actual_work", current.actual_work != incoming.actual_work);
    push("remaining_duration_days", current.remaining_duration_days != incoming.remaining_duration_days);
    push("remaining_work_hours", f32_diff(current.remaining_work_hours, incoming.remaining_work_hours));
    push("fixed_cost", f64_diff(current.fixed_cost, incoming.fixed_cost));
    push("task_mode", current.meta.task_mode != incoming.meta.task_mode);
    push("constraint_type", current.meta.constraint_type != incoming.meta.constraint_type);
    push("constraint_date", current.meta.constraint_date != incoming.meta.constraint_date);
    push("deadline", current.meta.deadline != incoming.meta.deadline);
    push("elapsed_duration", current.meta.elapsed_duration != incoming.meta.elapsed_duration);
    push("calendar_uid", current.meta.calendar_uid != incoming.meta.calendar_uid);
    fields
}

pub(super) fn row_kind(
    current: Option<&ProjectTask>,
    incoming: Option<&ProjectTask>,
    moved: bool,
    conflicting: bool,
    changed_fields: &[String],
) -> &'static str {
    if conflicting {
        return "conflicting";
    }
    match (current, incoming) {
        (None, Some(_)) => "added",
        (Some(_), None) => "deleted",
        (Some(_), Some(_)) if moved => "moved",
        (Some(_), Some(_)) if !changed_fields.is_empty() => "changed",
        _ => "unchanged",
    }
}

pub(super) fn count_row(summary: &mut RevisionChangeSummary, kind: &str) {
    match kind {
        "added" => summary.added += 1,
        "moved" => summary.moved += 1,
        "changed" => summary.changed += 1,
        "deleted" => summary.deleted += 1,
        "conflicting" => summary.conflicting += 1,
        _ => summary.unchanged += 1,
    }
}

pub(super) fn has_duplicate(values: &[Option<i64>]) -> (HashSet<i64>, Vec<i64>) {
    let mut seen: HashSet<i64> = HashSet::new();
    let mut duplicates: HashSet<i64> = HashSet::new();
    let mut ordered = Vec::new();
    for value in values.iter().flatten() {
        if !seen.insert(*value) && duplicates.insert(*value) {
            ordered.push(*value);
        }
    }
    (duplicates, ordered)
}

pub(super) fn collect_reference_issues(
    incoming: &ImportResult,
    incoming_task_ids: &HashSet<Uuid>,
    incoming_resource_ids: &HashSet<Uuid>,
    duplicate_uids: &mut Vec<RevisionIssue>,
    unresolved_references: &mut Vec<RevisionIssue>,
) {
    for task in &incoming.tasks {
        if task_uid(task).is_none() {
            unresolved_references.push(RevisionIssue {
                entity: "task".to_string(),
                source_uid: None,
                code: "MISSING_SOURCE_UID".to_string(),
                message: format!("Task '{}' has no typed source UID.", task.name),
            });
        }
        if let Some(parent_id) = task.parent_id {
            if parent_id != task.id && !incoming_task_ids.contains(&parent_id) {
                unresolved_references.push(RevisionIssue {
                    entity: "task".to_string(),
                    source_uid: task_uid(task),
                    code: "UNRESOLVED_PARENT".to_string(),
                    message: format!("Task '{}' references a parent task that is not in the imported file.", task.name),
                });
            }
        }
        for dependency in &task.dependencies {
            if !incoming_task_ids.contains(&dependency.predecessor_id) {
                unresolved_references.push(RevisionIssue {
                    entity: "task".to_string(),
                    source_uid: task_uid(task),
                    code: "UNRESOLVED_PREDECESSOR".to_string(),
                    message: format!("Task '{}' references a predecessor that is not in the imported file.", task.name),
                });
            }
        }
    }
    for assignment in &incoming.assignments {
        if !incoming_task_ids.contains(&assignment.task_id)
            || !incoming_resource_ids.contains(&assignment.resource_id)
        {
            unresolved_references.push(RevisionIssue {
                entity: "assignment".to_string(),
                source_uid: assignment.meta.source.source_uid,
                code: "UNRESOLVED_ASSIGNMENT_REFERENCE".to_string(),
                message: "An assignment references a task or resource that is not in the imported file.".to_string(),
            });
        }
    }
    for warning in &incoming.warnings {
        if warning.code.contains("DUPLICATE") {
            duplicate_uids.push(RevisionIssue {
                entity: "task".to_string(),
                source_uid: None,
                code: warning.code.clone(),
                message: warning.message.clone(),
            });
        } else if warning.code.contains("NOT_FOUND")
            || warning.code.contains("MISSING")
            || warning.code.contains("UNRESOLVED")
        {
            unresolved_references.push(RevisionIssue {
                entity: "task".to_string(),
                source_uid: None,
                code: warning.code.clone(),
                message: warning.message.clone(),
            });
        }
    }
}
