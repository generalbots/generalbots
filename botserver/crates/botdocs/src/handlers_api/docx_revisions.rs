//! Tracked text revision API for DOCX documents (#4830).
//!
//! The server reconstructs pending revisions from the stored package, checks
//! the persisted review permissions for the caller's ACL role, binds the
//! authenticated editor as author and the server clock as date, reruns the
//! shared Rust rule and writes the resulting DOCX markup. A refused operation
//! never writes the body, metadata or package.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use botooxml::text_revision::{RevisionDecision, RevisionKind, RevisionView};
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::auth::DocUser;
use crate::access_control::Role;
use crate::collab_state::{
    read_record, Capability, CollabKey, DriveCollabStateStore,
};
use crate::docx_fidelity::revisions::{
    decide_revision, track_replacement, DecideRevisionRequest, RevisionError,
    TrackReplacementRequest,
};
use crate::state::DocState;
use crate::storage_docx_revisions::{
    apply_revision_document, load_revision_view_with_store, RevisionSaveError,
};
use crate::storage_docx_source::DriveDocxSourceStore;
use crate::storage::load_document_from_drive;
use crate::storage_docx_story::{meta_path, read_meta};
use crate::storage_save_version::stored_revision;

#[path = "docx_revisions_json.rs"]
mod projection;
use projection::view_json;

const DOCUMENT_PART: &str = "word/document.xml";

type ApiError = (StatusCode, Json<Value>);

fn bad_request(code: &str, message: &str) -> ApiError {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": message, "code": code })),
    )
}

fn not_found() -> ApiError {
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": "Document not found", "code": "docx_revision_document_not_found" })),
    )
}

fn denied() -> ApiError {
    (
        StatusCode::FORBIDDEN,
        Json(json!({
            "error": "Document not found or access denied",
            "code": "docs_acl_denied",
            "reason": "insufficient-role",
        })),
    )
}

fn validate_doc_id(doc_id: &str) -> Result<(), ApiError> {
    if doc_id.is_empty()
        || doc_id == "."
        || doc_id == ".."
        || doc_id == "current"
        || doc_id.contains(['/', '\\', '\0'])
        || doc_id.len() > 128
    {
        return Err(bad_request(
            "docx_revision_invalid_document_id",
            "A valid document id is required",
        ));
    }
    Ok(())
}

async fn resolve_review_scope(
    state: &DocState,
    user: &DocUser,
    doc_id: &str,
) -> Option<(String, Role)> {
    if load_document_from_drive(state, user.id(), doc_id)
        .await
        .ok()
        .flatten()
        .is_some()
    {
        return Some((user.id().to_string(), Role::Owner));
    }
    let (owner, role) = crate::handlers_api::export::export_acl::shared_owner_and_role(
        state, user, doc_id,
    )
    .await?;
    Some((owner, role.unwrap_or(Role::Viewer)))
}

async fn review_scope(
    state: &DocState,
    user: &DocUser,
    doc_id: &str,
    capability: Capability,
) -> Result<(String, Role), ApiError> {
    let Some((owner, role)) = resolve_review_scope(state, user, doc_id).await else {
        return Err(not_found());
    };
    let branch_id = DocState::tenant_uuid(&state.bucket_name).to_string();
    let Ok(key) = CollabKey::new(branch_id, owner.clone(), doc_id) else {
        return Err(not_found());
    };
    let store = DriveCollabStateStore::from_state(state);
    let record = match read_record(&store, &key).await {
        Ok(record) => record,
        Err(_) => {
            log::warn!("docs revisions: could not read review permissions for {doc_id}");
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "error": "Review permissions could not be read",
                    "code": "docx_revision_permissions_failed",
                })),
            ));
        }
    };
    if !record.permissions.matrix.allows(role, capability) {
        return Err(denied());
    }
    Ok((owner, role))
}

