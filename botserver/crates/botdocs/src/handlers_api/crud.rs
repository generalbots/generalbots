use crate::auth::DocUser;
use crate::handlers_api::admission::admit;
use crate::state::DocState;
use crate::storage::{
    create_document_with, create_new_document, delete_document_from_drive,
    load_document_from_drive, save_with_write_back, DocxRegenerate, SaveBackRequest,
};
use crate::types::{CreateDocumentRequest, DocsSaveRequest, DocsSaveResponse, Document};

#[path = "crud_classification.rs"]
pub mod crud_classification;
pub use crud_classification::{handle_set_classification, SetClassificationRequest};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use botcore::WorkClass;
use std::sync::Arc;
use uuid::Uuid;

pub(crate) fn reject_current_doc_id(id: Option<&str>) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if id == Some("current") {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "Document id 'current' is reserved and cannot be persisted"
            })),
        ));
    }
    Ok(())
}

/// #2530 — byte estimate of an already-deserialized save body. Re-serializing
/// just to measure it would allocate the buffer the gate exists to bound.
fn save_payload_bytes(content: &str, title: &str, mode: Option<&str>) -> u64 {
    (content.len() as u64)
        .saturating_add(title.len() as u64)
        .saturating_add(mode.map_or(0, str::len) as u64)
}

/// The namespace a save must write to (#3010, #3014).
///
/// A document the caller already owns writes to their own namespace. A
/// document shared with the caller writes to the owner's namespace — but only
/// when the caller's grant carries the edit capability. A commenter or a
/// viewer gets `None` and the handler refuses the write: silently writing a
/// divergent private copy is not acceptable either, because two
/// collaborators would then edit two different bodies of one document.
pub(crate) async fn save_namespace(state: &DocState, user: &DocUser, doc_id: &str) -> Option<String> {
    let user_id = user.id().to_string();
    if load_document_from_drive(state, &user_id, doc_id)
        .await
        .ok()
        .flatten()
        .is_some()
    {
        return Some(user_id);
    }
    let role = super::export::export_acl::shared_write_role(state, user, doc_id)?;
    if role.satisfies(crate::access_control::Action::Edit) {
        super::export::export_acl::shared_owner_namespace(state, user, doc_id)
    } else {
        None
    }
}

/// Resolution of the title stored with a save. The editor autosave sends only
/// `{id, content}`; an empty title must keep the existing one instead of
/// renaming the document to "Untitled Document" on every keystroke.
async fn effective_title(state: &DocState, user_id: &str, doc_id: &str, requested: &str) -> String {
    if !requested.trim().is_empty() {
        return requested.to_string();
    }
    match load_document_from_drive(state, user_id, doc_id).await {
        Ok(Some(doc)) if !doc.title.trim().is_empty() => doc.title,
        // #3014 — a body-only autosave must not downgrade the stored title
        // just because the read failed or was slow: hand the storage layer
        // an empty title so it keeps the sidecar's value.
        _ => String::new(),
    }
}

/// Resolution of the body stored with a save. `append` keeps the existing body
/// and adds the new content after it; any other mode replaces it (#2143).
async fn effective_content(
    state: &DocState,
    user_id: &str,
    doc_id: &str,
    requested: &str,
    mode: Option<&str>,
) -> String {
    if mode != Some("append") {
        return requested.to_string();
    }
    match load_document_from_drive(state, user_id, doc_id).await {
        Ok(Some(doc)) => format!("{}{}", doc.content, requested),
        _ => requested.to_string(),
    }
}

