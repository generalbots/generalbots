//! #4533 — project Timeclock actuals preview, link confirmation and apply.

use super::*;
use axum::http::HeaderMap;
use botsecurity_core::tenant::org_from_request;
use serde_json::json;

use crate::timeclock::evaluate_timeclock;
use crate::timeclock::TimeclockEvaluateInput;
use crate::timeclock_types::{
    ApplyTimeclockActualsRequest, ConfirmTimeclockLinkRequest, TimeclockPreviewQuery,
};
use crate::service::TrackingServiceError;
use super::tracking::can_write_project;

fn timeclock_error(error: TrackingServiceError) -> ApiError {
    match error {
        TrackingServiceError::NotFound => not_found("Project not found"),
        TrackingServiceError::Issues(issues) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "error": "Timeclock actuals need review before they can be applied.",
                "code": "timeclock_review_required",
                "issues": issues,
                "durable": false,
            })),
        ),
        TrackingServiceError::Storage(error) => store_error(error),
    }
}

fn allocations_unavailable(message: String) -> ApiError {
    log::warn!("timeclock allocations unavailable for project preview: {message}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({
            "error": "Timeclock allocations are temporarily unavailable. Retry the preview; nothing was applied.",
            "code": "transient_storage",
            "durable": false,
            "transient": true,
        })),
    )
}

// Use the same verified branch as the allocation producer. Opaque suite
// sessions have no JWT branch claim. Never substitute a global branch or
// combine one organization's allocations with another organization's plan.
fn project_branch(headers: &HeaderMap, project: &Project) -> Result<Uuid, ApiError> {
    if org_from_request(headers) != Some(project.organization_id) {
        return Err(forbidden());
    }
    bottimeclock::handlers::resolve_branch(headers).map_err(allocation_error)
}

fn project_allocations(
    headers: &HeaderMap,
    project: &Project,
    workday: Option<chrono::NaiveDate>,
) -> Result<Vec<bottimeclock::TimeclockAllocation>, ApiError> {
    let branch = project_branch(headers, project)?;
    bottimeclock::allocation_store::project_allocations(branch, project.id, workday)
        .map_err(allocation_error)
}

fn allocation_error((status, message): (StatusCode, String)) -> ApiError {
    if status == StatusCode::FORBIDDEN || status == StatusCode::UNAUTHORIZED {
        return forbidden();
    }
    allocations_unavailable(message)
}

pub async fn get_timeclock_actuals(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(project_id): Path<Uuid>,
    Query(query): Query<TimeclockPreviewQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    let can_review = can_write_project(&user, &project);
    let allocations = project_allocations(&headers, &project, query.workday)?;
    let tasks = service.get_tasks_for_project(project_id).await;
    let evaluation = evaluate_timeclock(TimeclockEvaluateInput {
        project: &project,
        tasks: &tasks,
        allocations: &allocations,
        status_date: project.status_date,
        filter_workday: query.workday,
        can_review,
        actor: None,
        now: Utc::now(),
    });
    Ok(Json(serde_json::to_value(&evaluation.preview).map_err(|error| {
        log::warn!("timeclock preview serialization failed: {error}");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({
                "error": "The Timeclock preview could not be prepared. Retry.",
                "code": "storage_error",
                "durable": false,
            })),
        )
    })?))
}

pub async fn confirm_timeclock_link(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(project_id): Path<Uuid>,
    Json(req): Json<ConfirmTimeclockLinkRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    if !can_write_project(&user, &project) {
        return Err(forbidden());
    }
    let branch = project_branch(&headers, &project)?;
    let present = bottimeclock::allocation_store::project_source_exists(
        branch, project.id, req.source_task_id,
    ).map_err(allocation_error)?;
    save_verified_link(&service, &user, project.id, req, present).await
}

pub(super) async fn save_verified_link(
    service: &ProjectService,
    user: &AuthenticatedUser,
    project_id: Uuid,
    req: ConfirmTimeclockLinkRequest,
    present: bool,
) -> Result<Json<serde_json::Value>, ApiError> {
    if !present {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "code": "timeclock_source_unavailable", "durable": false })),
        ));
    }
    let (updated, link, idempotent) = service
        .confirm_timeclock_link_durable(
            project_id,
            req.source_task_id,
            req.activity_id,
            user.user_id,
            &user.username,
            req.base_revision,
        )
        .await
        .map_err(timeclock_error)?;
    Ok(Json(json!({
        "project": updated,
        "link": link,
        "idempotent": idempotent,
        "changed": !idempotent,
        "durable": true,
    })))
}

pub async fn apply_timeclock_actuals(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(project_id): Path<Uuid>,
    Json(req): Json<ApplyTimeclockActualsRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let project = require_project(&service, &user, project_id).await?;
    if !can_write_project(&user, &project) {
        return Err(forbidden());
    }
    let allocations = project_allocations(&headers, &project, req.workday)?;
    let outcome = service
        .apply_timeclock_actuals_durable(project.id, &req, &allocations, Some(user.user_id))
        .await
        .map_err(timeclock_error)?;
    match outcome {
        crate::service::TimeclockApplyOutcome::Applied {
            project,
            updated_task_ids,
            applied_count,
            skipped_count,
        } => Ok(Json(json!({
            "project": project,
            "updated_task_ids": updated_task_ids,
            "applied_count": applied_count,
            "skipped_count": skipped_count,
            "idempotent": false,
            "changed": true,
            "durable": true,
        }))),
        crate::service::TimeclockApplyOutcome::NoOp {
            project,
            applied_count,
            skipped_count,
        } => Ok(Json(json!({
            "project": project,
            "updated_task_ids": [],
            "applied_count": applied_count,
            "skipped_count": skipped_count,
            "idempotent": true,
            "changed": false,
            "durable": true,
        }))),
        crate::service::TimeclockApplyOutcome::Issues { project, issues } => Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "error": "Timeclock actuals need review before they can be applied.",
                "code": "timeclock_review_required",
                "issues": issues,
                "durable": false,
                "project_revision": project.revision,
            })),
        )),
    }
}
