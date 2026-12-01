use crate::auth::DocUser;
use crate::handlers_api::admission::admit;
use crate::state::DocState;
use crate::storage::{
    create_document_with, create_new_document, delete_document_from_drive,
    list_documents_from_drive, load_document_from_drive, save_document_to_drive,
};
use crate::types::{
    CreateDocumentRequest, DocsSaveRequest, DocsSaveResponse, Document, DocumentMetadata,
    SearchQuery,
};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use botcore::WorkClass;
use std::sync::Arc;
use uuid::Uuid;

fn reject_current_doc_id(id: Option<&str>) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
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
async fn save_namespace(state: &DocState, user: &DocUser, doc_id: &str) -> Option<String> {
    let user_id = user.id().to_string();
    if load_document_from_drive(state, &user_id, doc_id)
        .await
        .ok()
        .flatten()
        .is_some()
    {
        return Some(user_id);
    }
    let role = super::export::export_acl::shared_write_role(state, user, doc_id).await?;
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
                .await
                .unwrap_or(crate::access_control::Role::Viewer),
        ));
    };
    let title = effective_title(&state, &namespace, &doc_id, &req.title).await;
    let content =
        effective_content(&state, &namespace, &doc_id, &req.content, req.mode.as_deref()).await;

    // #1138: archive the previous version before overwriting it.
    super::history::capture_snapshot(&state, &doc_id, &title, &content).await;

    if let Err(e) = save_document_to_drive(&state, &namespace, &doc_id, &title, &content).await {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botdocs::crud", None)}),
            ),
        ));
    }
    state.project_to_kb(&namespace, &doc_id, &title, &content);

    Ok(Json(DocsSaveResponse {
        id: doc_id,
        success: true,
    }))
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

    if let Err(e) =
        save_document_to_drive(&state, &user_id, &doc.id, &doc.title, &doc.content).await
    {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botdocs::crud", None)}),
            ),
        ));
    }
    state.project_to_kb(&user_id, &doc.id, &doc.title, &doc.content);

    Ok(Json(doc))
}

pub async fn handle_list_documents(
    State(state): State<Arc<DocState>>,
    user: DocUser,
) -> Result<Json<Vec<DocumentMetadata>>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = user.id().to_string();

    let mut docs = match list_documents_from_drive(&state, &user_id).await {
        Ok(docs) => docs,
        Err(e) => {
            log::error!("Failed to list documents: {e}");
            Vec::new()
        }
    };

    // #3014 — append the documents shared with this caller so a collaborator
    // has a UI path to open them; the list used to be caller-namespace only.
    // Each id resolves through the same shared-owner check the load handler
    // uses, so an unreadable document never reaches the sidebar. The
    // resolutions run concurrently: every one costs a Drive read, and a
    // sequential loop made the sidebar wait once per shared document.
    let doc_ids = super::export::export_acl::shared_document_ids(&state, user.display_name()).await;
    let mut handles = Vec::with_capacity(doc_ids.len());
    for doc_id in doc_ids {
        let state = Arc::clone(&state);
        let user = user.clone();
        handles.push(tokio::spawn(async move {
            let owner_id = super::export::export_acl::shared_owner_namespace(&state, &user, &doc_id)?;
            if owner_id == user.id().to_string() {
                return None;
            }
            let doc = load_document_from_drive(&state, &owner_id, &doc_id)
                .await
                .ok()
                .flatten()?;
            Some(DocumentMetadata {
                id: doc.id,
                title: doc.title,
                owner_id,
                created_at: doc.created_at,
                updated_at: doc.updated_at,
                word_count: crate::storage_core::count_words(&doc.content),
                storage_type: "html".to_string(),
            })
        }));
    }
    for handle in handles {
        if let Ok(Some(meta)) = handle.await {
            docs.push(meta);
        }
    }
    // One entry per document: the caller's own copy wins over the shared one,
    // so a document the caller both owns and holds a grant on lists once.
    let mut seen = std::collections::HashSet::new();
    docs.retain(|doc| seen.insert(doc.id.clone()));
    docs.sort_by_key(|doc| std::cmp::Reverse(doc.updated_at));
    Ok(Json(docs))
}

