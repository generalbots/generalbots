//! #4291 — approval preflight for planning publication. All revision,
//! project, availability, roster, dependency, capacity and Goals-link binding
//! checks live here so commit and read-only preview enforce the same rules.

use std::collections::HashMap;

use uuid::Uuid;

use crate::project::{Project, ProjectService, ProjectStoreError};

use super::review::availability_snapshot_id;
use super::types::*;
use super::wbs::{stable_uuid, validate_wbs};

#[derive(Debug, Clone)]
pub enum PublishError {
    Forbidden,
    NotFound(String),
    Conflict(Vec<String>),
    Storage(ProjectStoreError),
}

#[derive(Debug, Clone, Copy)]
pub struct PublishAuthority {
    pub can_write: bool,
    pub can_send_external: bool,
}

impl PublishAuthority {
    pub fn legacy(is_viewer: bool, confirm_external: bool) -> Self {
        Self {
            can_write: !is_viewer,
            can_send_external: confirm_external,
        }
    }
}

pub(super) fn deterministic_id(seed: &str, key: &str) -> Uuid {
    stable_uuid(seed, key)
}

pub fn planned_project_id(draft: &PlanningDraft) -> Uuid {
    draft
        .active_project_id
        .unwrap_or_else(|| deterministic_id(&draft.id.to_string(), "published-project"))
}

