//! #4291 — explicit, idempotent publication of an approved planning draft.
//! Rechecks revision, availability snapshot, permissions, dependency validity
//! and capacity before one persistence call; downstream actions are recorded
//! separately so a retry never recreates the project.

use std::collections::HashMap;

use chrono::{NaiveDate, Utc};
use uuid::Uuid;

use crate::project::{
    DependencyType, ImportResult, ImportStats, Project, ProjectService, ProjectStatus, ProjectTask,
    Resource, ResourceAssignment, ResourceType, TaskDependency, TaskPriority, TaskStatus, TaskType,
};

use super::scheduler::round2_f64;
use super::types::*;
use super::wbs::stable_uuid;

#[derive(Debug, Clone)]
pub enum PublishError {
    Forbidden,
    NotFound(String),
    Conflict(Vec<String>),
}

fn deterministic_id(seed: &str, key: &str) -> Uuid {
    stable_uuid(seed, key)
}

pub async fn commit(
    service: &ProjectService,
    draft: &PlanningDraft,
    request: &PublishPlanningRequest,
    is_viewer: bool,
) -> Result<PublishReceipt, PublishError> {
    if is_viewer {
        return Err(PublishError::Forbidden);
    }
    if draft.status == DraftStatus::Cancelled {
        return Err(PublishError::Conflict(vec!["draft_cancelled".to_string()]));
    }
    if let Some(revision) = request.revision {
        if revision != draft.revision {
            return Err(PublishError::Conflict(vec![format!(
                "revision_changed: draft is at revision {}, approval requested revision {}",
                draft.revision, revision
            )]));
        }
    }
    let mut conflicts: Vec<String> = Vec::new();
    if let Some(roster) = &draft.roster {
        if roster.stale {
            conflicts.push("stale_roster: roster snapshot is stale; refresh before approval".to_string());
        }
    }
    if let Some(requested_snapshot) = &request.availability_snapshot_id {
        if draft.availability_snapshot_id.as_deref() != Some(requested_snapshot.as_str()) {
            conflicts.push(format!(
                "availability_snapshot_changed: approved '{}', current '{}'",
                requested_snapshot,
                draft.availability_snapshot_id.as_deref().unwrap_or("none")
            ));
        }
    }
    if !draft.validation.errors.is_empty() {
        for error in &draft.validation.errors {
            conflicts.push(format!(
                "{}: {} ({})",
                error.code,
                error.message,
                error
                    .task_id
                    .map(|id| id.to_string())
                    .unwrap_or_else(|| "draft".to_string())
            ));
        }
    }
    let schedule = draft.schedule.as_ref().ok_or_else(|| {
        PublishError::Conflict(vec!["missing_schedule: recalculate before approval".to_string()])
    })?;
    if !schedule.cycles.is_empty() {
        conflicts.push(format!(
            "dependency_cycle: {} task(s) in cycle",
            schedule.cycles.len()
        ));
    }
    if let Some(roster) = &draft.roster {
        if draft.allocations.revision != draft.revision
            && draft.allocations.reason == "allocated"
        {
            conflicts.push(format!(
                "capacity_changed: allocation revision {} does not match draft revision {}",
                draft.allocations.revision, draft.revision
            ));
        }
        if draft.allocations.eligible_headcount > roster.members.len() as u32 {
            conflicts.push("roster_changed: eligible headcount exceeds snapshot".to_string());
        }
    }
    let active_project_id = request.active_project_id.or(draft.active_project_id);
    let existing_project = match active_project_id {
        Some(id) => {
            let project = service.get_project(id).await.ok_or_else(|| {
                PublishError::NotFound("Active project not found".to_string())
            })?;
            if let Some(expected_source) = request.source_revision {
                let current_source = project.updated_at.timestamp_millis();
                if expected_source != current_source {
                    conflicts.push(format!(
                        "source_revision_changed: approved {}, current {}",
                        expected_source, current_source
                    ));
                }
            }
            Some(project)
        }
        None => None,
    };
    let known_milestone_ids: HashMap<Uuid, &PlanningTask> =
        draft.tasks.iter().map(|t| (t.id, t)).collect();
    for selection in &request.selected_goal_milestones {
        match known_milestone_ids.get(&selection.milestone_id) {
            Some(task) if task.kind == PlanningTaskKind::Milestone || task.is_approval_gate => {}
            Some(_) => conflicts.push(format!(
                "goals_link_not_milestone: {} is not a milestone",
                selection.milestone_id
            )),
            None => conflicts.push(format!(
                "goals_link_missing_milestone: {} is not in this draft",
                selection.milestone_id
            )),
        }
    }
    if !conflicts.is_empty() {
        return Err(PublishError::Conflict(conflicts));
    }

    let now = Utc::now();
    let seed = draft.id.to_string();
    let project_id = existing_project
        .as_ref()
        .map(|p| p.id)
        .unwrap_or_else(|| deterministic_id(&seed, "published-project"));
    let task_id_map: HashMap<Uuid, Uuid> = draft
        .tasks
        .iter()
        .map(|t| (t.id, deterministic_id(&seed, &format!("task:{}", t.id))))
        .collect();
    let used_member_ids: Vec<Uuid> = {
        let mut set = std::collections::BTreeSet::new();
        for assignment in &draft.allocations.assignments {
            set.insert(assignment.resource_id);
        }
        for task in &draft.tasks {
            if let Some(owner) = task.owner_id {
                set.insert(owner);
            }
        }
        set.into_iter().collect()
    };
    let roster_members: HashMap<Uuid, &RosterMember> = draft
        .roster
        .as_ref()
        .map(|r| r.members.iter().map(|m| (m.id, m)).collect())
        .unwrap_or_default();
    let resource_id_map: HashMap<Uuid, Uuid> = used_member_ids
        .iter()
        .map(|id| (*id, deterministic_id(&seed, &format!("resource:{id}"))))
        .collect();

    let project = Project {
        id: project_id,
        organization_id: draft.organization_id,
        name: draft.name.clone(),
        description: Some(draft.brief.clone()),
        start_date: schedule.project_start,
        end_date: Some(schedule.project_finish),
        status: existing_project
            .as_ref()
            .map(|p| p.status)
            .unwrap_or(ProjectStatus::Planning),
        owner_id: draft.owner_id,
        created_at: existing_project.as_ref().map(|p| p.created_at).unwrap_or(now),
        updated_at: now,
        settings: draft.calendar.clone(),
        status_date: existing_project.as_ref().and_then(|p| p.status_date),
        baselines: existing_project
            .as_ref()
            .map(|p| p.baselines.clone())
            .unwrap_or_default(),
    };

    let mut resources: Vec<Resource> = Vec::new();
    for member_id in &used_member_ids {
        let Some(member) = roster_members.get(member_id).copied() else {
            continue;
        };
        if let Some(resource_id) = resource_id_map.get(member_id).copied() {
            resources.push(Resource {
                id: resource_id,
                project_id,
                user_id: None,
                name: member.name.clone(),
                resource_type: ResourceType::Work,
                email: None,
                max_units: member.capacity_percent,
                standard_rate: member.cost_rate,
                overtime_rate: None,
                cost_per_use: None,
                calendar_id: None,
                created_at: now,
            });
        }
    }

    let entry_by_task: HashMap<Uuid, &TaskScheduleEntry> =
        schedule.tasks.iter().map(|e| (e.task_id, e)).collect();
    let assignment_resource_ids: HashMap<Uuid, Vec<Uuid>> = {
        let mut map: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
        for assignment in &draft.allocations.assignments {
            if let (Some(resource_id), Some(task_id)) = (
                resource_id_map.get(&assignment.resource_id),
                task_id_map.get(&assignment.task_id),
            ) {
                map.entry(*task_id).or_default().push(*resource_id);
            }
        }
        map
    };
    let mut tasks: Vec<ProjectTask> = Vec::new();
    let mut task_ids: Vec<Uuid> = Vec::new();
    for task in &draft.tasks {
        let Some(mapped_id) = task_id_map.get(&task.id).copied() else {
            continue;
        };
        let entry = entry_by_task.get(&task.id).copied();
        let start_date = entry
            .map(|e| e.early_start)
            .or(task.start_constraint)
            .unwrap_or(schedule.project_start);
        let end_date = entry.map(|e| e.early_finish).unwrap_or(start_date);
        let (task_type, is_milestone, is_summary) = match task.kind {
            PlanningTaskKind::Work => (TaskType::Task, false, false),
            PlanningTaskKind::Milestone => (TaskType::Milestone, true, false),
            PlanningTaskKind::Summary => (TaskType::Summary, false, true),
        };
        let mut assigned_to = assignment_resource_ids.get(&mapped_id).cloned().unwrap_or_default();
        if let Some(owner) = task.owner_id {
            if let Some(resource_id) = resource_id_map.get(&owner) {
                if !assigned_to.contains(resource_id) {
                    assigned_to.push(*resource_id);
                }
            }
        }
        let dependencies: Vec<TaskDependency> = task
            .dependencies
            .iter()
            .filter_map(|dep| {
                let pred = task_id_map.get(&dep.predecessor_id).copied()?;
                Some(TaskDependency {
                    predecessor_id: pred,
                    dependency_type: dep.dependency_type,
                    lag_days: dep.lag_days,
                    lag_working_ticks: None,
                })
            })
            .collect();
        let percent = task.percent_complete.min(100);
        let status = if percent == 0 {
            TaskStatus::NotStarted
        } else if percent >= 100 {
            TaskStatus::Completed
        } else {
            TaskStatus::InProgress
        };
        let notes = format!(
            "source_uid={}; deliverable={}; acceptance={}; illustrative_gate={}",
            task.source_uid.clone().unwrap_or_default(),
            task.deliverable.clone().unwrap_or_default(),
            task.acceptance_criteria.join(" | "),
            task.illustrative_gate
        );
        tasks.push(ProjectTask {
            id: mapped_id,
            project_id,
            parent_id: task.parent_id.and_then(|p| task_id_map.get(&p).copied()),
            name: task.name.clone(),
            description: task.description.clone(),
            task_type,
            start_date,
            end_date,
            duration_days: entry.map(|e| e.duration_days).unwrap_or_else(|| task.duration_days.unwrap_or(0)),
            duration_working_minutes: None,
            percent_complete: percent,
            status,
            priority: TaskPriority::Normal,
            assigned_to,
            dependencies,
            estimated_hours: entry.map(|e| e.work_hours).filter(|h| *h > 0.0),
            actual_hours: None,
            cost: None,
            notes: Some(notes),
            wbs: task.wbs.clone(),
            outline_level: task.outline_level,
            is_milestone,
            is_summary,
            is_critical: entry.map(|e| e.is_critical).unwrap_or(false),
            created_at: now,
            updated_at: now,
            actual_start: task.actual_start,
            actual_finish: task.actual_finish,
            remaining_duration_days: None,
            remaining_work_hours: None,
            physical_percent_complete: None,
            percent_work_complete: None,
            actual_work: Vec::new(),
            fixed_cost: None,
            is_manual: Some(task.locked || task.manual),
        });
        task_ids.push(mapped_id);
    }

    let mut assignments: Vec<ResourceAssignment> = Vec::new();
    let mut assignment_ids: Vec<Uuid> = Vec::new();
    for assignment in &draft.allocations.assignments {
        let (Some(task_id), Some(resource_id)) = (
            task_id_map.get(&assignment.task_id).copied(),
            resource_id_map.get(&assignment.resource_id).copied(),
        ) else {
            continue;
        };
        let entry = entry_by_task.get(&assignment.task_id).copied();
        let start_date = assignment
            .intervals
            .iter()
            .map(|i| i.start)
            .min()
            .or_else(|| entry.map(|e| e.early_start))
            .unwrap_or(schedule.project_start);
        let end_date = assignment
            .intervals
            .iter()
            .map(|i| i.end)
            .max()
            .or_else(|| entry.map(|e| e.early_finish))
            .unwrap_or(start_date);
        let rate = roster_members
            .get(&assignment.resource_id)
            .and_then(|m| m.cost_rate)
            .unwrap_or(0.0);
        let id = deterministic_id(
            &seed,
            &format!("assignment:{}:{}", assignment.task_id, assignment.resource_id),
        );
        assignment_ids.push(id);
        assignments.push(ResourceAssignment {
            id,
            task_id,
            resource_id,
            units: assignment.units,
            work_hours: assignment.hours,
            start_date,
            end_date,
            cost: round2_f64(f64::from(assignment.hours) * rate),
        });
    }

    if let Some(existing) = &existing_project {
        for old_task in service.get_tasks_for_project(existing.id).await {
            service.delete_task(old_task.id).await;
        }
        for old_resource in service.get_resources_for_project(existing.id).await {
            service.delete_resource(old_resource.id).await;
        }
    }
    let project_start_date = project.start_date;
    let dependencies_imported = tasks.iter().map(|t| t.dependencies.len() as u32).sum();
    let result = ImportResult {
        project: project.clone(),
        tasks,
        resources,
        assignments,
        warnings: Vec::new(),
        errors: Vec::new(),
        stats: ImportStats {
            tasks_imported: task_ids.len() as u32,
            tasks_skipped: 0,
            dependencies_imported,
            resources_imported: resource_id_map.len() as u32,
            assignments_imported: assignment_ids.len() as u32,
            custom_fields_imported: 0,
            import_duration_ms: 0,
        },
    };
    service.import_data(result).await;

    let mut goals_links = Vec::new();
    let mut downstream = Vec::new();
    for selection in &request.selected_goal_milestones {
        if let Some(task) = known_milestone_ids.get(&selection.milestone_id).copied() {
            let projected = entry_by_task
                .get(&task.id)
                .map(|e| e.early_finish)
                .or(task.start_constraint)
                .unwrap_or(project_start_date);
            goals_links.push(PublishedGoalLink {
                milestone_id: selection.milestone_id,
                goal_id: selection.goal_id,
                projection_date: projected,
                status: "queued".to_string(),
            });
            downstream.push(DownstreamAction {
                kind: "goals_link".to_string(),
                target: format!("gb://goal/{}", selection.goal_id),
                status: "queued".to_string(),
                attempts: 0,
                message: Some(format!(
                    "milestone {} projected for {}; no gate accepted and no KPI changed",
                    selection.milestone_id, projected
                )),
            });
        }
    }
    for recipient in &request.notify_recipients {
        let status = if request.confirm_external_communication {
            "queued".to_string()
        } else {
            "preview_only".to_string()
        };
        downstream.push(DownstreamAction {
            kind: "notification".to_string(),
            target: recipient
                .email
                .clone()
                .unwrap_or_else(|| recipient.name.clone()),
            status,
            attempts: 0,
            message: Some(recipient.message.clone()),
        });
    }

    let idempotency_key = request
        .idempotency_key
        .clone()
        .unwrap_or_else(|| format!("{}:{}", draft.id, draft.revision));
    Ok(PublishReceipt {
        idempotency_key,
        draft_id: draft.id,
        draft_revision: draft.revision,
        project_id,
        task_ids,
        assignment_ids,
        resource_ids: resources_ids(&resource_id_map),
        revision_id: format!("{}:{}", draft.id, draft.revision),
        committed_at: now,
        reconciliation_state: "committed".to_string(),
        downstream,
        goals_links,
    })
}

fn resources_ids(map: &HashMap<Uuid, Uuid>) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = map.values().copied().collect();
    ids.sort();
    ids
}

pub fn goal_selection_for(task_id: Uuid, task: &PlanningTask) -> Option<GoalLinkSelection> {
    let goal_id = task.goal_id?;
    let _ = task_id;
    Some(GoalLinkSelection {
        milestone_id: task.id,
        goal_id,
    })
}

pub fn dependency_type_or_default(value: Option<DependencyType>) -> DependencyType {
    value.unwrap_or(DependencyType::FinishToStart)
}

pub fn date_or_start(value: Option<NaiveDate>, fallback: NaiveDate) -> NaiveDate {
    value.unwrap_or(fallback)
}
