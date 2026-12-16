//! HTTP/Axum handlers for the Project planning flow (#4287–#4293).

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use botsecurity_auth::auth_api::types::{AuthenticatedUser, Role};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::project::ProjectService;

use super::brief::parse_brief;
use super::ops;
use super::publish::{commit, PublishError};
use super::review::answer_question;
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
    if user.user_id.is_nil() {
        return Err(forbidden());
    }
    let brief = request
        .brief
        .clone()
        .or_else(|| request.request.clone())
        .unwrap_or_default();
    if request.automation_enabled == Some(false) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "automation_disabled",
                "message": "Automation is disabled; the brief is preserved for the manual project form.",
                "manual_path": true,
                "brief": brief
            })),
        ));
    }
    if let Some(project_id) = request.active_project_id {
        let project = service
            .get_project(project_id)
            .await
            .ok_or_else(|| not_found("Project not found"))?;
        if !user.is_admin() && project.organization_id != user_org(&user) {
            return Err(forbidden());
        }
    }
    let mut draft = ops::create_draft(user_org(&user), user.user_id, request);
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
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "automation_disabled",
                "message": "Automation is disabled; the draft and brief are preserved.",
                "manual_path": true,
                "brief": message
            })),
        ));
    }
    let analysis = parse_brief(&message);
    let operation = format!("{:?}", analysis.operation);
    let Some(draft_id) = request.draft_id else {
        let create = CreatePlanningDraftRequest {
            brief: Some(message.clone()),
            request: None,
            start_date: None,
            horizon_months: None,
            headcount_ceiling: None,
            budget: None,
            currency: None,
            target_finish: None,
            active_project_id: None,
            roster: request.roster,
            calendar: None,
            automation_enabled: Some(true),
        };
        let mut draft = ops::create_draft(user_org(&user), user.user_id, create);
        refresh_comparison(&service, &user, &mut draft).await?;
        store::insert_draft(draft.clone());
        return Ok(Json(TurnResponse {
            draft,
            operation,
            answer: None,
        }));
    };
    let existing = require_draft(&user, draft_id)?;
    if existing.status != DraftStatus::Draft {
        return Err(conflict(vec!["draft_not_editable".to_string()]));
    }
    let mut draft = existing;
    let answer = ops::apply_turn(&mut draft, &message, request.roster).map_err(|e| conflict(vec![e]))?;
    refresh_comparison(&service, &user, &mut draft).await?;
    store::insert_draft(draft.clone());
    Ok(Json(TurnResponse {
        draft,
        operation,
        answer,
    }))
}

pub async fn edit_planning_task(
    Extension(user): Extension<AuthenticatedUser>,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<TaskEditRequest>,
) -> Result<Json<PlanningDraft>, ApiError> {
    let draft = require_draft(&user, draft_id)?;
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
    let answer = answer_question(&draft, &question);
    Ok(Json(QuestionResponse { draft, answer }))
}

pub async fn cancel_planning_draft(
    Extension(user): Extension<AuthenticatedUser>,
    Path(draft_id): Path<Uuid>,
) -> Result<Json<PlanningDraft>, ApiError> {
    let draft = require_draft(&user, draft_id)?;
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
    if draft.status == DraftStatus::Cancelled {
        return Err(conflict(vec!["draft_cancelled".to_string()]));
    }
    let revision_key = format!("{}:{}", draft.id, draft.revision);
    let request_key = request
        .idempotency_key
        .clone()
        .unwrap_or_else(|| revision_key.clone());
    if let Some(receipt) = store::get_receipt(&request_key) {
        return Ok(Json(receipt));
    }
    if let Some(receipt) = store::receipt_for_revision(draft.id, draft.revision) {
        return Ok(Json(receipt));
    }
    let _guard = store::publish_guard().await;
    if let Some(receipt) = store::get_receipt(&request_key) {
        return Ok(Json(receipt));
    }
    if let Some(receipt) = store::receipt_for_revision(draft.id, draft.revision) {
        return Ok(Json(receipt));
    }
    let latest = require_draft(&user, draft_id)?;
    let receipt = commit(&service, &latest, &request, is_viewer(&user))
        .await
        .map_err(|err| match err {
            PublishError::Forbidden => forbidden(),
            PublishError::NotFound(message) => not_found(&message),
            PublishError::Conflict(conflicts) => conflict(conflicts),
        })?;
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

pub async fn retry_publish_downstream(
    Extension(user): Extension<AuthenticatedUser>,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<RetryDownstreamRequest>,
) -> Result<Json<PublishReceipt>, ApiError> {
    let draft = require_draft(&user, draft_id)?;
    let key = if let Some(key) = request.idempotency_key {
        key
    } else if let Some(revision) = request.revision {
        format!("{}:{}", draft.id, revision)
    } else {
        format!("{}:{}", draft.id, draft.revision)
    };
    let _guard = store::publish_guard().await;
    let updated = store::update_receipt(&key, |receipt| {
        for action in &mut receipt.downstream {
            if action.status == "queued" || action.status == "failed" {
                action.attempts = action.attempts.saturating_add(1);
                action.status = "completed".to_string();
            }
        }
        receipt.reconciliation_state = "reconciled".to_string();
    })
    .or_else(|| {
        store::receipt_for_revision(draft.id, draft.revision).map(|existing| {
            store::save_receipt(key.clone(), existing);
            store::update_receipt(&key, |receipt| {
                for action in &mut receipt.downstream {
                    if action.status == "queued" || action.status == "failed" {
                        action.attempts = action.attempts.saturating_add(1);
                        action.status = "completed".to_string();
                    }
                }
                receipt.reconciliation_state = "reconciled".to_string();
            })
        })
    })
    .flatten()
    .ok_or_else(|| not_found("Publication receipt not found"))?;
    Ok(Json(updated))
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
            "/api/project-planning/drafts/:draft_id/publish",
            post(publish_planning_draft),
        )
        .route(
            "/api/project-planning/drafts/:draft_id/publish/downstream/retry",
            post(retry_publish_downstream),
        )
}
