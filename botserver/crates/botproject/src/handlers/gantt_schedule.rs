//! Server-side Gantt schedule preview/confirm flow.
//!
//! Preview projects a drag/date change onto a task without mutating it.
//! Confirm re-validates the same proposal and applies the durable task update
//! only when the caller's base revision still matches. Refusals use stable
//! codes matching `botooxml::gantt::PreviewRefusal`.
use super::*;

use crate::gantt_adapter::{
    calendar_from_settings, date_to_gantt_day, preview_task_drag, project_task_uids,
};

pub use super::gantt_schedule_support::{
    GanttScheduleCalendar, GanttScheduleCalendarInput, GanttScheduleChangeRequest,
    GanttScheduleChangeResponse, GanttScheduleRange, GanttScheduleRefusal,
};
use super::gantt_schedule_support::{
    apply_calendar_overrides, apply_settings_overrides, apply_task_change, build_response,
    effective_duration, refusal_from_preview, resolve_proposal, response_json, schedule_error,
    warnings_for,
};

/// Preview or confirm a Gantt task date/drag change. Preview never mutates;
/// confirm requires `base_revision` to match and leaves the task/project
/// revision unchanged on every refusal or conflict.
pub async fn schedule_task_change(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((project_id, task_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<GanttScheduleChangeRequest>,
) -> Result<Json<GanttScheduleChangeResponse>, ApiError> {
    if user.user_id.is_nil() {
        return Err(forbidden());
    }
    let project = require_project(&service, &user, project_id).await?;
    let task = require_task(&service, &user, task_id).await?;
    if task.project_id != project.id {
        return Err(not_found("Task not found"));
    }
    let tasks = service.get_tasks_for_project(project_id).await;
    let uids = project_task_uids(&tasks).map_err(|error| {
        schedule_error(
            StatusCode::BAD_REQUEST,
            "unsupported_calendar",
            &error.to_string(),
            None,
        )
    })?;
    let task_uid = match uids.get(&task.id).copied() {
        Some(uid) => uid,
        None => {
            return Err(schedule_error(
                StatusCode::NOT_FOUND,
                "task_not_found",
                "Task is not part of the project schedule",
                None,
            ))
        }
    };
    if let Some(expected_uid) = req.task_uid.filter(|uid| *uid != task_uid) {
        return Err(schedule_error(
            StatusCode::BAD_REQUEST,
            "task_uid_mismatch",
            "task_uid does not match the addressed task",
            Some(expected_uid),
        ));
    }
    let base_revision = req.base_revision.ok_or_else(|| {
        schedule_error(
            StatusCode::BAD_REQUEST,
            "base_revision_required",
            "base_revision is required for this project mutation",
            Some(task_uid),
        )
    })?;
    if project.revision != base_revision {
        return Err(store_error(ProjectStoreError::Conflict {
            project_id,
            expected: base_revision,
            actual: project.revision,
        }));
    }
    let confirm = match (req.confirm, req.dry_run) {
        (Some(confirm), Some(dry_run)) => {
            return Err(schedule_error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "confirm and dry_run cannot be combined",
                Some(task_uid),
            ))
        }
        (Some(confirm), None) => confirm,
        (None, Some(dry_run)) => !dry_run,
        (None, None) => false,
    };
    let old_start_day = date_to_gantt_day(task.start_date).map_err(|error| {
        schedule_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            &error.to_string(),
            Some(task_uid),
        )
    })?;
    let old_end_day = date_to_gantt_day(task.end_date).map_err(|error| {
        schedule_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            &error.to_string(),
            Some(task_uid),
        )
    })?;
    let old = GanttScheduleRange {
        start_date: task.start_date,
        end_date: task.end_date,
        start_day: old_start_day,
        end_day: old_end_day,
        duration_days: task.duration_days,
    };
    let proposal = match resolve_proposal(&req, old_start_day, old_end_day) {
        Ok(value) => value,
        Err((code, message)) => {
            return Err(schedule_error(
                StatusCode::BAD_REQUEST,
                code,
                message,
                Some(task_uid),
            ))
        }
    };
    let mut calendar = match calendar_from_settings(&project.settings) {
        Ok(value) => value,
        Err(error) => {
            return Err(schedule_error(
                StatusCode::BAD_REQUEST,
                "unsupported_calendar",
                &error.to_string(),
                Some(task_uid),
            ))
        }
    };
    apply_calendar_overrides(&mut calendar, &req);
    let mut settings = crate::work_time::settings_for_calendar(
        &project.settings,
        task.meta.calendar_uid,
    );
    if let Err(error) = apply_settings_overrides(&mut settings, &req) {
        return Err(schedule_error(
            StatusCode::BAD_REQUEST,
            "unsupported_calendar",
            &error.to_string(),
            Some(task_uid),
        ));
    }
    let new_duration = effective_duration(&task, &settings, &proposal);
    let new = GanttScheduleRange {
        start_date: proposal.start_date,
        end_date: proposal.end_date,
        start_day: proposal.start_day,
        end_day: proposal.end_day,
        duration_days: new_duration,
    };
    match preview_task_drag(
        &task,
        task_uid,
        proposal.start_day,
        proposal.end_day,
        &calendar,
    ) {
        Err(refusal) => {
            let mapped = refusal_from_preview(refusal, task_uid);
            let response = build_response(
                project_id,
                task_id,
                task_uid,
                confirm,
                base_revision,
                old,
                new,
                &calendar,
                Vec::new(),
                Some(mapped),
                false,
                None,
                None,
            );
            if confirm {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(response_json(&response, "Gantt schedule change refused")),
                ));
            }
            Ok(Json(response))
        }
        Ok(_) => {
            let warnings = warnings_for(&task, &proposal, &calendar);
            if !confirm {
                let response = build_response(
                    project_id,
                    task_id,
                    task_uid,
                    confirm,
                    base_revision,
                    old,
                    new,
                    &calendar,
                    warnings,
                    None,
                    false,
                    None,
                    None,
                );
                return Ok(Json(response));
            }
            let updated = apply_task_change(&task, &proposal, new_duration, &settings);
            match service
                .update_task_durable(updated, Some(base_revision))
                .await
            {
                Ok(Some(saved)) => {
                    let resulting_revision = service
                        .get_project(project_id)
                        .await
                        .map(|current| current.revision)
                        .unwrap_or_else(|| base_revision.saturating_add(1));
                    let applied_new = GanttScheduleRange {
                        start_date: saved.start_date,
                        end_date: saved.end_date,
                        start_day: proposal.start_day,
                        end_day: proposal.end_day,
                        duration_days: saved.duration_days,
                    };
                    let response = build_response(
                        project_id,
                        task_id,
                        task_uid,
                        confirm,
                        base_revision,
                        old,
                        applied_new,
                        &calendar,
                        warnings,
                        None,
                        true,
                        Some(resulting_revision),
                        Some(saved),
                    );
                    Ok(Json(response))
                }
                Ok(None) => Err(not_found("Task not found")),
                Err(error) => Err(store_error(error)),
            }
        }
    }
}
