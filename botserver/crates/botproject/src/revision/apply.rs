use std::collections::{HashMap, HashSet};

use chrono::Utc;
use uuid::Uuid;

use crate::import::ImportResult;
use crate::types::*;

use super::identity::revision_apply_key;
use super::preview::preview_import;
use super::preview_helpers::{
    actuals_conflict, has_local_actuals, incoming_has_actuals, task_is_approved,
};
use super::schedule_impact::validate_final_schedule;
use super::types::*;

fn decision_choice(
    decisions: &[RevisionDecision],
    code: &str,
    subject_id: Option<Uuid>,
) -> Option<String> {
    decisions
        .iter()
        .rev()
        .find(|decision| decision.code == code && decision.subject_id == subject_id)
        .or_else(|| {
            decisions
                .iter()
                .rev()
                .find(|decision| decision.code == code && decision.subject_id.is_none())
        })
        .map(|decision| decision.choice.clone())
}

fn validate_decisions(preview: &ImportPreview, decisions: &[RevisionDecision]) -> Result<(), RevisionError> {
    for pending in &preview.pending_decisions {
        let decision = decisions
            .iter()
            .rev()
            .find(|decision| {
                decision.code == pending.code && decision.subject_id == pending.subject_id
            })
            .or_else(|| {
                decisions.iter().rev().find(|decision| {
                    decision.code == pending.code && decision.subject_id.is_none()
                })
            });
        let Some(decision) = decision else {
            return Err(RevisionError::MissingDecision(format!(
                "Decision is required for {}: {}",
                pending.code, pending.message
            )));
        };
        if !pending.choices.iter().any(|choice| choice == &decision.choice) {
            return Err(RevisionError::InvalidDecision(format!(
                "Decision '{}' is not valid for {}; expected one of {}",
                decision.choice,
                pending.code,
                pending.choices.join(", ")
            )));
        }
    }
    if preview.lineage_status == LineageStatus::Mismatch {
        return Err(RevisionError::LineageMismatch(
            "The source plan lineage does not match the current project. Import this file as a new project instead.".to_string(),
        ));
    }
    if !preview.blocking_issues.is_empty() {
        let message = preview
            .blocking_issues
            .iter()
            .map(|issue| issue.message.clone())
            .collect::<Vec<_>>()
            .join("; ");
        if preview
            .blocking_issues
            .iter()
            .any(|issue| issue.code == "UNKNOWN_RESOURCE_UNITS_VERSION")
        {
            return Err(RevisionError::InvalidResourceUnits(message));
        }
        return Err(RevisionError::ScheduleConflict(message));
    }
    if !preview.unresolved_references.is_empty() {
        let message = preview
            .unresolved_references
            .iter()
            .map(|issue| format!("{}: {}", issue.code, issue.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(RevisionError::UnresolvedReferences(format!(
            "Unresolved references block applying the revision: {message}"
        )));
    }
    Ok(())
}

fn copy_local_actuals(target: &mut ProjectTask, source: &ProjectTask) {
    target.actual_start = source.actual_start;
    target.actual_finish = source.actual_finish;
    target.actual_hours = source.actual_hours;
    target.actual_work = source.actual_work.clone();
    target.percent_complete = source.percent_complete;
    target.status = source.status;
    target.physical_percent_complete = source.physical_percent_complete;
    target.percent_work_complete = source.percent_work_complete;
    target.remaining_duration_days = source.remaining_duration_days;
    target.remaining_work_hours = source.remaining_work_hours;
}

fn apply_task_actuals(
    target: &mut ProjectTask,
    matched: &ProjectTask,
    incoming: &ProjectTask,
    decisions: &[RevisionDecision],
) {
    if actuals_conflict(matched, incoming) {
        let choice = decision_choice(decisions, "CONFLICTING_LOCAL_ACTUALS", Some(matched.id));
        if choice.as_deref() == Some("keep_local") {
            copy_local_actuals(target, matched);
        }
        return;
    }
    if has_local_actuals(matched) && !incoming_has_actuals(incoming) {
        copy_local_actuals(target, matched);
    }
}

fn task_kept_on_removal(
    current_project: &Project,
    current_task: &ProjectTask,
    incoming_tasks_by_uid: &HashMap<i64, &ProjectTask>,
    decisions: &[RevisionDecision],
) -> bool {
    let Some(uid) = current_task.meta.source.source_uid else {
        return true;
    };
    if incoming_tasks_by_uid.contains_key(&uid) {
        return true;
    }
    let approved = task_is_approved(current_project, current_task.id);
    if approved {
        return decision_choice(decisions, "REMOVED_APPROVED_WORK", Some(current_task.id)).as_deref()
            == Some("keep");
    }
    false
}

/// #4275 — merge an incoming revision with the current project snapshot while
/// keeping matched internal IDs, local actuals, assignments, baselines and
/// project-level history. Decisions must already cover preview conflicts.
pub fn apply_import(
    current_project: &Project,
    current_tasks: &[ProjectTask],
    current_resources: &[Resource],
    current_assignments: &[ResourceAssignment],
    incoming: &ImportResult,
    decisions: &[RevisionDecision],
) -> Result<RevisionApplyOutput, RevisionError> {
    let apply_key = revision_apply_key(current_project.id, incoming);
    if current_project
        .settings
        .applied_revision_keys
        .iter()
        .any(|key| key == &apply_key)
    {
        return Ok(RevisionApplyOutput {
            project: current_project.clone(),
            tasks: current_tasks.to_vec(),
            resources: current_resources.to_vec(),
            assignments: current_assignments.to_vec(),
            applied_changes: RevisionChangeSummary::default(),
            warnings: incoming.warnings.clone(),
        });
    }
    let preview = preview_import(
        Some(current_project),
        current_tasks,
        current_resources,
        current_assignments,
        incoming,
    );
    validate_decisions(&preview, decisions)?;
    let allow_match = preview.lineage_status != LineageStatus::Mismatch;

    let mut merged_project = current_project.clone();
    merged_project.name = incoming.project.name.clone();
    merged_project.description = incoming
        .project
        .description
        .clone()
        .or_else(|| current_project.description.clone());
    merged_project.start_date = incoming.project.start_date;
    merged_project.end_date = incoming.project.end_date.or(current_project.end_date);
    merged_project.status_date = incoming.project.status_date.or(current_project.status_date);
    let mut settings = incoming.project.settings.clone();
    settings.source_plan_id = incoming
        .project
        .settings
        .source_plan_id
        .clone()
        .or_else(|| current_project.settings.source_plan_id.clone());
    settings.source_plan_uid = incoming
        .project
        .settings
        .source_plan_uid
        .or(current_project.settings.source_plan_uid);
    settings.applied_revision_keys = current_project.settings.applied_revision_keys.clone();
    settings.import_key = current_project.settings.import_key.clone();
    if settings.calendars.is_empty() {
        settings.calendars = current_project.settings.calendars.clone();
    }
    if settings.preserved_source_xml.is_empty() {
        settings.preserved_source_xml = current_project.settings.preserved_source_xml.clone();
    }
    if settings.source_kind.is_none() {
        settings.source_kind = current_project.settings.source_kind.clone();
    }
    if settings.source_calendar_uid.is_none() {
        settings.source_calendar_uid = current_project.settings.source_calendar_uid;
        settings.source_calendar_name = current_project.settings.source_calendar_name.clone();
    }
    let settings_plan_id = settings.source_plan_id.clone();
    for (index, calendar) in settings.calendars.iter_mut().enumerate() {
        if calendar.source.source_plan_id.is_none() {
            calendar.source.source_plan_id = settings_plan_id.clone();
        }
        if calendar.source.source_uid.is_none() {
            calendar.source.source_uid = calendar.uid.map(i64::from);
        }
        if calendar.source.sibling_order.is_none() {
            calendar.source.sibling_order = Some(index as u32);
        }
    }
    merged_project.settings = settings;
    merged_project.baselines = if current_project.baselines.is_empty() {
        incoming.project.baselines.clone()
    } else {
        current_project.baselines.clone()
    };
    merged_project.reporting_publications = current_project.reporting_publications.clone();
    merged_project.revision_rollbacks = current_project.revision_rollbacks.clone();
    merged_project.updated_at = Utc::now();
    let plan_id = merged_project.settings.source_plan_id.clone();

    // ---- Tasks -----------------------------------------------------------
    let mut current_tasks_by_uid: HashMap<i64, &ProjectTask> = HashMap::new();
    for task in current_tasks {
        if let Some(uid) = task.meta.source.source_uid {
            current_tasks_by_uid.entry(uid).or_insert(task);
        }
    }
    let mut incoming_tasks_by_uid: HashMap<i64, &ProjectTask> = HashMap::new();
    for task in &incoming.tasks {
        if let Some(uid) = task.meta.source.source_uid {
            incoming_tasks_by_uid.entry(uid).or_insert(task);
        }
    }
    let mut incoming_duplicate_uids: HashSet<i64> = HashSet::new();
    {
        let mut seen: HashSet<i64> = HashSet::new();
        for task in &incoming.tasks {
            if let Some(uid) = task.meta.source.source_uid {
                if !seen.insert(uid) {
                    incoming_duplicate_uids.insert(uid);
                }
            }
        }
    }
    let mut final_task_id_by_incoming_id: HashMap<Uuid, Uuid> = HashMap::new();
    let mut matched_current_task_ids: HashSet<Uuid> = HashSet::new();
    let mut seen_incoming_task_uids: HashSet<i64> = HashSet::new();
    for task in &incoming.tasks {
        let uid = task.meta.source.source_uid;
        if let Some(value) = uid {
            if incoming_duplicate_uids.contains(&value) && !seen_incoming_task_uids.insert(value) {
                continue;
            }
        }
        let matched = if allow_match {
            uid.and_then(|value| current_tasks_by_uid.get(&value).copied())
        } else {
            None
        };
        if let Some(current) = matched {
            matched_current_task_ids.insert(current.id);
            final_task_id_by_incoming_id.insert(task.id, current.id);
        } else {
            final_task_id_by_incoming_id.insert(task.id, task.id);
        }
    }

    let now = Utc::now();
    let mut next_tasks: Vec<ProjectTask> = Vec::new();
    let mut seen_output_task_uids: HashSet<i64> = HashSet::new();
    for incoming_task in &incoming.tasks {
        let uid = incoming_task.meta.source.source_uid;
        if let Some(value) = uid {
            if incoming_duplicate_uids.contains(&value) && !seen_output_task_uids.insert(value) {
                continue;
            }
        }
        let Some(final_id) = final_task_id_by_incoming_id
            .get(&incoming_task.id)
            .copied()
        else {
            continue;
        };
        let matched = if allow_match {
            uid.and_then(|value| current_tasks_by_uid.get(&value).copied())
        } else {
            None
        };
        let mut next_task = incoming_task.clone();
        next_task.id = final_id;
        next_task.project_id = current_project.id;
        next_task.updated_at = now;
        if let Some(current) = matched {
            next_task.created_at = current.created_at;
            next_task.description = next_task
                .description
                .clone()
                .or_else(|| current.description.clone());
            next_task.notes = next_task.notes.clone().or_else(|| current.notes.clone());
            apply_task_actuals(&mut next_task, current, incoming_task, decisions);
        }
        next_task.meta.source.source_plan_id = plan_id.clone();
        next_task.parent_id = next_task.parent_id.and_then(|old_parent| {
            if old_parent == incoming_task.id {
                None
            } else {
                final_task_id_by_incoming_id.get(&old_parent).copied()
            }
        });
        let dependencies: Vec<TaskDependency> = incoming_task
            .dependencies
            .iter()
            .filter_map(|dependency| {
                final_task_id_by_incoming_id
                    .get(&dependency.predecessor_id)
                    .copied()
                    .map(|predecessor_id| TaskDependency {
                        predecessor_id,
                        dependency_type: dependency.dependency_type,
                        lag_days: dependency.lag_days,
                        lag_working_ticks: dependency.lag_working_ticks,
                    })
            })
            .collect();
        next_task.dependencies = dependencies;
        next_tasks.push(next_task);
    }

    for current_task in current_tasks {
        if let Some(uid) = current_task.meta.source.source_uid {
            if incoming_tasks_by_uid.contains_key(&uid) && allow_match {
                continue;
            }
        }
        if !task_kept_on_removal(
            current_project,
            current_task,
            &incoming_tasks_by_uid,
            decisions,
        ) {
            continue;
        }
        if matched_current_task_ids.contains(&current_task.id) {
            continue;
        }
        let mut kept = current_task.clone();
        kept.meta.source.source_plan_id = plan_id.clone();
        kept.updated_at = now;
        next_tasks.push(kept);
    }

    let final_task_ids: HashSet<Uuid> = next_tasks.iter().map(|task| task.id).collect();
    for task in &next_tasks {
        for dependency in &task.dependencies {
            if !final_task_ids.contains(&dependency.predecessor_id) {
                return Err(RevisionError::ScheduleConflict(format!(
                    "Task '{}' references a missing predecessor; the proposed schedule is blocked.",
                    task.name
                )));
            }
        }
    }
    for task in &mut next_tasks {
        if let Some(parent) = task.parent_id {
            if !final_task_ids.contains(&parent) {
                task.parent_id = None;
            }
        }
        task.dependencies
            .retain(|dependency| final_task_ids.contains(&dependency.predecessor_id));
    }
    validate_final_schedule(&merged_project, &next_tasks)
        .map_err(RevisionError::ScheduleConflict)?;

    // ---- Resources and assignments --------------------------------------
    let (next_resources, next_assignments) = super::apply_entities::merge_entities(
        current_project,
        &plan_id,
        allow_match,
        current_resources,
        current_assignments,
        incoming,
        &final_task_id_by_incoming_id,
        &final_task_ids,
    );
    let mut assigned_by_task: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for assignment in &next_assignments {
        let list = assigned_by_task.entry(assignment.task_id).or_default();
        if !list.contains(&assignment.resource_id) {
            list.push(assignment.resource_id);
        }
    }
    for task in &mut next_tasks {
        task.assigned_to = assigned_by_task.get(&task.id).cloned().unwrap_or_default();
    }

    Ok(RevisionApplyOutput {
        project: merged_project,
        tasks: next_tasks,
        resources: next_resources,
        assignments: next_assignments,
        applied_changes: preview.changes,
        warnings: incoming.warnings.clone(),
    })
}
