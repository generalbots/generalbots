//! #4291 — read-only approval preview: exactly which project, people, dates,
//! Goals links and optional notifications a publish action would affect, plus
//! the conflict rows that require review before approval.

use std::collections::HashMap;

use serde_json::{json, Value};
use uuid::Uuid;

use crate::project::ProjectService;

use super::publish::{collect_publish_conflicts, planned_project_id, PublishAuthority, PublishError};
use super::types::*;

fn projected_date(draft: &PlanningDraft, task_id: Uuid) -> Option<chrono::NaiveDate> {
    let schedule = draft.schedule.as_ref()?;
    schedule
        .tasks
        .iter()
        .find(|entry| entry.task_id == task_id)
        .map(|entry| entry.early_finish)
}

pub async fn preview_publish(
    service: &ProjectService,
    draft: &PlanningDraft,
    request: &PublishPlanningRequest,
    authority: PublishAuthority,
) -> Result<Value, PublishError> {
    let (existing_project, mut conflicts) = collect_publish_conflicts(service, draft, request).await?;
    if request.confirm_external_communication && !authority.can_send_external {
        conflicts.push(
            "external_communication_forbidden: separate authorization is required to send notifications"
                .to_string(),
        );
    }
    let schedule = draft.schedule.as_ref();
    let task_by_id: HashMap<Uuid, &PlanningTask> =
        draft.tasks.iter().map(|task| (task.id, task)).collect();
    let member_by_id: HashMap<Uuid, &RosterMember> = draft
        .roster
        .as_ref()
        .map(|roster| roster.members.iter().map(|member| (member.id, member)).collect())
        .unwrap_or_default();
    let people: Vec<Value> = draft
        .allocations
        .assignments
        .iter()
        .filter_map(|assignment| {
            let member = member_by_id.get(&assignment.resource_id).copied()?;
            let task_name = task_by_id
                .get(&assignment.task_id)
                .map(|task| task.name.clone())
                .unwrap_or_else(|| assignment.task_id.to_string());
            Some(json!({
                "resource_id": assignment.resource_id,
                "name": member.name,
                "role": member.role,
                "task_id": assignment.task_id,
                "task_name": task_name,
                "hours": assignment.hours,
                "units": assignment.units,
                "pinned": assignment.locked,
                "intervals": assignment.intervals,
            }))
        })
        .collect();
    let unfilled: Vec<Value> = draft
        .allocations
        .unfilled
        .iter()
        .map(|item| {
            let task_name = task_by_id
                .get(&item.task_id)
                .map(|task| task.name.clone())
                .unwrap_or_else(|| item.task_id.to_string());
            json!({
                "task_id": item.task_id,
                "task_name": task_name,
                "role_or_skill": item.role_or_skill,
                "hours": item.hours,
                "reason": item.reason,
            })
        })
        .collect();
    let milestones: Vec<Value> = draft
        .tasks
        .iter()
        .filter(|task| task.kind == PlanningTaskKind::Milestone || task.is_approval_gate)
        .map(|task| {
            let date = projected_date(draft, task.id)
                .or(task.start_constraint)
                .map(|value| value.to_string());
            json!({
                "id": task.id,
                "name": task.name,
                "wbs": task.wbs,
                "date": date,
                "is_approval_gate": task.is_approval_gate,
                "illustrative_gate": task.illustrative_gate,
                "goal_id": task.goal_id,
            })
        })
        .collect();
    let critical_path: Vec<Value> = draft
        .tasks
        .iter()
        .filter(|task| {
            schedule
                .map(|value| {
                    value
                        .tasks
                        .iter()
                        .any(|entry| entry.task_id == task.id && entry.is_critical)
                })
                .unwrap_or(false)
        })
        .map(|task| json!({ "id": task.id, "name": task.name, "wbs": task.wbs }))
        .collect();
    let goals_links: Vec<Value> = request
        .selected_goal_milestones
        .iter()
        .filter_map(|selection| {
            let task = task_by_id.get(&selection.milestone_id).copied()?;
            let date = projected_date(draft, task.id)
                .or(task.start_constraint)
                .map(|value| value.to_string());
            Some(json!({
                "milestone_id": selection.milestone_id,
                "milestone_name": task.name,
                "goal_id": selection.goal_id,
                "projection_date": date,
                "status": "preview",
                "gate_accepted": false,
                "kpi_changed": false,
                "approved_target_replaced": false,
            }))
        })
        .collect();
    let notifications: Vec<Value> = request
        .notify_recipients
        .iter()
        .map(|recipient| {
            let status = if request.confirm_external_communication
                && authority.can_send_external
            {
                "queued"
            } else {
                "preview_only"
            };
            json!({
                "name": recipient.name,
                "email": recipient.email,
                "message": recipient.message,
                "status": status,
            })
        })
        .collect();
    let project_name = existing_project
        .as_ref()
        .map(|project| project.name.clone())
        .unwrap_or_else(|| draft.name.clone());
    Ok(json!({
        "draft_id": draft.id,
        "revision": draft.revision,
        "status": draft.status,
        "project": {
            "id": planned_project_id(draft),
            "name": project_name,
            "existing": existing_project.is_some(),
            "organization_id": draft.organization_id,
            "active_project_id": draft.active_project_id,
        },
        "scope": {
            "brief": &draft.brief,
            "name": &draft.name,
            "domain": &draft.inputs.domain,
            "language": &draft.inputs.language,
            "assumptions": &draft.assumptions,
            "inputs": &draft.inputs,
        },
        "people": people,
        "unfilled": unfilled,
        "dates": {
            "project_start": schedule.map(|value| value.project_start.to_string()),
            "project_finish": schedule.map(|value| value.project_finish.to_string()),
            "target_finish": schedule.and_then(|value| value.target_finish).map(|value| value.to_string()),
            "shortfall_working_days": schedule.map(|value| value.shortfall_working_days).unwrap_or(0),
            "meets_target": schedule.map(|value| value.meets_target).unwrap_or(false),
            "milestones": milestones,
            "critical_path": critical_path,
        },
        "goals_links": goals_links,
        "notifications": notifications,
        "availability_snapshot_id": &draft.availability_snapshot_id,
        "source_revision": request.source_revision.or(draft.source_revision),
        "conflicts": conflicts,
        "export_capabilities": &draft.export_capabilities,
        "cost": schedule.map(|value| value.cost.clone()),
        "effort_by_discipline": schedule.map(|value| value.effort_by_discipline.clone()).unwrap_or_default(),
    }))
}
