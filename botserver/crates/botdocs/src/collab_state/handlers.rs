//! #3209 — HTTP surface for the persisted co-editing state.
//!
//! Routes (all Docs-scoped, so `DocUser` is mandatory and `401` when the
//! caller has no verified identity):
//!
//! * `GET  /api/docs/:id/collab`       — model + review + permissions
//! * `GET  /api/docs/:id/model`        — structured model with its version
//! * `PUT  /api/docs/:id/model`        — `{base_version, model}`; 409 when stale
//! * `POST /api/docs/:id/model/replace` — typed block edit, safely rebased
//! * `GET  /api/docs/:id/review`       — status, reviewer, comment, allowed next
//! * `POST /api/docs/:id/review`       — `{from, to, base_version, comment}`
//! * `POST /api/docs/:id/review/replay` — `{to, comment}`; #3210 offline merge
//! * `GET  /api/docs/:id/permissions`  — the per-role matrix with its version
//! * `PUT  /api/docs/:id/permissions`  — `{base_version, matrix}`
//!
//! Role resolution reuses the existing Docs ACL: a document in the caller's own
//! namespace makes the caller `owner`; a shared document resolves through the
//! `resource_permissions` grants. A document the caller cannot see at all is a
//! 404, so a PUT can never create state for somebody else's document id.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use std::sync::Arc;

use crate::access_control::Role;
use crate::auth::DocUser;
use crate::handlers_api::export::export_acl::{shared_owner_namespace, shared_write_role};
use crate::state::DocState;
use crate::storage::load_document_from_drive;

use super::model::{CollabError, CollabKey, CollabRecord};
use super::operations::{put_model, put_permissions, replace_block, transition_review};
use super::permissions::{role_key, PermissionsMatrix};
use super::replay::replay_review;
use super::review::ReviewStatus;
use super::store::{read_record, DriveCollabStateStore};

/// Who is asking and where the document body (and its sidecar) lives.
#[derive(Debug, Clone)]
struct Scope {
    owner: String,
    role: Role,
}

type ApiError = (StatusCode, Json<serde_json::Value>);

fn not_found() -> ApiError {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "error": "Document not found" })),
    )
}

/// Resolves the owner namespace and the caller's role on `doc_id`.
///
/// Fail-closed: the document body must exist in the caller's namespace or in a
/// namespace they hold a grant on; otherwise this is a 404 and no state is
/// written.
async fn resolve_scope(
    state: &DocState,
    user: &DocUser,
    doc_id: &str,
) -> Result<Scope, ApiError> {
    let own = load_document_from_drive(state, user.id(), doc_id)
        .await
        .ok()
        .flatten();
    if own.is_some() {
        return Ok(Scope {
            owner: user.id().to_string(),
            role: Role::Owner,
        });
    }
    if let Some(owner) = shared_owner_namespace(state, user, doc_id).await {
        let shared = load_document_from_drive(state, &owner, doc_id)
            .await
            .ok()
            .flatten();
        if shared.is_some() {
            let role = shared_write_role(state, user, doc_id).unwrap_or(Role::Viewer);
            return Ok(Scope { owner, role });
        }
    }
    Err(not_found())
}

fn collab_key(state: &DocState, owner: &str, doc_id: &str) -> Result<CollabKey, ApiError> {
    let branch_id = DocState::tenant_uuid(&state.bucket_name).to_string();
    CollabKey::new(branch_id, owner, doc_id).map_err(collab_error)
}

pub(super) fn collab_error(error: CollabError) -> ApiError {
    match error {
        CollabError::InvalidDocumentId => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "invalid document id",
                "code": "invalid_document_id"
            })),
        ),
        CollabError::InvalidModel => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "the document model must be a JSON object",
                "code": "invalid_model"
            })),
        ),
        CollabError::ModelTooLarge => (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(serde_json::json!({
                "error": "the document model exceeds the size limit",
                "code": "model_too_large"
            })),
        ),
        CollabError::InvalidTransition { from, to } => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "review transition is not allowed",
                "code": "invalid_transition",
                "from": from,
                "to": to
            })),
        ),
        CollabError::NotPermitted(capability) => (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "the caller's role lacks this capability",
                "code": "forbidden",
                "capability": capability
            })),
        ),
        CollabError::StaleVersion { current_version } => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "stale base_version",
                "code": "stale_version",
                "current_version": current_version
            })),
        ),
        CollabError::OperationConflict {
            kind,
            current_version,
            block_id,
            current_text,
            base_text,
            proposed_text,
        } => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "typed edit could not be rebased safely",
                "code": "operation_conflict",
                "kind": kind,
                "current_version": current_version,
                "block_id": block_id,
                "current_text": current_text,
                "base_text": base_text,
                "proposed_text": proposed_text
            })),
        ),
        CollabError::OperationIdReuse { operation_id } => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "operation id was already used with a different payload",
                "code": "operation_id_reuse",
                "operation_id": operation_id
            })),
        ),
        CollabError::Store(message) => {
            log::warn!("docs collab state: {message}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                        &message,
                        "botdocs::collab_state",
                        None
                    )
                })),
            )
        }
    }
}

