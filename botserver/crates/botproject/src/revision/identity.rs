use crate::import::ImportResult;
use crate::types::{Project, ProjectTask, Resource, ResourceAssignment};

use super::types::{LineageStatus, PendingDecision, RevisionIssue, RevisionRow};

pub(super) fn normalized_plan_id(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|candidate| !candidate.is_empty())
        .map(str::to_string)
}

/// #4275 — verify source plan lineage from explicit plan identity (or root
/// plan UID when carried by the format) before UIDs are allowed to match.
pub(super) fn verify_lineage(current: &Project, incoming: &ImportResult) -> LineageStatus {
    let current_id = normalized_plan_id(current.settings.source_plan_id.as_deref());
    let incoming_id = normalized_plan_id(incoming.project.settings.source_plan_id.as_deref());
    match (current_id, incoming_id) {
        (Some(left), Some(right)) if left == right => LineageStatus::Verified,
        (Some(_), Some(_)) => LineageStatus::Mismatch,
        (None, None) => match (
            current.settings.source_plan_uid,
            incoming.project.settings.source_plan_uid,
        ) {
            (Some(left), Some(right)) if left == right => LineageStatus::Verified,
            (Some(_), Some(_)) => LineageStatus::Mismatch,
            _ => LineageStatus::Uncertain,
        },
        _ => LineageStatus::Uncertain,
    }
}

/// #4275 — stable content fingerprint for idempotent revision reimports.
/// Internal UUIDs and timestamps are intentionally excluded.
pub fn plan_fingerprint(result: &ImportResult) -> String {
    let mut buffer = String::new();
    buffer.push_str("project|");
    buffer.push_str(result.project.name.trim());
    buffer.push('|');
    buffer.push_str(&result.project.start_date.to_string());
    buffer.push('|');
    if let Some(end) = result.project.end_date {
        buffer.push_str(&end.to_string());
    }
    buffer.push('|');
    buffer.push_str(result.project.settings.source_plan_id.as_deref().unwrap_or(""));
    buffer.push('|');
    if let Some(uid) = result.project.settings.source_plan_uid {
        buffer.push_str(&uid.to_string());
    }
    buffer.push('|');
    buffer.push_str(&format!(
        "{:?}|{:?}|{:?}|{}",
        result.project.settings.working_days,
        result.project.settings.working_windows,
        result.project.settings.calendars,
        result.project.settings.hours_per_day.to_bits()
    ));
    let task_uid_by_id: std::collections::HashMap<uuid::Uuid, Option<i64>> = result
        .tasks
        .iter()
        .map(|task| (task.id, task.meta.source.source_uid))
        .collect();
    let resource_uid_by_id: std::collections::HashMap<uuid::Uuid, Option<i64>> = result
        .resources
        .iter()
        .map(|resource| (resource.id, resource.meta.source.source_uid))
        .collect();
    let mut tasks: Vec<&ProjectTask> = result.tasks.iter().collect();
    tasks.sort_by_key(|task| {
        (
            task.meta.source.source_uid.unwrap_or(i64::MAX),
            task.wbs.clone(),
            task.name.clone(),
        )
    });
    for task in tasks {
        push_task(&mut buffer, task, &task_uid_by_id);
    }
    let mut resources: Vec<&Resource> = result.resources.iter().collect();
    resources.sort_by_key(|resource| {
        (
            resource.meta.source.source_uid.unwrap_or(i64::MAX),
            resource.name.clone(),
        )
    });
    for resource in resources {
        buffer.push_str("resource|");
        buffer.push_str(resource.meta.source.source_uid.map(|uid| uid.to_string()).as_deref().unwrap_or(""));
        buffer.push('|');
        buffer.push_str(resource.name.trim());
        buffer.push('|');
        buffer.push_str(&format!(
            "{:?}|{:?}|{:?}|{}|{}|{}",
            resource.resource_type,
            resource.email,
            resource.max_units.to_bits(),
            resource.standard_rate.unwrap_or_default().to_bits(),
            resource.overtime_rate.unwrap_or_default().to_bits(),
            resource.cost_per_use.unwrap_or_default().to_bits()
        ));
    }
    let mut assignments: Vec<&ResourceAssignment> = result.assignments.iter().collect();
    assignments.sort_by_key(|assignment| {
        (
            assignment.meta.source.source_uid.unwrap_or(i64::MAX),
            task_uid_by_id
                .get(&assignment.task_id)
                .copied()
                .flatten()
                .unwrap_or(i64::MAX),
            resource_uid_by_id
                .get(&assignment.resource_id)
                .copied()
                .flatten()
                .unwrap_or(i64::MAX),
        )
    });
    for assignment in assignments {
        buffer.push_str("assignment|");
        buffer.push_str(assignment.meta.source.source_uid.map(|uid| uid.to_string()).as_deref().unwrap_or(""));
        buffer.push('|');
        let task_uid = task_uid_by_id
            .get(&assignment.task_id)
            .copied()
            .flatten();
        let resource_uid = resource_uid_by_id
            .get(&assignment.resource_id)
            .copied()
            .flatten();
        buffer.push_str(&format!(
            "{:?}|{:?}|{}|{}|{}|{}|{}",
            task_uid,
            resource_uid,
            assignment.units.to_bits(),
            assignment.work_hours.to_bits(),
            assignment.start_date,
            assignment.end_date,
            assignment.cost.to_bits()
        ));
    }
    fnv1a_hex(buffer.as_bytes())
}

