//! `POST /api/docs/docx/story-patch` (#4681 / #4792).
//!
//! Story-scoped DOCX save route: the caller names an explicit story part and
//! `w14:paraId`, the handler authorizes the document through the same owner /
//! shared-edit namespace resolution as the normal save, and the storage service
//! patches only that paragraph in the stored package. Every other package part
//! is preserved byte-for-byte and every refusal is typed; legacy whole-document
//! save routes are untouched.

use crate::auth::DocUser;
use crate::docx_fidelity::StoryMapError;
use crate::docx_patch::{DocxPatchReport, StoryPatchError};
use crate::handlers_api::admission::admit;
use crate::state::DocState;
use crate::storage_docx_source::{DocxSourceStore, DriveDocxSourceStore};
use crate::storage_docx_story::{self, DocxStorySaveError};
use axum::{
    extract::State,
    http::StatusCode,
    Json,
};
use botcore::WorkClass;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;

/// Body of `POST /api/docs/docx/story-patch`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocxStoryPatchRequest {
    /// Document id stored in the resolved owner namespace.
    #[serde(alias = "doc_id")]
    pub id: String,
    /// Explicit story part, e.g. `word/document.xml` or `word/header1.xml`.
    pub part: String,
    /// `w14:paraId` of the one paragraph to patch inside that story.
    #[serde(alias = "paraId")]
    pub para_id: String,
    /// Replacement plain single-line paragraph text.
    pub text: String,
    /// Optional optimistic concurrency, matching the normal Docs save contract.
    #[serde(default)]
    pub expected_version: Option<u64>,
}

/// Result of one successful story-scoped package save.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocxStoryPatchResponse {
    pub id: String,
    pub part: String,
    pub para_id: String,
    pub changed: bool,
    pub version: u64,
    pub previous_version: u64,
    pub docx_patch: DocxPatchReport,
}

pub(crate) fn bad_request(code: &str, error: &str) -> (StatusCode, Json<Value>) {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": error, "code": code })),
    )
}

pub(crate) fn validate_doc_id(doc_id: &str) -> Result<(), (StatusCode, Json<Value>)> {
    if doc_id.is_empty()
        || doc_id == "."
        || doc_id == ".."
        || doc_id.contains(['/', '\\', '\0'])
    {
        return Err(bad_request(
            "docx_story_invalid_document_id",
            "A valid document id is required",
        ));
    }
    Ok(())
}

fn error_response(error: DocxStorySaveError) -> (StatusCode, Json<Value>) {
    let code = error.code();
    match error {
        DocxStorySaveError::DocumentNotFound => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Document not found", "code": code })),
        ),
        DocxStorySaveError::MissingPackage => (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": "The document has no stored DOCX package",
                "code": code,
            })),
        ),
        DocxStorySaveError::VersionConflict(conflict) => (*conflict).into_response(),
        DocxStorySaveError::DriveBound { bucket, key } => {
            log::debug!("docs story patch refused for drive-bound source {bucket}/{key}");
            (
                StatusCode::CONFLICT,
                Json(json!({
                    "error": "Story-scoped edits only apply to DOCX packages stored in Docs; save this Drive-linked document through the normal save route",
                    "code": code,
                })),
            )
        }
        DocxStorySaveError::Target(StoryPatchError::Story(StoryMapError::UnresolvableStory(_))) => (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": "The requested story paragraph was not found",
                "code": code,
            })),
        ),
        DocxStorySaveError::Target(StoryPatchError::Story(
            StoryMapError::AmbiguousParagraphId(_),
        )) => (
            StatusCode::CONFLICT,
            Json(json!({
                "error": "The requested story paragraph id is ambiguous",
                "code": code,
            })),
        ),
        DocxStorySaveError::Target(StoryPatchError::UnsupportedTarget(_)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "error": "The requested story edit is not supported",
                "code": code,
            })),
        ),
        DocxStorySaveError::Target(StoryPatchError::Package(detail)) => {
            log::warn!("docs story patch: stored package unreadable: {detail}");
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({
                    "error": "The stored DOCX package could not be read",
                    "code": code,
                })),
            )
        }
        DocxStorySaveError::Target(StoryPatchError::PackageIntegrity(detail)) => {
            log::warn!("docs story patch: package integrity refusal: {detail}");
            (
                StatusCode::CONFLICT,
                Json(json!({
                    "error": "The story edit would change parts outside the target",
                    "code": code,
                })),
            )
        }
        DocxStorySaveError::Refused(report) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "error": "The story edit could not be applied without losing structure",
                "code": code,
                "docx_patch": report,
            })),
        ),
        DocxStorySaveError::Conversion(detail) => {
            log::warn!("docs story patch: patched package conversion failed: {detail}");
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({
                    "error": "The patched DOCX package could not be rendered",
                    "code": code,
                })),
            )
        }
        DocxStorySaveError::Store(detail) => {
            log::warn!("docs story patch: storage failed: {detail}");
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({
                    "error": "The document package could not be stored",
                    "code": code,
                })),
            )
        }
    }
}