fn model_view(record: &CollabRecord) -> serde_json::Value {
    serde_json::json!({
        "document_id": record.document_id,
        "branch_id": record.branch_id,
        "version": record.model.version,
        "model": record.model.model,
        "updated_at": record.model.updated_at,
        "updated_by": record.model.updated_by
    })
}

fn review_view(record: &CollabRecord) -> serde_json::Value {
    serde_json::json!({
        "document_id": record.document_id,
        "branch_id": record.branch_id,
        "status": record.review.status.as_str(),
        "version": record.review.version,
        "reviewer": record.review.reviewer,
        "comment": record.review.comment,
        "updated_at": record.review.updated_at,
        "updated_by": record.review.updated_by,
        "allowed_next": record.review.status.next_statuses()
    })
}

fn permissions_view(record: &CollabRecord) -> serde_json::Value {
    serde_json::json!({
        "document_id": record.document_id,
        "branch_id": record.branch_id,
        "version": record.permissions.version,
        "matrix": record.permissions.matrix,
        "updated_at": record.permissions.updated_at,
        "updated_by": record.permissions.updated_by
    })
}

/// `GET /api/docs/:id/collab` — everything the editor needs after a load.
pub async fn handle_get_collab(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Path(doc_id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let scope = resolve_scope(&state, &user, &doc_id).await?;
    let key = collab_key(&state, &scope.owner, &doc_id)?;
    let store = DriveCollabStateStore::from_state(&state);
    let record = read_record(&store, &key).await.map_err(collab_error)?;
    Ok(Json(serde_json::json!({
        "document_id": record.document_id,
        "branch_id": record.branch_id,
        "role": role_key(scope.role),
        "model": model_view(&record),
        "review": review_view(&record),
        "permissions": permissions_view(&record)
    })))
}

/// `GET /api/docs/:id/model`.
pub async fn handle_get_model(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Path(doc_id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let scope = resolve_scope(&state, &user, &doc_id).await?;
    let key = collab_key(&state, &scope.owner, &doc_id)?;
    let store = DriveCollabStateStore::from_state(&state);
    let record = read_record(&store, &key).await.map_err(collab_error)?;
    Ok(Json(model_view(&record)))
}

/// Body of `PUT /api/docs/:id/model`.
#[derive(Debug, serde::Deserialize)]
pub struct PutModelBody {
    /// Version the caller read; a mismatch is a 409.
    #[serde(default)]
    pub base_version: i64,
    /// Structured model produced by the editor.
    pub model: serde_json::Value,
}

/// `PUT /api/docs/:id/model`.
pub async fn handle_put_model(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Path(doc_id): Path<String>,
    Json(body): Json<PutModelBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let scope = resolve_scope(&state, &user, &doc_id).await?;
    let key = collab_key(&state, &scope.owner, &doc_id)?;
    let store = DriveCollabStateStore::from_state(&state);
    let record = put_model(
        &store,
        &key,
        body.base_version,
        body.model,
        user.display_name(),
        scope.role,
        chrono::Utc::now(),
    )
    .await
    .map_err(collab_error)?;
    Ok(Json(model_view(&record)))
}

/// Body of `POST /api/docs/:id/model/replace`.
#[derive(Debug, serde::Deserialize)]
pub struct ReplaceBlockBody {
    pub base_version: i64,
    pub operation_id: String,
    pub block_id: String,
    pub base_text: String,
    pub replacement: String,
}

/// Applies one stable block replacement. Different blocks rebase; the same
/// block (or a deleted target) returns a structured 409 and preserves both the
/// server document and the caller's draft in the response.
pub async fn handle_replace_block(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Path(doc_id): Path<String>,
    Json(body): Json<ReplaceBlockBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let scope = resolve_scope(&state, &user, &doc_id).await?;
    let key = collab_key(&state, &scope.owner, &doc_id)?;
    let store = DriveCollabStateStore::from_state(&state);
    let record = replace_block(
        &store,
        &key,
        body.base_version,
        &body.operation_id,
        &body.block_id,
        &body.base_text,
        &body.replacement,
        user.display_name(),
        scope.role,
        chrono::Utc::now(),
    )
    .await
    .map_err(collab_error)?;
    Ok(Json(model_view(&record)))
}

/// `GET /api/docs/:id/review`.
pub async fn handle_get_review(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Path(doc_id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let scope = resolve_scope(&state, &user, &doc_id).await?;
    let key = collab_key(&state, &scope.owner, &doc_id)?;
    let store = DriveCollabStateStore::from_state(&state);
    let record = read_record(&store, &key).await.map_err(collab_error)?;
    Ok(Json(review_view(&record)))
}

/// Body of `POST /api/docs/:id/review`.
#[derive(Debug, serde::Deserialize)]
pub struct ReviewTransitionBody {
    /// Status the caller believes the document is in.
    pub from: String,
    /// Status to move to; the allowed-transition table decides.
    pub to: String,
    /// Review version the caller read.
    #[serde(default)]
    pub base_version: i64,
    #[serde(default)]
    pub comment: String,
}

/// `POST /api/docs/:id/review`.
pub async fn handle_post_review(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Path(doc_id): Path<String>,
    Json(body): Json<ReviewTransitionBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let scope = resolve_scope(&state, &user, &doc_id).await?;
    let key = collab_key(&state, &scope.owner, &doc_id)?;
    let store = DriveCollabStateStore::from_state(&state);
    let record = transition_review(
        &store,
        &key,
        &body.from,
        &body.to,
        body.base_version,
        user.display_name(),
        &body.comment,
        scope.role,
        chrono::Utc::now(),
    )
    .await
    .map_err(collab_error)?;
    Ok(Json(review_view(&record)))
}

/// Body of `POST /api/docs/:id/review/replay`.
#[derive(Debug, serde::Deserialize)]
pub struct ReviewReplayBody {
    /// Status the queued decision wanted. The server rebases from whatever the
    /// document is in now, so no `from` and no `base_version` are sent — those
    /// would be stale by construction on a reconnecting client.
    pub to: String,
    #[serde(default)]
    pub comment: String,
}

/// `POST /api/docs/:id/review/replay` — #3210, the offline merge path.
///
/// Unlike `POST /api/docs/:id/review`, this endpoint answers `200` when the
/// decision could not be rebased (`applied: false`, a stable `code`), because
/// "your queued decision is not reachable from the current status" is a merge
/// outcome the client must show, not a transport failure. Authorization and
/// storage failures stay real errors: a 403 means the role lost the capability,
/// and the intent must not be dropped as if it were a conflict.
pub async fn handle_post_replay(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Path(doc_id): Path<String>,
    Json(body): Json<ReviewReplayBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let scope = resolve_scope(&state, &user, &doc_id).await?;
    let key = collab_key(&state, &scope.owner, &doc_id)?;
    let store = DriveCollabStateStore::from_state(&state);
    let outcome = replay_review(
        &store,
        &key,
        &body.to,
        &body.comment,
        user.display_name(),
        scope.role,
        chrono::Utc::now(),
    )
    .await
    .map_err(collab_error)?;
    let mut view = review_view(&outcome.record);
    if let Some(object) = view.as_object_mut() {
        object.insert("applied".to_string(), serde_json::json!(outcome.applied()));
        object.insert("code".to_string(), serde_json::json!(outcome.code.as_str()));
        object.insert(
            "comment_kept_from".to_string(),
            serde_json::json!(outcome.comment_kept_from),
        );
    }
    Ok(Json(view))
}

/// `GET /api/docs/:id/permissions`.
pub async fn handle_get_permissions(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Path(doc_id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let scope = resolve_scope(&state, &user, &doc_id).await?;
    let key = collab_key(&state, &scope.owner, &doc_id)?;
    let store = DriveCollabStateStore::from_state(&state);
    let record = read_record(&store, &key).await.map_err(collab_error)?;
    Ok(Json(permissions_view(&record)))
}

/// Body of `PUT /api/docs/:id/permissions`.
#[derive(Debug, serde::Deserialize)]
pub struct PutPermissionsBody {
    #[serde(default)]
    pub base_version: i64,
    pub matrix: PermissionsMatrix,
}

/// `PUT /api/docs/:id/permissions`.
pub async fn handle_put_permissions(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Path(doc_id): Path<String>,
    Json(body): Json<PutPermissionsBody>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let scope = resolve_scope(&state, &user, &doc_id).await?;
    let key = collab_key(&state, &scope.owner, &doc_id)?;
    let store = DriveCollabStateStore::from_state(&state);
    let record = put_permissions(
        &store,
        &key,
        body.base_version,
        body.matrix,
        user.display_name(),
        scope.role,
        chrono::Utc::now(),
    )
    .await
    .map_err(collab_error)?;
    Ok(Json(permissions_view(&record)))
}

/// The wire words the review panel needs, exposed for callers building a UI
/// hint without an extra round-trip on a static page.
#[must_use]
pub fn review_statuses() -> Vec<&'static str> {
    [
        ReviewStatus::Draft,
        ReviewStatus::InReview,
        ReviewStatus::ChangesRequested,
        ReviewStatus::Approved,
        ReviewStatus::SignedOff,
    ]
    .iter()
    .map(|status| status.as_str())
    .collect()
}