pub async fn handle_docs_save(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Json(req): Json<DocsSaveRequest>,
) -> Result<Json<DocsSaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    reject_current_doc_id(req.id.as_deref())?;
    let user_id = user.id().to_string();
    // #2530 — admit before resolving/appending the old body.
    let payload_bytes = save_payload_bytes(&req.content, &req.title, req.mode.as_deref());
    let permit = admit(WorkClass::OfficeJsonSave, payload_bytes, Some(&user_id)).await?;
    log::debug!("docs save admitted: {}", permit.class().as_str());
    let doc_id = req.id.clone().unwrap_or_else(|| Uuid::new_v4().to_string());
    // #3010/#3014 — a collaborator writes the shared body in the owner's
    // namespace only when their grant allows it; a commenter or viewer is
    // refused rather than rewriting the owner's document.
    let Some(namespace) = save_namespace(&state, &user, &doc_id).await else {
        return Err(super::export::export_acl::write_denied(
            super::export::export_acl::shared_write_role(&state, &user, &doc_id)
                .unwrap_or(crate::access_control::Role::Viewer),
        ));
    };
    let title = effective_title(&state, &namespace, &doc_id, &req.title).await;
    let content =
        effective_content(&state, &namespace, &doc_id, &req.content, req.mode.as_deref()).await;

    // #1138: archive the previous version before overwriting it.
    super::history::capture_snapshot(&state, &doc_id, &title, &content).await;

    // #3718 — validate the classification before the body is written so a bad
    // classifier cannot leave a saved body with a rejected metadata update.
    if let Some(value) = req.classification.as_ref() {
        botsecurity_core::artifact_classification::Classification::from_metadata(value).map_err(
            |error| {
                (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(serde_json::json!({
                        "error": error.to_string(),
                        "code": error.code(),
                    })),
                )
            },
        )?;
    }
    // #3267 — the save always writes the Docs copy; a document opened from
    // Drive also writes the opened object back in place, and the response names
    // exactly which of the two changed.
    let response = save_with_write_back(
        &state,
        &namespace,
        &doc_id,
        &SaveBackRequest {
            content: &content,
            title: &title,
            overwrite: req.overwrite,
            requested: req.drive_source.as_ref(),
            regenerate: DocxRegenerate::from(req.allow_regenerate),
            // #3710 — absent keeps the historical unconditional write.
            expected_version: req.expected_version,
        },
    )
    .await?;
    if let Some(value) = req.classification.as_ref() {
        crate::storage::set_document_classification(&state, &namespace, &doc_id, value)
            .await
            .map_err(|error| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({
                        "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                            &error,
                            "botdocs::crud::classification",
                            None
                        ),
                        "code": "docs_classification_not_persisted",
                    })),
                )
            })?;
    }
    state.project_to_kb(&namespace, &doc_id, &title, &content);
    crate::scale_outbox::publish_document_saved(
        state.pool.as_ref(),
        &namespace,
        &doc_id,
        &title,
        response.new_size.unwrap_or(content.len() as u64),
        response.new_version.as_deref(),
    );

    Ok(Json(response))
}

pub async fn handle_docs_get_by_id(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Path(doc_id): Path<String>,
) -> Result<Json<Document>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = user.id().to_string();

    match load_document_from_drive(&state, &user_id, &doc_id).await {
        Ok(Some(doc)) => {
            // Seed undo history with the loaded version so a later in-editor
            // transformation (e.g. translate) is undoable in one step.
            super::history::capture_snapshot(&state, &doc.id, &doc.title, &doc.content).await;
            Ok(Json(doc))
        }
        Ok(None) => {
            // #3014 — a granted collaborator reads the document from the
            // owner's namespace, never from a widened path of their own.
            if let Some(owner_id) =
                super::export::export_acl::shared_owner_namespace(&state, &user, &doc_id)
            {
                if let Ok(Some(doc)) = load_document_from_drive(&state, &owner_id, &doc_id).await {
                    super::history::capture_snapshot(&state, &doc.id, &doc.title, &doc.content)
                        .await;
                    return Ok(Json(doc));
                }
            }
            Err((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "Document not found" })),
            ))
        }
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botdocs::crud", None)}),
            ),
        )),
    }
}

pub async fn handle_new_document(
    user: DocUser,
) -> Result<Json<Document>, (StatusCode, Json<serde_json::Value>)> {
    Ok(Json(create_new_document(user.id())))
}

/// `POST /api/docs/new` — create a document from `{title, content}` and return
/// it with the id the deep link opens (#2143).
pub async fn handle_create_document(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Json(req): Json<CreateDocumentRequest>,
) -> Result<Json<Document>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = user.id().to_string();
    // #2530 — creation is a JSON save too; admit before materializing the body.
    let content = req.content.as_deref().unwrap_or("");
    let title = req.title.as_deref().unwrap_or("");
    let payload_bytes = save_payload_bytes(content, title, None);
    let permit = admit(WorkClass::OfficeJsonSave, payload_bytes, Some(&user_id)).await?;
    log::debug!("docs create admitted: {}", permit.class().as_str());
    let doc = create_document_with(&user_id, req.title.as_deref(), req.content.as_deref());

    // #3718 — persist the whole document, not just title/body, so the
    // classification created with it reaches the sidecar.
    if let Err(e) = crate::storage::save_document(&state, &user_id, &doc).await {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botdocs::crud", None)}),
            ),
        ));
    }
    state.project_to_kb(&user_id, &doc.id, &doc.title, &doc.content);
    crate::scale_outbox::publish_document_saved(
        state.pool.as_ref(),
        &user_id,
        &doc.id,
        &doc.title,
        doc.content.len() as u64,
        None,
    );

    Ok(Json(doc))
}

pub async fn handle_get_document(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Query(query): Query<crate::types::LoadQuery>,
) -> Result<Json<Document>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = user.id().to_string();

    let doc_id = query.id.ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Document ID required" })),
        )
    })?;

    match load_document_from_drive(&state, &user_id, &doc_id).await {
        Ok(Some(doc)) => {
            super::history::capture_snapshot(&state, &doc.id, &doc.title, &doc.content).await;
            Ok(Json(doc))
        }
        Ok(None) => {
            // #3010 — a granted collaborator reads the document from the
            // owner's namespace, never from a widened path of their own. The
            // ACL resolver answers only with an explicit grant; without one
            // this stays the historical 404.
            if let Some(owner_id) =
                super::export::export_acl::shared_owner_namespace(&state, &user, &doc_id)
            {
                if let Ok(Some(doc)) = load_document_from_drive(&state, &owner_id, &doc_id).await {
                    super::history::capture_snapshot(&state, &doc.id, &doc.title, &doc.content)
                        .await;
                    return Ok(Json(doc));
                }
            }
            Err((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "Document not found" })),
            ))
        }
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botdocs::crud", None)}),
            ),
        )),
    }
}