fn push_task(
    buffer: &mut String,
    task: &ProjectTask,
    task_uid_by_id: &std::collections::HashMap<uuid::Uuid, Option<i64>>,
) {
    buffer.push_str("task|");
    buffer.push_str(task.meta.source.source_uid.map(|uid| uid.to_string()).as_deref().unwrap_or(""));
    buffer.push('|');
    buffer.push_str(&task.meta.source.sibling_order.map(|order| order.to_string()).as_deref().unwrap_or(""));
    buffer.push('|');
    buffer.push_str(task.name.trim());
    buffer.push('|');
    buffer.push_str(&task.wbs);
    buffer.push('|');
    buffer.push_str(&task.outline_level.to_string());
    buffer.push('|');
    buffer.push_str(&task.start_date.to_string());
    buffer.push('|');
    buffer.push_str(&task.end_date.to_string());
    buffer.push('|');
    buffer.push_str(&format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        task.duration_days,
        task.duration_working_minutes.unwrap_or(u32::MAX),
        task.percent_complete,
        task.is_milestone,
        task.is_summary,
        task.priority as u8,
        task.estimated_hours.unwrap_or_default().to_bits(),
        task.actual_hours.unwrap_or_default().to_bits(),
        task.cost.unwrap_or_default().to_bits(),
        task.notes.as_deref().unwrap_or("")
    ));
    buffer.push('|');
    for dependency in &task.dependencies {
        let predecessor_uid = task_uid_by_id
            .get(&dependency.predecessor_id)
            .copied()
            .flatten();
        buffer.push_str(&format!(
            "{:?}:{:?}:{}:{};",
            predecessor_uid,
            dependency.dependency_type,
            dependency.lag_days,
            dependency.lag_working_ticks.unwrap_or(i32::MIN)
        ));
    }
}

fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

/// P07 — source metadata omitted from the semantic plan fingerprint (timezone
/// disclosures, preserved unknown XML, time-of-day/constraint metadata and
/// import warnings) still changes the approval seen by the planner.
fn source_binding_fingerprint(incoming: &ImportResult) -> String {
    let mut buffer = String::new();
    buffer.push_str(&format!(
        "project_meta|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}\n",
        incoming.project.status_date,
        incoming.project.settings.schedule_direction,
        incoming.project.settings.project_start_datetime,
        incoming.project.settings.project_finish_datetime,
        incoming.project.settings.source_calendar_uid,
        incoming.project.settings.source_calendar_name,
        incoming.project.settings.preserved_source_xml,
        incoming.warnings
    ));
    let task_uid_by_id: std::collections::HashMap<uuid::Uuid, Option<i64>> = incoming
        .tasks
        .iter()
        .map(|task| (task.id, task.meta.source.source_uid))
        .collect();
    let resource_uid_by_id: std::collections::HashMap<uuid::Uuid, Option<i64>> = incoming
        .resources
        .iter()
        .map(|resource| (resource.id, resource.meta.source.source_uid))
        .collect();
    let mut tasks: Vec<&ProjectTask> = incoming.tasks.iter().collect();
    tasks.sort_by_key(|task| {
        (
            task.meta.source.source_uid.unwrap_or(i64::MAX),
            task.wbs.clone(),
            task.name.clone(),
        )
    });
    for task in tasks {
        let parent_uid = task
            .parent_id
            .and_then(|parent_id| task_uid_by_id.get(&parent_id).copied().flatten());
        buffer.push_str(&format!(
            "task_meta|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}\n",
            format!("{:?}", task.meta.source.source_uid),
            format!("{:?}", parent_uid),
            format!("{:?}", task.meta.start_datetime),
            format!("{:?}", task.meta.end_datetime),
            format!("{:?}", task.meta.raw_source_duration),
            format!("{:?}", task.meta.task_mode),
            format!("{:?}", task.meta.constraint_type),
            format!("{:?}", task.meta.constraint_date),
            format!("{:?}", task.meta.deadline),
            format!("{:?}", task.meta.elapsed_duration),
            format!("{:?}", task.meta.calendar_uid),
            format!("{:?}", task.actual_start),
            format!("{:?}", task.actual_finish),
            format!("{:?}", task.actual_hours),
            format!("{:?}", task.actual_work),
            format!("{:?}", task.remaining_duration_days),
            format!("{:?}", task.remaining_work_hours),
            format!("{:?}", task.physical_percent_complete),
            format!("{:?}", task.percent_work_complete),
            format!("{:?}", task.status),
            format!("{:?}", task.fixed_cost),
            format!("{:?}", task.is_manual),
            format!("{:?}", task.meta.source.sibling_order)
        ));
    }
    let mut resources: Vec<&Resource> = incoming.resources.iter().collect();
    resources.sort_by_key(|resource| {
        (
            resource.meta.source.source_uid.unwrap_or(i64::MAX),
            resource.name.clone(),
        )
    });
    for resource in resources {
        buffer.push_str(&format!(
            "resource_meta|{:?}|{:?}|{:?}\n",
            resource.meta.source.source_uid,
            resource.meta.calendar_uid,
            resource.meta.units_version
        ));
    }
    let mut assignments: Vec<&ResourceAssignment> = incoming.assignments.iter().collect();
    assignments.sort_by_key(|assignment| {
        (
            assignment.meta.source.source_uid.unwrap_or(i64::MAX),
            task_uid_by_id
                .get(&assignment.task_id)
                .copied()
                .flatten()
                .unwrap_or(i64::MAX),
            resource_uid_by_id
                .get(&assignment.resource_id)
                .copied()
                .flatten()
                .unwrap_or(i64::MAX),
        )
    });
    for assignment in assignments {
        let task_uid = task_uid_by_id
            .get(&assignment.task_id)
            .copied()
            .flatten();
        let resource_uid = resource_uid_by_id
            .get(&assignment.resource_id)
            .copied()
            .flatten();
        buffer.push_str(&format!(
            "assignment_meta|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}\n",
            assignment.meta.source.source_uid,
            task_uid,
            resource_uid,
            assignment.meta.units_present,
            assignment.meta.work_present,
            assignment.meta.start_datetime,
            assignment.meta.end_datetime,
            assignment.meta.units_version
        ));
    }
    fnv1a_hex(buffer.as_bytes())
}

