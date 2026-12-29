//! `POST /api/docs/open-from-drive` (#3172).
//!
//! Split from `crud.rs` to keep every file under the 450-line limit. The
//! tenant gate is the one in [`botdrive::tenant_access`], shared with the other
//! Drive readers.

use crate::auth::DocUser;
use crate::state::DocState;
use crate::types::Document;
use axum::{extract::State, http::StatusCode, Json};
use botcore::WorkClass;
use botdrive::document_import::{
    DocumentImportKind, DriveReadError, ImportGuard, read_object_bounded,
};
use std::sync::Arc;

/// Open a file the caller is allowed to read from Drive inside the docs editor.
///
/// The request names a bucket, but the name is only a *request*: it is checked
/// against the caller's tenant (personal, instance default, own org buckets)
/// before the repository is touched, and a foreign bucket is refused with 403
/// (#3172). Reads the object bytes from OtterIO/S3 and converts a real OOXML
/// `.docx` to HTML so the content is editable. Plain text files
/// (.txt/.md/.html) are used as-is; legacy `.doc`, ODF `.odt` and `.rtf` are
/// refused by magic with `doc_format_*` (415) instead of being fed to the DOCX
/// parser (#3269).
pub async fn handle_open_from_drive(
    State(state): State<Arc<DocState>>,
    user: DocUser,
    Json(req): Json<crate::types::OpenFromDriveRequest>,
) -> Result<Json<Document>, (StatusCode, Json<serde_json::Value>)> {
    let bucket = req.bucket.trim();
    if bucket.is_empty() || req.path.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "bucket and path are required" })),
        ));
    }

    // #3172 — the Drive repository applies no per-user bucket scoping, so the
    // tenant gate has to run here, before `get_object`. Deny means 403; there is
    // deliberately no fallback to another bucket.
    let access = botdrive::tenant_access::authorize(
        state.pool.as_ref(),
        botdrive::tenant_access::BucketRequest::new(user.id(), &state.bucket_name, bucket),
    );
    if !access.is_allowed() {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Access denied for this bucket" })),
        ));
    }
    // Same tenant is not the same user: a `users/<other>/...` key must not be
    // readable just because the bucket is shared (#3172 "path scoped").
    let owner = crate::storage_core::sanitize_owner(user.id());
    if !botdrive::tenant_access::path_belongs_to_owner(&req.path, &owner) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Access denied for this path" })),
        ));
    }

    // #3576 — a Drive read is an import too: the byte cap is checked from the
    // object metadata before the body is buffered, the read is time-limited,
    // and the same time budget covers the conversion below.
    let guard = ImportGuard::new(DocumentImportKind::Docs);
    let bytes = match read_object_bounded(
        state.drive.as_ref(),
        bucket,
        &req.path,
        guard.max_bytes(),
    )
    .await
    {
        Ok(bytes) => bytes,
        Err(DriveReadError::Refused(error)) => {
            log::warn!(
                "docs editor: import gate refused {}/{}: {}",
                bucket,
                req.path,
                error.code()
            );
            return Err((error.status_code(), Json(error.json_body())));
        }
        Err(DriveReadError::Drive(e)) => {
            // The drive error text names the bucket and object path; the client
            // only needs the lookup result. The detail goes to the log.
            log::warn!(
                "docs editor: drive read of {}/{} failed: {}",
                bucket,
                req.path,
                e
            );
            return Err((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "File not found in drive" })),
            ));
        }
    };

    // #2530/#3576 — admit the conversion against the same gate the multipart
    // importer uses. The permit is held through parsing and released by RAII.
    let permit = crate::handlers_api::admission::admit(
        WorkClass::DocsImport,
        bytes.len() as u64,
        Some(user.id()),
    )
    .await?;
    log::debug!("docs editor: import admitted: class={}", permit.class().as_str());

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
        // #3269 — only a real OOXML package is allowed through to the DOCX
        // parser. A `.doc`/`.odt`/`.rtf` stream (or a ZIP that is not Word) is
        // refused by magic with a typed 415 that names what it actually is;
        // the Drive object is never written by this handler.
        "docx" | "doc" | "odt" | "rtf" => {
            if let Err(refusal) =
                crate::doc_format_gate::accept_docx(&bytes, bucket, &req.path)
            {
                log::warn!(
                    "docs editor: refused {} ({}, detected {})",
                    req.path,
                    refusal.code(),
                    refusal.detected.label()
                );
                return Err(refusal.into_response());
            }
            match crate::storage::convert_docx_to_html(&bytes) {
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
            }
        }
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

    // #3576 — fail closed before the source binding is recorded: a conversion
    // over budget must not leave a document that looks openable.
    if let Err(error) = guard.check_time() {
        log::warn!(
            "docs editor: import time budget refused after {} ms: {}",
            guard.elapsed_ms(),
            error.code()
        );
        return Err((error.status_code(), Json(error.json_body())));
    }

    let now = chrono::Utc::now();
    let title = file_name
        .rsplit('.')
        .next_back()
        .map(|stem| file_name.trim_end_matches(&format!(".{stem}")).to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(file_name.clone());
    let doc_id = format!("drive-{}", req.path.replace(['/', '.', ':'], "-"));

    // #3267 — remember the object this document came from and its version, so
    // a later save can write it back in place and tell "still as opened" from
    // "the file moved on". A failure here only costs the write-back; it must
    // not turn a readable file into an error.
    let store = crate::storage_save_back::DriveSaveBackStore::from_state(&state);
    let binding = crate::storage_save_back::SourceSaveBack::new(
        &store,
        &state.bucket_name,
        user.id(),
        &doc_id,
    )
    .bind(&crate::types_core::DriveSource {
        bucket: bucket.to_string(),
        path: req.path.clone(),
    })
    .await;
    if let Err(error) = binding {
        log::warn!(
            "docs editor: could not record the Drive source {}: {error}",
            req.path
        );
    } else {
        state.forget_save_binding_absent(user.id(), &doc_id).await;
    }

    // #3718 — the opened package keeps its own label. Plain text/HTML/CSV have
    // no package metadata, so they receive the explicit app default (the same
    // Internal level new documents start at) instead of an implicit fallback.
    let classification = botsecurity_core::artifact_classification::read_ooxml_classification(&bytes)
        .ok()
        .and_then(|classification| serde_json::to_value(classification).ok())
        .or_else(|| {
            matches!(
                ext.as_str(),
                "txt" | "md" | "html" | "htm" | "json" | "xml" | "csv"
            )
            .then(|| {
                serde_json::json!({
                    "level": "internal",
                    "label": "Internal",
                    "exportAuthorized": true,
                    "shareable": false
                })
            })
        });

    Ok(Json(Document {
        id: doc_id,
        title,
        content,
        owner_id: user.id().to_string(),
        storage_path: format!("{}/{}", bucket, req.path),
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
        classification,
    }))
}