pub async fn handle_search_documents(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Query(query): Query<SearchQuery>,
) -> Result<Json<Vec<DocumentMetadata>>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = user.id().to_string();

    let docs = match list_documents_from_drive(&state, &user_id).await {
        Ok(docs) => docs,
        Err(e) => {
            log::warn!("Failed to list documents for search: {e}");
            Vec::new()
        }
    };

    let filtered = if let Some(q) = query.q {
        let q_lower = q.to_lowercase();
        docs.into_iter()
            .filter(|d| d.title.to_lowercase().contains(&q_lower))
            .collect()
    } else {
        docs
    };

    Ok(Json(filtered))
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
                .await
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

    if let Err(e) = save_document_to_drive(&state, &namespace, &doc_id, &title, &content).await {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botdocs::crud", None)}),
            ),
        ));
    }
    state.project_to_kb(&namespace, &doc_id, &title, &content);

    Ok(Json(DocsSaveResponse {
        id: doc_id,
        success: true,
    }))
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
    let user_id = user.id().to_string();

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
                .await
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
    }))
}

/// Open an arbitrary file from the Drive (any bucket) inside the docs editor.
///
/// Reads the object bytes from OtterIO/S3 and converts binary office formats
/// (.docx/.doc/.odt/.rtf) to HTML so the content is editable. Plain text
/// files (.txt/.md/.html) are used as-is.
pub async fn handle_open_from_drive(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Json(req): Json<crate::types::OpenFromDriveRequest>,
) -> Result<Json<Document>, (StatusCode, Json<serde_json::Value>)> {
    if req.bucket.is_empty() || req.path.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "bucket and path are required" })),
        ));
    }

    let bytes = match state.drive.get_object(&req.bucket, &req.path).await {
        Ok(b) => b,
        Err(e) => {
            // The drive error text names the bucket and object path; the client
            // only needs the lookup result. The detail goes to the log.
            log::warn!(
                "docs editor: drive read of {}/{} failed: {}",
                req.bucket,
                req.path,
                e
            );
            return Err((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "File not found in drive" })),
            ));
        }
    };

    let file_name = req.path.rsplit('/').next().unwrap_or(&req.path).to_string();
    let ext = file_name.rsplit('.').next().unwrap_or("").to_lowercase();

    let content = match ext.as_str() {
        // #2254 — a PDF opened from Drive becomes editable paragraphs.
        "pdf" => match crate::import_pdf::pdf_to_editor_html(&bytes) {
            Ok(html) => html,
            Err(e) => {
                log::warn!("docs editor: PDF import of {} failed: {e}", req.path);
                return Err((
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(serde_json::json!({ "error": e })),
                ));
            }
        },
        "docx" | "doc" | "odt" | "rtf" => match crate::storage::convert_docx_to_html(&bytes) {
            Ok(html) => html,
            Err(e) => {
                log::error!("Failed to convert {} to HTML: {}", req.path, e);
                return Err((
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(
                        serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botdocs::crud", None) }),
                    ),
                ));
            }
        },
        "txt" | "md" | "html" | "htm" | "json" | "xml" | "csv" => {
            String::from_utf8_lossy(&bytes).into_owned()
        }
        _ => {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(
                    serde_json::json!({ "error": format!("Unsupported file type for docs editor: .{ext}") }),
                ),
            ));
        }
    };

    let now = chrono::Utc::now();
    let title = file_name
        .rsplit('.')
        .next_back()
        .map(|stem| file_name.trim_end_matches(&format!(".{stem}")).to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(file_name.clone());

    Ok(Json(Document {
        id: format!("drive-{}", req.path.replace(['/', '.', ':'], "-")),
        title,
        content,
        owner_id: user.id().to_string(),
        storage_path: format!("{}/{}", req.bucket, req.path),
        created_at: now,
        updated_at: now,
        collaborators: Vec::new(),
        version: 1,
        track_changes: None,
        comments: None,
        footnotes: None,
        endnotes: None,
        styles: None,
        toc: None,
        track_changes_enabled: false,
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