/// `POST /api/docs/docx/story-patch` — patch one explicit story paragraph in
/// the stored DOCX package of a document the caller may write.
pub async fn handle_patch_docx_story(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Json(req): Json<DocxStoryPatchRequest>,
) -> Result<Json<DocxStoryPatchResponse>, (StatusCode, Json<Value>)> {
    if let Some(store) = state.story_store_override.as_deref() {
        return handle_patch_docx_story_with_store(&state, user, req, store).await;
    }
    let store = DriveDocxSourceStore::from_state(&state);
    handle_patch_docx_story_with_store(&state, user, req, &store).await
}

/// Handler body with an injected source store; production always passes the
/// Drive-backed store from `DocState`, tests pass an in-memory one.
async fn handle_patch_docx_story_with_store(
    state: &Arc<DocState>,
    user: DocUser,
    req: DocxStoryPatchRequest,
    store: &dyn DocxSourceStore,
) -> Result<Json<DocxStoryPatchResponse>, (StatusCode, Json<Value>)> {
    let doc_id = req.id.trim();
    super::crud::reject_current_doc_id(Some(doc_id))?;
    validate_doc_id(doc_id)?;
    let part = req.part.trim();
    let para_id = req.para_id.trim();
    if part.is_empty() || para_id.is_empty() {
        return Err(bad_request(
            "docx_story_target_required",
            "part and para_id are required",
        ));
    }
    // #3010/#3014 — same owner/shared-edit resolution as the normal save. An
    // unauthorized caller never reaches the storage service or the bucket.
    let state_ref: &DocState = state.as_ref();
    let Some(namespace) = super::crud::save_namespace(state_ref, &user, doc_id).await else {
        return Err(super::export::export_acl::write_denied(
            super::export::export_acl::shared_write_role(state_ref, &user, doc_id)
                .unwrap_or(crate::access_control::Role::Viewer),
        ));
    };
    // #4721 — release gate before admission, storage writes or history hooks.
    super::release_write_gate::enforce_docs_story_patch(state_ref)?;
    let payload_bytes = (doc_id.len() as u64)
        .saturating_add(part.len() as u64)
        .saturating_add(para_id.len() as u64)
        .saturating_add(req.text.len() as u64);
    let permit = admit(WorkClass::OfficeJsonSave, payload_bytes, Some(user.id())).await?;
    log::debug!("docs story patch admitted: {}", permit.class().as_str());

    let receipt = storage_docx_story::patch_story_with_store(
        state_ref,
        store,
        &namespace,
        doc_id,
        part,
        para_id,
        &req.text,
        req.expected_version,
    )
    .await
    .map_err(error_response)?;

    if receipt.changed {
        super::history::capture_snapshot_for_owner(
            state,
            &namespace,
            doc_id,
            &receipt.title,
            &receipt.content,
            receipt.version,
        )
        .await;
        match crate::storage::load_document_from_drive(state_ref, &namespace, doc_id).await {
            Ok(Some(document)) => state.project_to_kb_classified(
                &namespace,
                doc_id,
                &receipt.title,
                &receipt.content,
                document.classification.as_ref(),
            ),
            Ok(None) => state.remove_from_kb(doc_id),
            Err(error) => {
                log::warn!("docs story patch skipped KB projection for {doc_id}: {error}");
                state.remove_from_kb(doc_id);
            }
        }
        crate::scale_outbox::publish_document_saved(
            state.pool.as_ref(),
            &namespace,
            doc_id,
            &receipt.title,
            receipt.content.len() as u64,
            Some(&receipt.version.to_string()),
        );
    }

    Ok(Json(DocxStoryPatchResponse {
        id: doc_id.to_string(),
        part: part.to_string(),
        para_id: para_id.to_string(),
        changed: receipt.changed,
        version: receipt.version,
        previous_version: receipt.previous_version,
        docx_patch: receipt.report,
    }))
}

#[cfg(test)]
#[path = "docx_story_handler_test_support.rs"]
pub(crate) mod test_support;
#[cfg(test)]
#[path = "docx_story_handler_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "docx_story_handler_roundtrip_tests.rs"]
mod roundtrip_tests;
#[cfg(test)]
#[path = "docx_story_release_gate_tests.rs"]
mod release_gate_tests;
#[cfg(test)]
#[path = "docx_story_router_tests.rs"]
mod router_tests;