pub async fn handle_save_document(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Json(req): Json<DocsSaveRequest>,
) -> Result<Json<DocsSaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    reject_current_doc_id(req.id.as_deref())?;
    let user_id = user.id().to_string();
    // #2530 — autosave delegates here, so this gate covers both entry points.
    let payload_bytes = save_payload_bytes(&req.content, &req.title, req.mode.as_deref());
    let permit = admit(WorkClass::OfficeJsonSave, payload_bytes, Some(&user_id)).await?;
    log::debug!("docs autosave admitted: {}", permit.class().as_str());
    let doc_id = req.id.clone().unwrap_or_else(|| Uuid::new_v4().to_string());
    // #3010/#3014 — the shared body, only for a grant that allows writing.
    let Some(namespace) = save_namespace(&state, &user, &doc_id).await else {
        return Err(super::export::export_acl::write_denied(
            super::export::export_acl::shared_write_role(&state, &user, &doc_id)
                .unwrap_or(crate::access_control::Role::Viewer),
        ));
    };
    let title = effective_title(&state, &namespace, &doc_id, &req.title).await;
    let content =
        effective_content(&state, &namespace, &doc_id, &req.content, req.mode.as_deref()).await;

    // Autosave is the path the in-editor translate/format flows use; without
    // this snapshot the previous version never reached the undo stack and
    // `POST /api/docs/history` answered 204 (#2256).
    super::history::capture_snapshot(&state, &doc_id, &title, &content).await;

    // #3267 — same contract as the explicit save: Docs copy plus, when the
    // document was opened from Drive, the opened object written in place.
    let response = save_with_write_back(
        &state,
        &namespace,
        &doc_id,
        &SaveBackRequest {
            content: &content,
            title: &title,
            overwrite: req.overwrite,
            requested: req.drive_source.as_ref(),
            regenerate: DocxRegenerate::from(req.allow_regenerate),
            // #3710 — absent keeps the historical unconditional write.
            expected_version: req.expected_version,
        },
    )
    .await?;
    state.project_to_kb(&namespace, &doc_id, &title, &content);
    crate::scale_outbox::publish_document_saved(
        state.pool.as_ref(),
        &namespace,
        &doc_id,
        &title,
        response.new_size.unwrap_or(content.len() as u64),
        response.new_version.as_deref(),
    );

    Ok(Json(response))
}

pub async fn handle_autosave(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Json(req): Json<DocsSaveRequest>,
) -> Result<Json<DocsSaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    handle_save_document(State(state), user, Json(req)).await
}

pub async fn handle_delete_document(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Json(req): Json<crate::types::LoadQuery>,
) -> Result<Json<DocsSaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let doc_id = req.id.ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Document ID required" })),
        )
    })?;

    // #3010 — a delete targets the caller's own namespace unless the caller
    // holds a write-capable grant on the shared document; a commenter or a
    // viewer is refused instead of being told "success" for a document they
    // cannot touch (and whose owner copy would survive anyway).
    let namespace = save_namespace(&state, &user, &doc_id).await;
    let Some(namespace) = namespace else {
        return Err(super::export::export_acl::write_denied(
            super::export::export_acl::shared_write_role(&state, &user, &doc_id)
                .unwrap_or(crate::access_control::Role::Viewer),
        ));
    };

    if let Err(e) = delete_document_from_drive(&state, &namespace, &doc_id).await {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botdocs::crud", None)}),
            ),
        ));
    }
    state.remove_from_kb(&doc_id); // #2499 — evict points from retrieval

    Ok(Json(DocsSaveResponse {
        id: doc_id,
        success: true,
        ..DocsSaveResponse::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use botcore::{CgroupMemory, CgroupSource, MemoryAdmission, MemoryPolicy};

    fn gate() -> MemoryAdmission {
        MemoryAdmission::new(MemoryPolicy::from_ceiling(CgroupMemory {
            limit_bytes: 4096 * 1024 * 1024,
            current_bytes: None,
            source: CgroupSource::V2,
        }))
    }

    #[test]
    fn save_payload_and_typed_cap_refusal() {
        assert_eq!(save_payload_bytes("hello", "budget", Some("append")), 17);
        assert_eq!(save_payload_bytes("hello", "", None), 5);
        let bytes = save_payload_bytes(&"x".repeat(9 * 1024 * 1024), "salary", None);
        let result = gate().try_admit(WorkClass::OfficeJsonSave, bytes);
        assert!(result.is_err());
        if let Err(error) = result {
            assert_eq!(error.status_code(), StatusCode::PAYLOAD_TOO_LARGE);
            assert_eq!(error.code(), "office_payload_too_large");
            assert!(!error.json_body().to_string().contains("salary"));
        }
    }
}
