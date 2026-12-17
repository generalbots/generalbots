//! #4291 — build and durably persist the approved planning draft graph.
//! One staged import writes project, tasks, links, resources and assignments;
//! source UIDs stay on the published rows and downstream actions are returned
//! only after storage succeeds.

use std::collections::HashMap;

use chrono::Utc;
use uuid::Uuid;

use crate::project::import::{ImportResult, ImportStats};
use crate::project::{
    Project, ProjectService, ProjectStatus, ProjectTask, Resource,
    ResourceAssignment, ResourceMeta, ResourceType, SourceIdentity, TaskDependency, TaskMeta,
    TaskPriority, TaskStatus, TaskType, RESOURCE_UNITS_PERCENT_VERSION,
};

use super::publish::{deterministic_id, planned_project_id, PublishAuthority, PublishError};
use super::scheduler::round2_f64;
use super::types::*;

pub(super) async fn persist_publish(
    service: &ProjectService,
    draft: &PlanningDraft,
    request: &PublishPlanningRequest,
    authority: PublishAuthority,
    existing_project: Option<Project>,
) -> Result<PublishReceipt, PublishError> {
    let schedule = draft.schedule.as_ref().ok_or_else(|| {
        PublishError::Conflict(vec!["missing_schedule: recalculate before approval".to_string()])
    })?;
    let now = Utc::now();
    let seed = draft.id.to_string();
    let operation_key = format!("{}:{}", draft.id, draft.revision);
    let project_id = planned_project_id(draft);
    let task_id_map: HashMap<Uuid, Uuid> = draft
        .tasks
        .iter()
        .map(|task| (task.id, deterministic_id(&seed, &format!("task:{}", task.id))))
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
        .map(|roster| roster.members.iter().map(|member| (member.id, member)).collect())
        .unwrap_or_default();
    let resource_id_map: HashMap<Uuid, Uuid> = used_member_ids
        .iter()
        .map(|id| (*id, deterministic_id(&seed, &format!("resource:{id}"))))
        .collect();
    let mut settings = draft.calendar.clone();
    settings.import_key = Some(operation_key);
    settings.resource_units_version = RESOURCE_UNITS_PERCENT_VERSION;
    let project = Project {
        id: project_id,
        organization_id: draft.organization_id,
        name: draft.name.clone(),
        description: Some(draft.brief.clone()),
        start_date: schedule.project_start,
        end_date: Some(schedule.project_finish),
        status: existing_project
            .as_ref()
            .map(|project| project.status)
            .unwrap_or(ProjectStatus::Planning),
        owner_id: draft.owner_id,
        created_at: existing_project
            .as_ref()
            .map(|project| project.created_at)
            .unwrap_or(now),
        updated_at: now,
        settings,
        status_date: existing_project.as_ref().and_then(|project| project.status_date),
        revision: 0,
        baselines: existing_project
            .as_ref()
            .map(|project| project.baselines.clone())
            .unwrap_or_default(),
        reporting_publications: existing_project
            .as_ref()
            .map(|project| project.reporting_publications.clone())
            .unwrap_or_default(),
        revision_rollbacks: existing_project
            .as_ref()
            .map(|project| project.revision_rollbacks.clone())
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
                meta: ResourceMeta {
                    source: SourceIdentity {
                        source_plan_id: Some(draft.id.to_string()),
                        source_uid: None,
                        sibling_order: None,
                    },
                    units_version: Some(RESOURCE_UNITS_PERCENT_VERSION),
                    calendar_uid: None,
                },
            });
        }
    }
    let entry_by_task: HashMap<Uuid, &TaskScheduleEntry> =
        schedule.tasks.iter().map(|entry| (entry.task_id, entry)).collect();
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
            .map(|entry| entry.early_start)
            .or(task.start_constraint)
            .unwrap_or(schedule.project_start);
        let end_date = entry.map(|entry| entry.early_finish).unwrap_or(start_date);
        let (task_type, is_milestone, is_summary) = match task.kind {
            PlanningTaskKind::Work => (TaskType::Task, false, false),
            PlanningTaskKind::Milestone => (TaskType::Milestone, true, false),
            PlanningTaskKind::Summary => (TaskType::Summary, false, true),
        };
        let mut assigned_to = assignment_resource_ids
            .get(&mapped_id)
            .cloned()
            .unwrap_or_default();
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
            .filter_map(|dependency| {
                let predecessor_id = task_id_map.get(&dependency.predecessor_id).copied()?;
                Some(TaskDependency {
                    predecessor_id,
                    dependency_type: dependency.dependency_type,
                    lag_days: dependency.lag_days,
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
            parent_id: task.parent_id.and_then(|parent| task_id_map.get(&parent).copied()),
            name: task.name.clone(),
            description: task.description.clone(),
            task_type,
            start_date,
            end_date,
            duration_days: entry
                .map(|entry| entry.duration_days)
                .unwrap_or_else(|| task.duration_days.unwrap_or(0)),
            duration_working_minutes: None,
            percent_complete: percent,
            status,
            priority: TaskPriority::Normal,
            assigned_to,
            dependencies,
            estimated_hours: entry.map(|entry| entry.work_hours).filter(|hours| *hours > 0.0),
            actual_hours: None,
            cost: None,
            notes: Some(notes),
            wbs: task.wbs.clone(),
            outline_level: task.outline_level,
            is_milestone,
            is_summary,
            is_critical: entry.map(|entry| entry.is_critical).unwrap_or(false),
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
            meta: TaskMeta {
                source: SourceIdentity {
                    source_plan_id: Some(draft.id.to_string()),
                    source_uid: task
                        .source_uid
                        .as_deref()
                        .and_then(|value| value.parse::<i64>().ok()),
                    sibling_order: Some(task.sibling_order),
                },
                task_mode: if task.locked || task.manual {
                    Some(crate::project::TaskMode::Manual)
                } else {
                    Some(crate::project::TaskMode::Auto)
                },
                ..TaskMeta::default()
            },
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
            .map(|interval| interval.start)
            .min()
            .or_else(|| entry.map(|entry| entry.early_start))
            .unwrap_or(schedule.project_start);
        let end_date = assignment
            .intervals
            .iter()
            .map(|interval| interval.end)
            .max()
            .or_else(|| entry.map(|entry| entry.early_finish))
            .unwrap_or(start_date);
        let rate = roster_members
            .get(&assignment.resource_id)
            .and_then(|member| member.cost_rate)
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
            meta: crate::project::AssignmentMeta {
                source: SourceIdentity {
                    source_plan_id: Some(draft.id.to_string()),
                    source_uid: None,
                    sibling_order: None,
                },
                units_version: Some(RESOURCE_UNITS_PERCENT_VERSION),
                units_present: Some(true),
                work_present: Some(assignment.hours.is_finite() && assignment.hours > 0.0),
                start_datetime: None,
                end_datetime: None,
            },
        });
    }
    let dependencies_imported = tasks.iter().map(|task| task.dependencies.len() as u32).sum();
    let resource_ids: Vec<_> = resources.iter().map(|resource| resource.id).collect();
    let result = ImportResult {
        project,
        tasks,
        resources,
        assignments,
        warnings: Vec::new(),
        errors: Vec::new(),
        stats: ImportStats {
            tasks_imported: task_ids.len() as u32,
            tasks_skipped: 0,
            dependencies_imported,
            resources_imported: resource_ids.len() as u32,
            assignments_imported: assignment_ids.len() as u32,
            custom_fields_imported: 0,
            import_duration_ms: 0,
        },
    };
    let stored = service
        .import_data_durable_checked(
            result,
            existing_project.as_ref().map(|project| project.revision),
        )
        .await
        .map_err(PublishError::Storage)?;
    let project_start_date = stored.project.start_date;
    let mut goals_links = Vec::new();
    let mut downstream = Vec::new();
    for selection in &request.selected_goal_milestones {
        if let Some(task) = draft.tasks.iter().find(|task| task.id == selection.milestone_id) {
            let projected = entry_by_task
                .get(&task.id)
                .map(|entry| entry.early_finish)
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
                    "milestone {} projected for {}; no gate accepted, KPI changed or approved target replaced",
                    selection.milestone_id, projected
                )),
            });
        }
    }
    for recipient in &request.notify_recipients {
        let status = if request.confirm_external_communication && authority.can_send_external {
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
        project_id: stored.project.id,
        task_ids,
        assignment_ids,
        resource_ids,
        revision_id: format!("{}:{}", draft.id, draft.revision),
        committed_at: now,
        reconciliation_state: "committed".to_string(),
        downstream,
        goals_links,
    })
}
