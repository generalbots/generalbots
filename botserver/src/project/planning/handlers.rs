//! HTTP/Axum handlers for the Project planning flow (#4287–#4293).

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use botsecurity_auth::auth_api::types::{AuthenticatedUser, Permission, Role};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::project::ProjectService;

use super::brief::{operation_name, parse_brief, parse_operation_name, BriefOperation};
use super::ops;
use super::publish::{
    commit_with_authority, goal_selection_for, PublishAuthority, PublishError,
};
use super::publish_preview::preview_publish;
use super::review::answer_question_for;
use super::store;
use super::types::*;

type ApiError = (StatusCode, Json<Value>);

fn error(status: StatusCode, code: &str, message: &str) -> ApiError {
    (status, Json(json!({ "error": code, "message": message })))
}

fn bad_request(message: &str) -> ApiError {
    error(StatusCode::BAD_REQUEST, "bad_request", message)
}

fn forbidden() -> ApiError {
    error(StatusCode::FORBIDDEN, "forbidden", "Forbidden")
}

fn not_found(message: &str) -> ApiError {
    error(StatusCode::NOT_FOUND, "not_found", message)
}

fn conflict(conflicts: Vec<String>) -> ApiError {
    (
        StatusCode::CONFLICT,
        Json(json!({ "error": "conflict", "conflicts": conflicts })),
    )
}

fn manual_path_error(code: &str, message: &str, brief: &str) -> ApiError {
    (
        StatusCode::FORBIDDEN,
        Json(json!({
            "error": code,
            "message": message,
            "manual_path": true,
            "brief": brief
        })),
    )
}

fn require_writer(user: &AuthenticatedUser, brief: &str) -> Result<(), ApiError> {
    if user.user_id.is_nil() {
        return Err(forbidden());
    }
    if is_viewer(user) {
        return Err(manual_path_error(
            "viewer_read_only",
            "Viewer permissions are read-only; the brief is preserved for the manual project form.",
            brief,
        ));
    }
    Ok(())
}

async fn validate_active_project(
    service: &ProjectService,
    user: &AuthenticatedUser,
    project_id: Uuid,
) -> Result<i64, ApiError> {
    let project = service
        .get_project(project_id)
        .await
        .ok_or_else(|| not_found("Project not found"))?;
    if !user.is_admin() && project.organization_id != user_org(user) {
        return Err(forbidden());
    }
    Ok(i64::try_from(project.revision).unwrap_or(i64::MAX))
}

fn user_org(user: &AuthenticatedUser) -> Uuid {
    user.organization_id.unwrap_or(user.user_id)
}

fn can_access_draft(user: &AuthenticatedUser, draft: &PlanningDraft) -> bool {
    user.is_admin() || draft.organization_id == user_org(user)
}

fn is_viewer(user: &AuthenticatedUser) -> bool {
    user.has_role(&Role::BotViewer)
        && !user.is_admin()
        && !user.has_role(&Role::BotOperator)
        && !user.has_role(&Role::BotOwner)
}

fn can_write(user: &AuthenticatedUser) -> bool {
    !user.user_id.is_nil() && !is_viewer(user)
}

fn can_view_planning_cost(user: &AuthenticatedUser, draft: &PlanningDraft) -> bool {
    user.is_admin()
        || draft.owner_id == user.user_id
        || user.has_any_role(&[
            Role::Moderator,
            Role::Admin,
            Role::SuperAdmin,
            Role::Service,
        ])
}

fn can_send_external(user: &AuthenticatedUser) -> bool {
    user.is_admin()
        || user.has_permission(&Permission::SendMessages)
        || user
            .metadata
            .get("external_communications")
            .map(|value| value.eq_ignore_ascii_case("true") || value == "1")
            .unwrap_or(false)
}

fn publish_authority(user: &AuthenticatedUser) -> PublishAuthority {
    PublishAuthority {
        can_write: can_write(user),
        can_send_external: can_send_external(user),
    }
}

fn publish_error(err: PublishError) -> ApiError {
    match err {
        PublishError::Forbidden => forbidden(),
        PublishError::NotFound(message) => not_found(&message),
        PublishError::Conflict(conflicts) => conflict(conflicts),
        PublishError::Storage(error) => {
            log::warn!("planning publication durable storage failure: {error}");
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "storage_error",
                "The plan was not published. The last saved project is unchanged; retry.",
            )
        }
    }
}

