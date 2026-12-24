use chrono::Timelike;
use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::import::ImportResult;
use crate::types::{Project, ProjectTask, Resource, ResourceAssignment};

use super::identity::{preview_approval_token, revision_apply_key, verify_lineage};
use super::schedule_impact::{blocking_issues, build_affected_tasks};
use super::preview_entities::preview_other_entities;
use super::preview_helpers::*;
use super::types::*;

pub fn preview_import(
    current: Option<&Project>,
    current_tasks: &[ProjectTask],
    current_resources: &[Resource],
    current_assignments: &[ResourceAssignment],
    incoming: &ImportResult,
) -> ImportPreview {
    let warnings = incoming.warnings.clone();
    let mut rows = Vec::new();
    let mut pending_decisions = Vec::new();
    let mut duplicate_uids = Vec::new();
    let mut unresolved_references = Vec::new();
    let mut changes = RevisionChangeSummary::default();

    let (lineage_status, lineage_verified, already_applied, allow_match) = match current {
        Some(project) => {
            let status = verify_lineage(project, incoming);
            let already = project
                .settings
                .applied_revision_keys
                .iter()
                .any(|key| key == &revision_apply_key(project.id, incoming));
            (
                status,
                status == LineageStatus::Verified,
                already,
                status != LineageStatus::Mismatch,
            )
        }
        None => (LineageStatus::Uncertain, false, false, false),
    };

    if current.is_some() && !already_applied {
        match lineage_status {
            LineageStatus::Verified => {}
            LineageStatus::Uncertain => pending_decisions.push(PendingDecision {
                code: "UNCERTAIN_LINEAGE".to_string(),
                subject_id: None,
                entity: "project".to_string(),
                source_uid: incoming.project.settings.source_plan_uid,
                message: "The source plan identity could not be verified against the current project. Choose whether to compare by source UID anyway.".to_string(),
                choices: vec!["accept_uncertain_lineage".to_string()],
            }),
            LineageStatus::Mismatch => pending_decisions.push(PendingDecision {
                code: "LINEAGE_MISMATCH".to_string(),
                subject_id: None,
                entity: "project".to_string(),
                source_uid: incoming.project.settings.source_plan_uid,
                message: "This file belongs to a different source plan. Same-number UIDs are not matched to the current project; import it as a new project instead.".to_string(),
                choices: vec!["import_as_new".to_string()],
            }),
        }
    }

    let incoming_task_ids: HashSet<Uuid> = incoming.tasks.iter().map(|task| task.id).collect();
    let incoming_resource_ids: HashSet<Uuid> = incoming
        .resources
        .iter()
        .map(|resource| resource.id)
        .collect();

    let (dup_task_uids, ordered_dup_tasks) =
        has_duplicate(&incoming.tasks.iter().map(task_uid).collect::<Vec<_>>());
    let (dup_resource_uids, ordered_dup_resources) = has_duplicate(
        &incoming
            .resources
            .iter()
            .map(|resource| resource.meta.source.source_uid)
            .collect::<Vec<_>>(),
    );
    let (dup_assignment_uids, ordered_dup_assignments) = has_duplicate(
        &incoming
            .assignments
            .iter()
            .map(|assignment| assignment.meta.source.source_uid)
            .collect::<Vec<_>>(),
    );
    let mut duplicate_found = false;
    for (entity, uids) in [
        ("task", ordered_dup_tasks),
        ("resource", ordered_dup_resources),
        ("assignment", ordered_dup_assignments),
    ] {
        for uid in uids {
            duplicate_found = true;
            duplicate_uids.push(RevisionIssue {
                entity: entity.to_string(),
                source_uid: Some(uid),
                code: format!("DUPLICATE_{}_UID", entity.to_uppercase()),
                message: format!(
                    "Source {entity} UID {uid} appears more than once in the imported file."
                ),
            });
        }
    }
    collect_reference_issues(
        incoming,
        &incoming_task_ids,
        &incoming_resource_ids,
        &mut duplicate_uids,
        &mut unresolved_references,
    );
    if !duplicate_uids.is_empty() {
        duplicate_found = true;
    }
    if duplicate_found && !already_applied {
        pending_decisions.push(PendingDecision {
            code: "DUPLICATE_SOURCE_UID".to_string(),
            subject_id: None,
            entity: "project".to_string(),
            source_uid: None,
            message: "The file contains duplicate source UIDs. Confirm to skip the later duplicates rather than matching ambiguous rows.".to_string(),
            choices: vec!["skip_duplicates".to_string()],
        });
    }

    let mut incoming_task_uid_by_id: HashMap<Uuid, Option<i64>> = HashMap::new();
    for task in &incoming.tasks {
        incoming_task_uid_by_id.insert(task.id, task_uid(task));
    }
    let mut current_task_uid_by_id: HashMap<Uuid, Option<i64>> = HashMap::new();
    let mut current_task_by_uid: HashMap<i64, &ProjectTask> = HashMap::new();
    for task in current_tasks {
        current_task_uid_by_id.insert(task.id, task_uid(task));
        if let Some(uid) = task_uid(task) {
            current_task_by_uid.entry(uid).or_insert(task);
        }
    }

    let mut matched_current_task_ids: HashSet<Uuid> = HashSet::new();
    let mut seen_incoming_task_uids: HashSet<i64> = HashSet::new();
    for incoming_task in &incoming.tasks {
        let uid = task_uid(incoming_task);
        if let Some(value) = uid {
            if dup_task_uids.contains(&value) && !seen_incoming_task_uids.insert(value) {
                continue;
            }
        }
        let current_task = if allow_match {
            uid.and_then(|value| current_task_by_uid.get(&value).copied())
        } else {
            None
        };
        if let Some(matched) = current_task {
            matched_current_task_ids.insert(matched.id);
        }
        let dependency_fx = match current_task {
            Some(matched) => dependency_effects(
                matched,
                incoming_task,
                &current_task_uid_by_id,
                &incoming_task_uid_by_id,
            ),
            None => incoming_task
                .dependencies
                .iter()
                .map(|dep| {
                    let sig = dependency_signature(dep, &incoming_task_uid_by_id);
                    format!(
                        "dependency_added:predecessor={:?}:type={}:lag={}",
                        sig.0, sig.1, sig.2
                    )
                })
                .collect(),
        };
        let mut changed_fields = match current_task {
            Some(matched) => compare_task_fields(matched, incoming_task),
            None => Vec::new(),
        };
        let mut moved = false;
        if let Some(matched) = current_task {
            let current_parent = matched.parent_id.and_then(|parent| {
                current_task_uid_by_id.get(&parent).copied().flatten()
            });
            let incoming_parent = incoming_task.parent_id.and_then(|parent| {
                incoming_task_uid_by_id.get(&parent).copied().flatten()
            });
            if current_parent != incoming_parent {
                changed_fields.push("parent".to_string());
                moved = true;
            }
            if matched.meta.source.sibling_order != incoming_task.meta.source.sibling_order {
                changed_fields.push("sibling_order".to_string());
                moved = true;
            }
            if !dependency_fx.is_empty() {
                changed_fields.push("dependencies".to_string());
            }
        }
        let conflict = !already_applied
            && match current_task {
                Some(matched) => actuals_conflict(matched, incoming_task),
                None => false,
            };
        if conflict {
            if let Some(matched) = current_task {
                pending_decisions.push(PendingDecision {
                    code: "CONFLICTING_LOCAL_ACTUALS".to_string(),
                    subject_id: Some(matched.id),
                    entity: "task".to_string(),
                    source_uid: uid,
                    message: format!(
                        "Local actuals on '{}' ({}) conflict with the incoming revision. Choose whether to keep local actuals or use the incoming values.",
                        matched.name, matched.wbs
                    ),
                    choices: vec!["keep_local".to_string(), "use_incoming".to_string()],
                });
            }
        }
        let milestone_effect = match (current_task, incoming_task.is_milestone) {
            (None, true) => Some("milestone_added".to_string()),
            (Some(matched), _) if matched.is_milestone && matched.name != incoming_task.name => {
                Some("milestone_renamed_identity_preserved".to_string())
            }
            (Some(matched), _) if matched.is_milestone != incoming_task.is_milestone => {
                Some("milestone_flag_changed".to_string())
            }
            (Some(_), true) if moved => Some("milestone_moved".to_string()),
            _ => None,
        };
        let kind = row_kind(
            current_task,
            Some(incoming_task),
            moved,
            conflict,
            &changed_fields,
        )
        .to_string();
        count_row(&mut changes, &kind);
        let parent_source_uid = incoming_task.parent_id.and_then(|parent| {
            incoming_task_uid_by_id.get(&parent).copied().flatten()
        });
        rows.push(RevisionRow {
            entity: "task".to_string(),
            source_uid: uid,
            current_id: current_task.map(|task| task.id),
            incoming_id: Some(incoming_task.id),
            current_name: current_task.map(|task| task.name.clone()),
            incoming_name: Some(incoming_task.name.clone()),
            wbs: Some(incoming_task.wbs.clone()),
            kind,
            changed_fields,
            dependency_effects: dependency_fx,
            milestone_effect,
            requires_decision: conflict,
            parent_source_uid,
            outline_level: Some(incoming_task.outline_level),
            is_milestone: incoming_task.is_milestone,
            start_date: Some(incoming_task.start_date),
            finish_date: Some(incoming_task.end_date),
        });
    }

    for current_task in current_tasks {
        if matched_current_task_ids.contains(&current_task.id) {
            continue;
        }
        // Local tasks without a source UID are never matched or removed by a
        // contractor revision; apply keeps them as local work.
        if current_task.meta.source.source_uid.is_none() {
            continue;
        }
        let uid = task_uid(current_task);
        let mut dependency_fx = Vec::new();
        for successor in current_tasks {
            if successor
                .dependencies
                .iter()
                .any(|dep| dep.predecessor_id == current_task.id)
            {
                dependency_fx.push(format!(
                    "removes_predecessor_for:{:?}",
                    task_uid(successor)
                ));
            }
        }
        let approved = current
            .map(|project| task_is_approved(project, current_task.id))
            .unwrap_or(false);
        if approved && !already_applied {
            pending_decisions.push(PendingDecision {
                code: "REMOVED_APPROVED_WORK".to_string(),
                subject_id: Some(current_task.id),
                entity: "task".to_string(),
                source_uid: uid,
                message: format!(
                    "Approved work '{}' ({}) is missing from the incoming revision. Choose whether to remove it or keep it.",
                    current_task.name, current_task.wbs
                ),
                choices: vec!["remove".to_string(), "keep".to_string()],
            });
        }
        let milestone_effect = if current_task.is_milestone {
            Some("deleted_milestone_evidence_not_reassigned".to_string())
        } else {
            None
        };
        let parent_source_uid = current_task.parent_id.and_then(|parent| {
            current_task_uid_by_id.get(&parent).copied().flatten()
        });
        let kind = "deleted".to_string();
        count_row(&mut changes, &kind);
        rows.push(RevisionRow {
            entity: "task".to_string(),
            source_uid: uid,
            current_id: Some(current_task.id),
            incoming_id: None,
            current_name: Some(current_task.name.clone()),
            incoming_name: None,
            wbs: Some(current_task.wbs.clone()),
            kind,
            changed_fields: Vec::new(),
            dependency_effects: dependency_fx,
            milestone_effect,
            requires_decision: approved,
            parent_source_uid,
            outline_level: Some(current_task.outline_level),
            is_milestone: current_task.is_milestone,
            start_date: Some(current_task.start_date),
            finish_date: Some(current_task.end_date),
        });
    }

    preview_other_entities(
        current,
        current_resources,
        current_assignments,
        incoming,
        allow_match,
        &dup_resource_uids,
        &dup_assignment_uids,
        &mut rows,
        &mut changes,
    );

    let blocking = blocking_issues(incoming, current, current_resources, current_assignments);
    let affected_tasks = build_affected_tasks(&rows, incoming, current_tasks);
    let source_kind = incoming
        .project
        .settings
        .source_kind
        .clone()
        .unwrap_or_else(|| "unknown".to_string());
    let output_filename =
        crate::export_download_filename::export_download_filename(&incoming.project.name, "xml");
    let schedule_precision = schedule_precision(incoming);
    let internal_save_status = if already_applied {
        "already_applied"
    } else {
        "preview_only_not_saved"
    }
    .to_string();
    let approval_token = preview_approval_token(
        current,
        incoming,
        &rows,
        &pending_decisions,
        &blocking,
    );
    let can_apply_without_decisions =
        pending_decisions.is_empty() && blocking.is_empty() && unresolved_references.is_empty();
    let project_start_date = Some(incoming.project.start_date);
    let project_finish_date = incoming
        .project
        .end_date
        .or_else(|| incoming.tasks.iter().map(|task| task.end_date).max());
    let project_start_datetime = incoming
        .project
        .settings
        .project_start_datetime
        .or_else(|| incoming.tasks.iter().filter_map(|task| task.meta.start_datetime).min());
    let project_finish_datetime = incoming
        .project
        .settings
        .project_finish_datetime
        .or_else(|| incoming.tasks.iter().filter_map(|task| task.meta.end_datetime).max());
    ImportPreview {
        target_project_id: current.map(|project| project.id),
        base_revision: current.map(|project| project.revision),
        source_plan_id: incoming.project.settings.source_plan_id.clone(),
        source_plan_uid: incoming.project.settings.source_plan_uid,
        source_kind,
        output_filename,
        schedule_precision,
        internal_save_status,
        approval_token,
        affected_tasks,
        blocking_issues: blocking,
        project_name: incoming.project.name.clone(),
        project_start_date,
        project_finish_date,
        project_start_datetime,
        project_finish_datetime,
        task_count: incoming.tasks.len(),
        resource_count: incoming.resources.len(),
        assignment_count: incoming.assignments.len(),
        calendar_count: incoming.project.settings.calendars.len(),
        lineage_status,
        lineage_verified,
        already_applied,
        rows,
        pending_decisions,
        duplicate_uids,
        unresolved_references,
        warnings,
        changes,
        can_apply_without_decisions,
    }
}

fn schedule_precision(incoming: &ImportResult) -> String {
    let has_time = |value: Option<chrono::NaiveDateTime>| {
        value
            .map(|timestamp| timestamp.num_seconds_from_midnight() != 0)
            .unwrap_or(false)
    };
    if has_time(incoming.project.settings.project_start_datetime)
        || has_time(incoming.project.settings.project_finish_datetime)
        || incoming.tasks.iter().any(|task| {
            has_time(task.meta.start_datetime) || has_time(task.meta.end_datetime)
        })
    {
        "minute".to_string()
    } else {
        "date".to_string()
    }
}