pub fn revision_apply_key(project_id: uuid::Uuid, incoming: &ImportResult) -> String {
    format!("revision:{project_id}:{}", plan_fingerprint(incoming))
}

/// P07 — bind an approval to the previewed source bytes, current project
/// revision and exact affected entity set. Any change to the source, project
/// revision, rows, decisions or blockers produces a different token.
pub fn preview_approval_token(
    current: Option<&Project>,
    incoming: &ImportResult,
    rows: &[RevisionRow],
    pending_decisions: &[PendingDecision],
    blocking_issues: &[RevisionIssue],
) -> String {
    let mut buffer = String::new();
    buffer.push_str("approval|");
    let project_id = current.map(|project| project.id).unwrap_or_else(uuid::Uuid::nil);
    buffer.push_str(&revision_apply_key(project_id, incoming));
    buffer.push('|');
    buffer.push_str("base_revision|");
    buffer.push_str(&current.map(|project| project.revision).unwrap_or(0).to_string());
    buffer.push('|');
    buffer.push_str("source_kind|");
    buffer.push_str(
        incoming
            .project
            .settings
            .source_kind
            .as_deref()
            .unwrap_or(""),
    );
    buffer.push('\n');
    buffer.push_str("source_detail|");
    buffer.push_str(&source_binding_fingerprint(incoming));
    buffer.push('\n');
    let mut row_keys: Vec<String> = rows
        .iter()
        .map(|row| {
            format!(
                "row|{}|{:?}|{}|{:?}|{:?}|{}|{}|{}",
                row.entity,
                row.source_uid,
                row.kind,
                row.current_id,
                row.incoming_id,
                row.changed_fields.join(","),
                row.dependency_effects.join(","),
                row.requires_decision
            )
        })
        .collect();
    row_keys.sort();
    for key in row_keys {
        buffer.push_str(&key);
        buffer.push('\n');
    }
    let mut decision_keys: Vec<String> = pending_decisions
        .iter()
        .map(|decision| {
            format!(
                "decision|{}|{:?}|{}|{}",
                decision.code,
                decision.subject_id,
                decision.choices.join(","),
                decision.message
            )
        })
        .collect();
    decision_keys.sort();
    for key in decision_keys {
        buffer.push_str(&key);
        buffer.push('\n');
    }
    let mut blocker_keys: Vec<String> = blocking_issues
        .iter()
        .map(|issue| {
            format!(
                "blocker|{}|{:?}|{}|{}",
                issue.entity, issue.source_uid, issue.code, issue.message
            )
        })
        .collect();
    blocker_keys.sort();
    for key in blocker_keys {
        buffer.push_str(&key);
        buffer.push('\n');
    }
    fnv1a_hex(buffer.as_bytes())
}