fn save_error(error: RevisionSaveError) -> ApiError {
    let code = error.code();
    match error {
        RevisionSaveError::VersionConflict(conflict) => (*conflict).into_response(),
        RevisionSaveError::DocumentNotFound | RevisionSaveError::MissingPackage => (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": "The document or its stored DOCX package was not found",
                "code": code,
            })),
        ),
        RevisionSaveError::DriveBound { bucket, key } => {
            log::debug!("docs revisions refused for drive-bound source {bucket}/{key}");
            (
                StatusCode::CONFLICT,
                Json(json!({
                    "error": "Revision edits apply only to DOCX packages stored in Docs",
                    "code": code,
                })),
            )
        }
        RevisionSaveError::Revision(RevisionError::ProtectedField) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": "The selection crosses a protected field", "code": code })),
        ),
        RevisionSaveError::Revision(RevisionError::UnsupportedMove) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": "Tracked moves are not supported", "code": code })),
        ),
        RevisionSaveError::Revision(RevisionError::OverlappingRevision) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": "Overlapping revisions are not supported", "code": code })),
        ),
        RevisionSaveError::Revision(RevisionError::RevisionNotFound) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "The tracked revision was not found", "code": code })),
        ),
        RevisionSaveError::Revision(RevisionError::Resolver(error)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": "The revision selection was refused", "code": code, "resolver_code": error.code() })),
        ),
        RevisionSaveError::Revision(_) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": "The revision edit was refused", "code": code })),
        ),
        RevisionSaveError::UnreadablePackage => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": "The stored DOCX package could not be read", "code": code })),
        ),
        RevisionSaveError::EditorZones => (
            StatusCode::CONFLICT,
            Json(json!({ "error": "Header/footer zones cannot be replaced by a revision edit", "code": code })),
        ),
        RevisionSaveError::Conversion(_) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": "The patched package could not be rendered", "code": code })),
        ),
        RevisionSaveError::Store(detail) => {
            log::warn!("docs revisions storage failed: {detail}");
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": "The document package could not be stored", "code": code })),
            )
        }
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct RevisionListQuery {
    #[serde(default)]
    pub view: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TrackDocxRevisionRequest {
    pub paragraph: usize,
    pub start: usize,
    pub end: usize,
    pub replacement: String,
    #[serde(default)]
    pub expected_version: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecideDocxRevisionRequest {
    pub revision_id: String,
    pub kind: String,
    pub decision: String,
    #[serde(default)]
    pub selection_start: Option<usize>,
    #[serde(default)]
    pub selection_end: Option<usize>,
    #[serde(default)]
    pub expected_version: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocxRevisionResponse {
    pub id: String,
    pub changed: bool,
    pub version: u64,
    pub previous_version: u64,
    pub revisions: Value,
}

async fn current_version(state: &DocState, owner: &str, doc_id: &str) -> u64 {
    let store = DriveDocxSourceStore::from_state(state);
    let meta = read_meta(&store, &meta_path(owner, doc_id)).await;
    stored_revision(&meta, true)
}

/// `GET /api/docs/:id/revisions` — pending revisions and the requested view.
pub async fn handle_get_docx_revisions(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Path(doc_id): Path<String>,
    Query(query): Query<RevisionListQuery>,
) -> Result<Json<Value>, ApiError> {
    validate_doc_id(&doc_id)?;
    let Some((owner, _role)) = resolve_review_scope(&state, &user, &doc_id).await else {
        return Err(not_found());
    };
    let view = match query.view.as_deref() {
        None | Some("") | Some("markup") => RevisionView::Markup,
        Some("original") => RevisionView::Original,
        Some("final") => RevisionView::Final,
        Some(_) => {
            return Err(bad_request(
                "docx_revision_invalid_view",
                "view must be markup, original or final",
            ))
        }
    };
    let store = DriveDocxSourceStore::from_state(&state);
    let document = load_revision_view_with_store(&store, &owner, &doc_id, view)
        .await
        .map_err(save_error)?;
    let version = current_version(&state, &owner, &doc_id).await;
    Ok(Json(json!({
        "id": doc_id,
        "view": view.as_str(),
        "version": version,
        "revisions": view_json(&document),
    })))
}

/// `POST /api/docs/:id/revisions/track` — track one replacement, binding the
/// authenticated editor and server time.
pub async fn handle_track_docx_revision(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Path(doc_id): Path<String>,
    Json(req): Json<TrackDocxRevisionRequest>,
) -> Result<Json<DocxRevisionResponse>, ApiError> {
    validate_doc_id(&doc_id)?;
    if req.replacement.len() > 8192 {
        return Err(bad_request(
            "docx_revision_replacement_too_large",
            "The replacement is too large",
        ));
    }
    let (owner, _role) = review_scope(&state, &user, &doc_id, Capability::Edit).await?;
    let author = user.display_name().to_string();
    let date = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    let receipt = apply_revision_document(
        &state,
        &owner,
        &doc_id,
        req.expected_version,
        |xml| {
            track_replacement(
                xml,
                &TrackReplacementRequest {
                    part: DOCUMENT_PART,
                    paragraph: req.paragraph,
                    start: req.start,
                    end: req.end,
                    replacement: &req.replacement,
                    author: &author,
                    date: &date,
                },
            )
        },
    )
    .await
    .map_err(save_error)?;
    let store = DriveDocxSourceStore::from_state(&state);
    let revisions = load_revision_view_with_store(&store, &owner, &doc_id, RevisionView::Markup)
        .await
        .map_err(save_error)?;
    Ok(Json(DocxRevisionResponse {
        id: doc_id,
        changed: receipt.changed,
        version: receipt.version,
        previous_version: receipt.previous_version,
        revisions: view_json(&revisions),
    }))
}

/// `POST /api/docs/:id/revisions/decide` — accept or reject one revision.
pub async fn handle_decide_docx_revision(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Path(doc_id): Path<String>,
    Json(req): Json<DecideDocxRevisionRequest>,
) -> Result<Json<DocxRevisionResponse>, ApiError> {
    validate_doc_id(&doc_id)?;
    let kind = RevisionKind::parse(req.kind.trim()).ok_or_else(|| {
        bad_request(
            "docx_revision_invalid_kind",
            "kind must be insert or delete",
        )
    })?;
    let decision = RevisionDecision::parse(req.decision.trim()).ok_or_else(|| {
        bad_request(
            "docx_revision_invalid_decision",
            "decision must be accept or reject",
        )
    })?;
    let revision_id = req.revision_id.trim().to_string();
    if revision_id.is_empty() || revision_id.len() > 128 {
        return Err(bad_request(
            "docx_revision_invalid_id",
            "revision_id is required",
        ));
    }
    let (owner, _role) = review_scope(&state, &user, &doc_id, Capability::Review).await?;
    let receipt = apply_revision_document(
        &state,
        &owner,
        &doc_id,
        req.expected_version,
        |xml| {
            decide_revision(
                xml,
                &DecideRevisionRequest {
                    part: DOCUMENT_PART,
                    revision_id: &revision_id,
                    kind,
                    decision,
                    selection_start: req.selection_start,
                    selection_end: req.selection_end,
                },
            )
        },
    )
    .await
    .map_err(save_error)?;
    let store = DriveDocxSourceStore::from_state(&state);
    let revisions = load_revision_view_with_store(&store, &owner, &doc_id, RevisionView::Markup)
        .await
        .map_err(save_error)?;
    Ok(Json(DocxRevisionResponse {
        id: doc_id,
        changed: receipt.changed,
        version: receipt.version,
        previous_version: receipt.previous_version,
        revisions: view_json(&revisions),
    }))
}

#[cfg(test)]
#[path = "docx_revisions_tests.rs"]
mod tests;