pub async fn collect_publish_conflicts(
    service: &ProjectService,
    draft: &PlanningDraft,
    request: &PublishPlanningRequest,
) -> Result<(Option<Project>, Vec<String>), PublishError> {
    let mut conflicts: Vec<String> = Vec::new();
    match draft.status {
        DraftStatus::Cancelled => conflicts.push("draft_cancelled: this draft was cancelled".to_string()),
        DraftStatus::Published => conflicts.push("already_published: this draft revision is already committed".to_string()),
        DraftStatus::Draft => {}
    }
    if let Some(revision) = request.revision {
        if revision != draft.revision {
            conflicts.push(format!(
                "revision_changed: draft is at revision {}, approval requested revision {revision}",
                draft.revision
            ));
        }
    }
    if let Some(roster) = &draft.roster {
        if roster.stale {
            conflicts.push("stale_roster: roster snapshot is stale; refresh before approval".to_string());
        }
    }
    let current_snapshot = availability_snapshot_id(draft);
    if let Some(stored) = &draft.availability_snapshot_id {
        if stored != &current_snapshot {
            conflicts.push(format!(
                "availability_snapshot_stale: approved '{stored}', current '{current_snapshot}'"
            ));
        }
    }
    if let Some(requested) = &request.availability_snapshot_id {
        if requested != &current_snapshot {
            conflicts.push(format!(
                "availability_snapshot_changed: approved '{requested}', current '{current_snapshot}'"
            ));
        }
    }
    let validation = validate_wbs(&draft.tasks);
    for error in &validation.errors {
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
    let Some(schedule) = draft.schedule.as_ref() else {
        conflicts.push("missing_schedule: recalculate before approval".to_string());
        let existing = load_existing_project(service, draft, request).await?;
        return Ok((existing, conflicts));
    };
    if !schedule.cycles.is_empty() {
        conflicts.push(format!(
            "dependency_cycle: {} task(s) in cycle",
            schedule.cycles.len()
        ));
    }
    // #4291 — the scheduler emits one TaskScheduleEntry per draft task,
    // including summary roll-ups. Comparing against only non-summary tasks
    // made every generated plan with a summary task look stale (10 scheduled
    // vs 7 leaf tasks) and blocked approval/publication with 409.
    let expected_scheduled = draft.tasks.len();
    if schedule.tasks.len() != expected_scheduled {
        conflicts.push(format!(
            "schedule_stale: schedule has {} task(s), draft has {expected_scheduled}",
            schedule.tasks.len()
        ));
    }
    if draft.allocations.revision != draft.revision {
        conflicts.push(format!(
            "capacity_changed: allocation revision {} does not match draft revision {}",
            draft.allocations.revision, draft.revision
        ));
    }
    if let Some(roster) = &draft.roster {
        let members: HashMap<Uuid, &RosterMember> =
            roster.members.iter().map(|member| (member.id, member)).collect();
        let eligible = roster
            .members
            .iter()
            .filter(|member| !member.excluded)
            .count() as u32;
        if draft.allocations.eligible_headcount > eligible {
            conflicts.push(format!(
                "roster_changed: eligible headcount {} exceeds snapshot {eligible}",
                draft.allocations.eligible_headcount
            ));
        }
        for assignment in &draft.allocations.assignments {
            match members.get(&assignment.resource_id) {
                Some(member) if !member.excluded => {}
                Some(member) => conflicts.push(format!(
                    "roster_changed: assignment {} uses excluded resource {} ({})",
                    assignment.id, assignment.resource_id, member.name
                )),
                None => conflicts.push(format!(
                    "roster_changed: assignment {} references resource {} outside the selected roster",
                    assignment.id, assignment.resource_id
                )),
            }
        }
    }
    let existing_project = load_existing_project(service, draft, request).await?;
    if let (Some(requested), Some(draft_project)) =
        (request.active_project_id, draft.active_project_id)
    {
        if requested != draft_project {
            conflicts.push(format!(
                "active_project_changed: draft is bound to {draft_project}, approval requested {requested}"
            ));
        }
    } else if request.active_project_id.is_some() && draft.active_project_id.is_none() {
        conflicts.push("active_project_changed: draft was prepared for a new project".to_string());
    }
    if let Some(project) = &existing_project {
        let expected_source = request.source_revision.or(draft.source_revision);
        let current_source = i64::try_from(project.revision).unwrap_or(i64::MAX);
        match expected_source {
            Some(expected) if expected != current_source => conflicts.push(format!(
                "source_revision_changed: approved {expected}, current {current_source} (project {})",
                project.id
            )),
            None => conflicts.push(format!(
                "source_revision_missing: project {} changed-state must be bound before approval",
                project.id
            )),
            Some(_) => {}
        }
    } else if request.source_revision.is_some() || draft.source_revision.is_some() {
        conflicts.push(
            "active_project_changed: source revision supplied but no active project is bound"
                .to_string(),
        );
    }
    let known: HashMap<Uuid, &PlanningTask> =
        draft.tasks.iter().map(|task| (task.id, task)).collect();
    for selection in &request.selected_goal_milestones {
        match known.get(&selection.milestone_id) {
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
    Ok((existing_project, conflicts))
}

async fn load_existing_project(
    service: &ProjectService,
    draft: &PlanningDraft,
    request: &PublishPlanningRequest,
) -> Result<Option<Project>, PublishError> {
    let active_project_id = request.active_project_id.or(draft.active_project_id);
    let Some(id) = active_project_id else {
        return Ok(None);
    };
    let project = service
        .get_project(id)
        .await
        .ok_or_else(|| PublishError::NotFound("Active project not found".to_string()))?;
    if project.organization_id != draft.organization_id {
        return Err(PublishError::Forbidden);
    }
    Ok(Some(project))
}

/// #4291 — explicit commit. Persists through ProjectService::import_data_durable
/// so project, tasks, dependencies, resources and assignments land in one
/// staged durable call. Retries reuse the same import key and receipt. The
/// committed rows preserve source_plan_id/source_uid provenance and the next
/// Goals projection never accepts a gate, changes a KPI or replaces an
/// approved target.
pub async fn commit(
    service: &ProjectService,
    draft: &PlanningDraft,
    request: &PublishPlanningRequest,
    is_viewer: bool,
) -> Result<PublishReceipt, PublishError> {
    commit_with_authority(
        service,
        draft,
        request,
        PublishAuthority::legacy(is_viewer, request.confirm_external_communication),
    )
    .await
}

pub async fn commit_with_authority(
    service: &ProjectService,
    draft: &PlanningDraft,
    request: &PublishPlanningRequest,
    authority: PublishAuthority,
) -> Result<PublishReceipt, PublishError> {
    if !authority.can_write {
        return Err(PublishError::Forbidden);
    }
    if request.confirm_external_communication && !authority.can_send_external {
        return Err(PublishError::Forbidden);
    }
    let (existing_project, conflicts) = collect_publish_conflicts(service, draft, request).await?;
    if !conflicts.is_empty() {
        return Err(PublishError::Conflict(conflicts));
    }
    super::publish_build::persist_publish(service, draft, request, authority, existing_project).await
}