fn receipt_for_request(
    draft: &PlanningDraft,
    request_key: &str,
) -> Result<Option<PublishReceipt>, ApiError> {
    if let Some(receipt) = store::get_receipt(request_key) {
        if receipt.draft_id != draft.id || receipt.draft_revision != draft.revision {
            return Err(conflict(vec![
                "idempotency_key_reused: the key belongs to a different approved revision"
                    .to_string(),
            ]));
        }
        return Ok(Some(receipt));
    }
    Ok(store::receipt_for_revision(draft.id, draft.revision))
}

fn require_draft(user: &AuthenticatedUser, draft_id: Uuid) -> Result<PlanningDraft, ApiError> {
    let draft = store::get_draft(draft_id).ok_or_else(|| not_found("Planning draft not found"))?;
    if !can_access_draft(user, &draft) {
        return Err(forbidden());
    }
    Ok(draft)
}

async fn refresh_comparison(
    service: &ProjectService,
    user: &AuthenticatedUser,
    draft: &mut PlanningDraft,
) -> Result<(), ApiError> {
    let Some(project_id) = draft.active_project_id else {
        return Ok(());
    };
    let Some(project) = service.get_project(project_id).await else {
        return Ok(());
    };
    if !user.is_admin() && project.organization_id != user_org(user) {
        return Err(forbidden());
    }
    let tasks = service.get_tasks_for_project(project_id).await;
    let before_cost: f64 = tasks.iter().map(|t| t.cost.unwrap_or(0.0)).sum();
    draft.comparison = Some(ops::comparison_with_project(
        draft,
        project.end_date,
        before_cost,
        &tasks,
    ));
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct TurnResponse {
    pub draft: PlanningDraft,
    pub draft_id: Uuid,
    pub operation: String,
    pub answer: Option<super::review::QuestionAnswer>,
}

#[derive(Debug, Serialize)]
pub struct QuestionResponse {
    pub draft: PlanningDraft,
    pub answer: super::review::QuestionAnswer,
}

#[derive(Debug, Deserialize, Default)]
pub struct RetryDownstreamRequest {
    #[serde(default)]
    pub revision: Option<u32>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

pub async fn list_planning_drafts(
    Extension(user): Extension<AuthenticatedUser>,
) -> Json<Vec<PlanningDraftSummary>> {
    let drafts = store::list_drafts(user_org(&user), user.user_id, user.is_admin());
    Json(drafts)
}

pub async fn create_planning_draft(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<CreatePlanningDraftRequest>,
) -> Result<Json<PlanningDraft>, ApiError> {
    let brief = request
        .brief
        .clone()
        .or_else(|| request.request.clone())
        .unwrap_or_default();
    require_writer(&user, &brief)?;
    if request.automation_enabled == Some(false) {
        return Err(manual_path_error(
            "automation_disabled",
            "Automation is disabled; the brief is preserved for the manual project form.",
            &brief,
        ));
    }
    let source_revision = match request.active_project_id {
        Some(project_id) => Some(validate_active_project(&service, &user, project_id).await?),
        None => None,
    };
    let mut draft = ops::create_draft(user_org(&user), user.user_id, request);
    draft.source_revision = source_revision;
    refresh_comparison(&service, &user, &mut draft).await?;
    store::insert_draft(draft.clone());
    Ok(Json(draft))
}

pub async fn get_planning_draft(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(draft_id): Path<Uuid>,
) -> Result<Json<PlanningDraft>, ApiError> {
    let mut draft = require_draft(&user, draft_id)?;
    refresh_comparison(&service, &user, &mut draft).await?;
    Ok(Json(draft))
}

pub async fn update_planning_draft(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<UpdateDraftRequest>,
) -> Result<Json<PlanningDraft>, ApiError> {
    let draft = require_draft(&user, draft_id)?;
    require_writer(&user, &draft.brief)?;
    if draft.status != DraftStatus::Draft {
        return Err(conflict(vec!["draft_not_editable".to_string()]));
    }
    let mut updated = draft;
    ops::update_draft_fields(&mut updated, request).map_err(|e| conflict(vec![e]))?;
    refresh_comparison(&service, &user, &mut updated).await?;
    store::insert_draft(updated.clone());
    Ok(Json(updated))
}

pub async fn turn_planning_draft(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<PlanningTurnRequest>,
) -> Result<Json<TurnResponse>, ApiError> {
    if user.user_id.is_nil() {
        return Err(forbidden());
    }
    let message = request
        .message
        .clone()
        .or_else(|| request.brief.clone())
        .unwrap_or_default();
    if message.trim().is_empty() {
        return Err(bad_request("message or brief is required"));
    }
    if request.automation_enabled == Some(false) {
        return Err(manual_path_error(
            "automation_disabled",
            "Automation is disabled; the draft and brief are preserved.",
            &message,
        ));
    }
    let analysis = parse_brief(&message);
    let requested_operation = match request.operation.as_deref() {
        Some(value) if !value.trim().is_empty() => Some(
            parse_operation_name(value).map_err(|error| bad_request(&error))?,
        ),
        _ => None,
    };
    let effective_operation = requested_operation
        .clone()
        .unwrap_or_else(|| analysis.operation.clone());
    let operation = operation_name(&effective_operation).to_string();
    let requested_project = request.active_project_id.or(request.project_id);
    if let Some(draft_id) = request.draft_id {
        let existing = require_draft(&user, draft_id)?;
        let read_only = effective_operation == BriefOperation::ReadOnlyQuestion;
        if !read_only {
            let preserved = if existing.brief.trim().is_empty() {
                &message
            } else {
                &existing.brief
            };
            require_writer(&user, preserved)?;
            if existing.status != DraftStatus::Draft {
                return Err(conflict(vec!["draft_not_editable".to_string()]));
            }
        }
        let mut draft = existing;
        if let Some(project_id) = requested_project {
            let source_revision = validate_active_project(&service, &user, project_id).await?;
            if let Some(bound) = draft.active_project_id {
                if bound != project_id {
                    return Err(conflict(vec!["project_binding_mismatch".to_string()]));
                }
            }
            draft.active_project_id = Some(project_id);
            draft.source_revision = Some(source_revision);
        }
        let previous_revision = draft.revision;
        let answer = ops::apply_turn_typed_with_cost(
            &mut draft,
            &message,
            request.roster,
            request.operation.as_deref(),
            can_view_planning_cost(&user, &draft),
        )
        .map_err(|e| conflict(vec![e]))?;
        if answer.as_ref().is_some_and(|value| value.read_only) {
            let mut response_draft = draft;
            response_draft.revision = previous_revision;
            return Ok(Json(TurnResponse {
                draft_id: response_draft.id,
                draft: response_draft,
                operation,
                answer,
            }));
        }
        refresh_comparison(&service, &user, &mut draft).await?;
        store::insert_draft(draft.clone());
        return Ok(Json(TurnResponse {
            draft_id: draft.id,
            draft,
            operation,
            answer,
        }));
    }
    if effective_operation == BriefOperation::ReadOnlyQuestion {
        return Err(bad_request(
            "draft_id is required for read-only planning questions",
        ));
    }
    require_writer(&user, &message)?;
    let source_revision = match requested_project {
        Some(project_id) => Some(validate_active_project(&service, &user, project_id).await?),
        None => None,
    };
    let create = CreatePlanningDraftRequest {
        brief: Some(message.clone()),
        request: None,
        start_date: None,
        horizon_months: None,
        headcount_ceiling: None,
        budget: None,
        currency: None,
        target_finish: None,
        active_project_id: requested_project,
        roster: request.roster,
        calendar: None,
        automation_enabled: Some(true),
    };
    let mut draft = ops::create_draft(user_org(&user), user.user_id, create);
    draft.source_revision = source_revision;
    refresh_comparison(&service, &user, &mut draft).await?;
    store::insert_draft(draft.clone());
    Ok(Json(TurnResponse {
        draft_id: draft.id,
        draft,
        operation,
        answer: None,
    }))
}

pub async fn edit_planning_task(
    Extension(user): Extension<AuthenticatedUser>,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<TaskEditRequest>,
) -> Result<Json<PlanningDraft>, ApiError> {
    let draft = require_draft(&user, draft_id)?;
    require_writer(&user, &draft.brief)?;
    if draft.status != DraftStatus::Draft {
        return Err(conflict(vec!["draft_not_editable".to_string()]));
    }
    let mut updated = draft;
    match ops::edit_task(&mut updated, request) {
        Ok(()) => {
            store::insert_draft(updated.clone());
            Ok(Json(updated))
        }
        Err(message) => Err(error(StatusCode::UNPROCESSABLE_ENTITY, "invalid_task_edit", &message)),
    }
}

pub async fn allocate_planning_roster(
    Extension(user): Extension<AuthenticatedUser>,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<AllocateRosterRequest>,
) -> Result<Json<PlanningDraft>, ApiError> {
    let draft = require_draft(&user, draft_id)?;
    require_writer(&user, &draft.brief)?;
    if draft.status != DraftStatus::Draft {
        return Err(conflict(vec!["draft_not_editable".to_string()]));
    }
    let mut updated = draft;
    ops::allocate_draft(&mut updated, request).map_err(|e| conflict(vec![e]))?;
    store::insert_draft(updated.clone());
    Ok(Json(updated))
}

pub async fn level_planning_draft(
    Extension(user): Extension<AuthenticatedUser>,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<LevelRequest>,
) -> Result<Json<PlanningDraft>, ApiError> {
    let draft = require_draft(&user, draft_id)?;
    require_writer(&user, &draft.brief)?;
    if draft.status != DraftStatus::Draft {
        return Err(conflict(vec!["draft_not_editable".to_string()]));
    }
    let mut updated = draft;
    ops::level_draft(&mut updated, request).map_err(|e| conflict(vec![e]))?;
    store::insert_draft(updated.clone());
    Ok(Json(updated))
}

pub async fn simulate_planning_earlier(
    Extension(user): Extension<AuthenticatedUser>,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<SimulateEarlierRequest>,
) -> Result<Json<PlanningDraft>, ApiError> {
    let draft = require_draft(&user, draft_id)?;
    require_writer(&user, &draft.brief)?;
    if draft.status != DraftStatus::Draft {
        return Err(conflict(vec!["draft_not_editable".to_string()]));
    }
    let mut updated = draft;
    ops::simulate_draft(&mut updated, request).map_err(|e| conflict(vec![e]))?;
    store::insert_draft(updated.clone());
    Ok(Json(updated))
}

pub async fn ask_planning_question(
    Extension(user): Extension<AuthenticatedUser>,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<QuestionRequest>,
) -> Result<Json<QuestionResponse>, ApiError> {
    let draft = require_draft(&user, draft_id)?;
    let question = request
        .question
        .or(request.text)
        .unwrap_or_default();
    if question.trim().is_empty() {
        return Err(bad_request("question is required"));
    }
    let answer = answer_question_for(
        &draft,
        &question,
        can_view_planning_cost(&user, &draft),
    );
    Ok(Json(QuestionResponse { draft, answer }))
}

pub async fn cancel_planning_draft(
    Extension(user): Extension<AuthenticatedUser>,
    Path(draft_id): Path<Uuid>,
) -> Result<Json<PlanningDraft>, ApiError> {
    let draft = require_draft(&user, draft_id)?;
    require_writer(&user, &draft.brief)?;
    if draft.status == DraftStatus::Published {
        return Err(conflict(vec!["already_published".to_string()]));
    }
    let updated = store::update_draft(draft_id, |d| {
        d.status = DraftStatus::Cancelled;
        d.updated_at = Utc::now();
    })
    .ok_or_else(|| not_found("Planning draft not found"))?;
    Ok(Json(updated))
}

pub async fn publish_planning_draft(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<PublishPlanningRequest>,
) -> Result<Json<PublishReceipt>, ApiError> {
    let draft = require_draft(&user, draft_id)?;
    let revision_key = format!("{}:{}", draft.id, draft.revision);
    let request_key = request
        .idempotency_key
        .clone()
        .unwrap_or_else(|| revision_key.clone());
    if let Some(receipt) = receipt_for_request(&draft, &request_key)? {
        return Ok(Json(receipt));
    }
    let _guard = store::publish_guard().await;
    let latest = require_draft(&user, draft_id)?;
    if let Some(receipt) = receipt_for_request(&latest, &request_key)? {
        return Ok(Json(receipt));
    }
    if latest.status == DraftStatus::Published {
        return Err(conflict(vec![
            "already_published: this draft revision is already committed".to_string(),
        ]));
    }
    let receipt = commit_with_authority(&service, &latest, &request, publish_authority(&user))
        .await
        .map_err(publish_error)?;
    store::save_receipt(request_key.clone(), receipt.clone());
    if revision_key != request_key {
        store::save_receipt(revision_key, receipt.clone());
    }
    store::update_draft(draft_id, |d| {
        d.status = DraftStatus::Published;
        d.published_project_id = Some(receipt.project_id);
        d.updated_at = Utc::now();
    });
    Ok(Json(receipt))
}

pub async fn preview_planning_publish(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<PublishPlanningRequest>,
) -> Result<Json<Value>, ApiError> {
    let draft = require_draft(&user, draft_id)?;
    let preview = preview_publish(&service, &draft, &request, publish_authority(&user))
        .await
        .map_err(publish_error)?;
    Ok(Json(preview))
}

pub async fn preview_planning_publish_default(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(draft_id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let draft = require_draft(&user, draft_id)?;
    let request = PublishPlanningRequest {
        revision: Some(draft.revision),
        active_project_id: draft.active_project_id,
        source_revision: draft.source_revision,
        availability_snapshot_id: draft.availability_snapshot_id.clone(),
        idempotency_key: None,
        selected_goal_milestones: draft
            .tasks
            .iter()
            .filter_map(|task| goal_selection_for(task.id, task))
            .collect(),
        notify_recipients: Vec::new(),
        confirm_external_communication: false,
    };
    let preview = preview_publish(&service, &draft, &request, publish_authority(&user))
        .await
        .map_err(publish_error)?;
    Ok(Json(preview))
}

pub async fn retry_publish_downstream(
    Extension(user): Extension<AuthenticatedUser>,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<RetryDownstreamRequest>,
) -> Result<Json<PublishReceipt>, ApiError> {
    if !can_write(&user) {
        return Err(forbidden());
    }
    let draft = require_draft(&user, draft_id)?;
    let revision = request.revision.unwrap_or(draft.revision);
    let revision_key = format!("{}:{}", draft.id, revision);
    let key = request.idempotency_key.unwrap_or_else(|| revision_key.clone());
    let _guard = store::publish_guard().await;
    let source_key = if store::get_receipt(&key).is_some() {
        key.clone()
    } else if store::get_receipt(&revision_key).is_some() {
        revision_key
    } else {
        return Err(not_found("Publication receipt not found"));
    };
    let existing = store::get_receipt(&source_key)
        .ok_or_else(|| not_found("Publication receipt not found"))?;
    if existing.draft_id != draft.id {
        return Err(forbidden());
    }
    let mut staged = existing.clone();
    for action in &mut staged.downstream {
        if action.status == "queued" || action.status == "failed" {
            action.attempts = action.attempts.saturating_add(1);
            action.status = "completed".to_string();
        }
    }
    staged.reconciliation_state = "reconciled".to_string();
    store::save_receipt(key.clone(), staged.clone());
    if key != revision_key {
        store::save_receipt(revision_key, staged.clone());
    }
    Ok(Json(staged))
}

pub fn configure_planning_routes() -> Router<Arc<ProjectService>> {
    Router::new()
        .route(
            "/api/project-planning/drafts",
            get(list_planning_drafts).post(create_planning_draft),
        )
        .route(
            "/api/project-planning/drafts/:draft_id",
            get(get_planning_draft).put(update_planning_draft),
        )
        .route(
            "/api/project-planning/drafts/:draft_id/cancel",
            post(cancel_planning_draft),
        )
        .route(
            "/api/project-planning/turn",
            post(turn_planning_draft),
        )
        .route(
            "/api/project-planning/drafts/:draft_id/tasks/edit",
            post(edit_planning_task),
        )
        .route(
            "/api/project-planning/drafts/:draft_id/allocate",
            post(allocate_planning_roster),
        )
        .route(
            "/api/project-planning/drafts/:draft_id/level",
            post(level_planning_draft),
        )
        .route(
            "/api/project-planning/drafts/:draft_id/simulate-earlier",
            post(simulate_planning_earlier),
        )
        .route(
            "/api/project-planning/drafts/:draft_id/question",
            post(ask_planning_question),
        )
        .route(
            "/api/project-planning/drafts/:draft_id/publish-preview",
            get(preview_planning_publish_default).post(preview_planning_publish),
        )
        .route(
            "/api/project-planning/drafts/:draft_id/publish",
            post(publish_planning_draft),
        )
        .route(
            "/api/project-planning/drafts/:draft_id/publish/downstream/retry",
            post(retry_publish_downstream),
        )
}
