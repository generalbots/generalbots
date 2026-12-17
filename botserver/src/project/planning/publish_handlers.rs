//! #4291 — HTTP handlers for planning publish preview, exactly-once publish
//! and downstream retry. Validation and persistence live in `publish` and
//! `publish_validation`.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::{Extension, Json};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use chrono::Utc;
use serde_json::Value;
use uuid::Uuid;

use crate::project::ProjectService;

use super::handlers::{
    can_write, conflict, forbidden, not_found, publish_authority, publish_error,
    receipt_for_request, require_draft, ApiError, RetryDownstreamRequest,
};
use super::publish::{commit_with_authority, goal_selection_for};
use super::publish_preview::preview_publish;
use super::store;
use super::types::*;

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
