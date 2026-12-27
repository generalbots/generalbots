//! #4533 — durable Timeclock link confirmation and apply-once actuals.

use super::*;
use bottimeclock::allocation::TimeclockAllocation;
use crate::timeclock::evaluate_timeclock;
use crate::timeclock::TimeclockEvaluateInput;
use crate::timeclock_types::{
    ApplyTimeclockActualsRequest, TimeclockSourceLink,
};
use crate::tracking::TrackingIssue;

#[derive(Debug)]
pub enum TimeclockApplyOutcome {
    Applied {
        project: Project,
        updated_task_ids: Vec<Uuid>,
        applied_count: usize,
        skipped_count: usize,
    },
    NoOp {
        project: Project,
        applied_count: usize,
        skipped_count: usize,
    },
    Issues {
        project: Project,
        issues: Vec<TrackingIssue>,
    },
}

fn problem(field: &str, message: impl Into<String>) -> TrackingIssue {
    TrackingIssue {
        field: field.to_string(),
        message: message.into(),
    }
}

fn map_store_error(error: ProjectStoreError) -> TrackingServiceError {
    match error {
        ProjectStoreError::NotFound => TrackingServiceError::NotFound,
        other => TrackingServiceError::Storage(other),
    }
}

impl ProjectService {
    /// Confirms an explicit Tasks → Project activity link. Reusing an already
    /// active link is a no-op; moving a link deactivates the previous record so
    /// history and previously applied contributions remain intact.
    pub async fn confirm_timeclock_link_durable(
        &self,
        project_id: Uuid,
        source_task_id: Uuid,
        activity_id: Uuid,
        actor: Uuid,
        actor_name: &str,
        expected_revision: Option<u64>,
    ) -> Result<(Project, TimeclockSourceLink, bool), TrackingServiceError> {
        if source_task_id.is_nil() || activity_id.is_nil() {
            return Err(TrackingServiceError::Issues(vec![problem(
                "source_task_id",
                "Choose an explicit Tasks record and Project activity to link.",
            )]));
        }
        let reviewer = if actor_name.trim().is_empty() {
            actor.to_string()
        } else {
            actor_name.trim().to_string()
        };
        let outcome = self
            .commit_staged(project_id, expected_revision, move |maps| {
                let Some(project) = maps.0.get(&project_id).cloned() else {
                    return Err(ProjectStoreError::NotFound);
                };
                let Some(activity) = maps
                    .1
                    .get(&activity_id)
                    .filter(|task| task.project_id == project_id)
                    .cloned()
                else {
                    return Ok((
                        Err(vec![problem(
                            "activity_id",
                            "The selected Project activity does not exist in this project.",
                        )]),
                        false,
                    ));
                };
                if activity.is_summary
                    || activity.is_milestone
                    || matches!(
                        activity.task_type,
                        TaskType::Summary | TaskType::Milestone
                    )
                {
                    return Ok((
                        Err(vec![problem(
                            "activity_id",
                            "Choose a work activity, not a summary row or milestone.",
                        )]),
                        false,
                    ));
                }
                if let Some(existing) = activity
                    .meta
                    .timeclock_links
                    .iter()
                    .find(|link| link.active && link.source_task_id == source_task_id)
                {
                    return Ok((Ok((project, existing.clone(), true)), false));
                }
                let now = Utc::now();
                for task in maps.1.values_mut() {
                    if task.project_id != project_id || task.id == activity_id {
                        continue;
                    }
                    for link in &mut task.meta.timeclock_links {
                        if link.active && link.source_task_id == source_task_id {
                            link.active = false;
                            link.deactivated_at = Some(now);
                        }
                    }
                }
                let link = TimeclockSourceLink {
                    source_task_id,
                    activity_id,
                    confirmed_by: actor,
                    confirmed_by_name: reviewer.clone(),
                    confirmed_at: now,
                    active: true,
                    deactivated_at: None,
                };
                let Some(target) = maps.1.get_mut(&activity_id) else {
                    return Err(ProjectStoreError::NotFound);
                };
                target.meta.timeclock_links.push(link.clone());
                let updated = Self::bump_project(maps, project_id)
                    .ok_or(ProjectStoreError::NotFound)?;
                Ok((Ok((updated, link, false)), true))
            })
            .await
            .map_err(map_store_error)?;
        match outcome {
            Some(Ok((project, link, idempotent))) => Ok((project, link, idempotent)),
            Some(Err(issues)) => Err(TrackingServiceError::Issues(issues)),
            None => Err(TrackingServiceError::NotFound),
        }
    }

    /// Applies confirmed linked allocations once. A complete replay is a no-op
    /// (even after a lost response with an older revision), while a stale
    /// revision for a real change is refused with the standard 409 conflict.
    /// Validation/reconciliation issues leave the project unchanged.
    pub async fn apply_timeclock_actuals_durable(
        &self,
        project_id: Uuid,
        req: &ApplyTimeclockActualsRequest,
        allocations: &[TimeclockAllocation],
        actor: Option<Uuid>,
    ) -> Result<TimeclockApplyOutcome, TrackingServiceError> {
        let req = req.clone();
        let allocations = allocations.to_vec();
        let outcome = self
            .commit_staged(project_id, None, move |maps| {
                let Some(project) = maps.0.get(&project_id).cloned() else {
                    return Err(ProjectStoreError::NotFound);
                };
                let tasks: Vec<ProjectTask> = maps
                    .1
                    .values()
                    .filter(|task| task.project_id == project_id)
                    .cloned()
                    .collect();
                let status_date = req.status_date.or(project.status_date);
                let evaluation = evaluate_timeclock(TimeclockEvaluateInput {
                    project: &project,
                    tasks: &tasks,
                    allocations: &allocations,
                    status_date,
                    filter_workday: req.workday,
                    can_review: true,
                    actor,
                    now: Utc::now(),
                });
                if !evaluation.issues.is_empty() {
                    return Ok((
                        TimeclockApplyOutcome::Issues {
                            project,
                            issues: evaluation.issues,
                        },
                        false,
                    ));
                }
                if !evaluation.changed {
                    return Ok((
                        TimeclockApplyOutcome::NoOp {
                            project,
                            applied_count: 0,
                            skipped_count: evaluation.skipped_count,
                        },
                        false,
                    ));
                }
                if let Some(expected) = req.base_revision {
                    if project.revision != expected {
                        return Err(ProjectStoreError::Conflict {
                            project_id,
                            expected,
                            actual: project.revision,
                        });
                    }
                }
                let mut updated_task_ids = Vec::with_capacity(evaluation.updates.len());
                for update in evaluation.updates {
                    let task_id = update.id;
                    if maps.1.contains_key(&task_id) {
                        maps.1.insert(task_id, update);
                        updated_task_ids.push(task_id);
                    }
                }
                if let Some(status) = req.status_date {
                    if let Some(stored) = maps.0.get_mut(&project_id) {
                        stored.status_date = Some(status);
                    }
                }
                let updated_project = Self::bump_project(maps, project_id)
                    .ok_or(ProjectStoreError::NotFound)?;
                Ok((
                    TimeclockApplyOutcome::Applied {
                        project: updated_project,
                        updated_task_ids,
                        applied_count: evaluation.applied_count,
                        skipped_count: evaluation.skipped_count,
                    },
                    true,
                ))
            })
            .await
            .map_err(map_store_error)?;
        Ok(outcome)
    }
}
