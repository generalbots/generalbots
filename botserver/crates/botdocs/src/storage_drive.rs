use chrono::{DateTime, Utc};
use crate::state::DocState;
use crate::storage_core::{count_words, get_user_docs_path};
use crate::storage_docx_source::{DocxPackage, DocxRegenerate};
use crate::storage_save_version::{
    DocsSaveError, DocsVersionConflict, stored_revision, stored_title, stored_updated_at,
    version_allows,
};
use crate::types::Document;

// #3014 — listing/deleting live beside this module; re-exported here so every
// existing `storage_drive::…` import path keeps working.
pub use crate::storage_drive_listing::{delete_document_from_drive, list_documents_from_drive};

/// Document fields persisted beside the HTML body. The editor's title+content
/// autosave must never erase them, so every write merges the previous
/// sidecar and a full `Document` save overlays its own values.
pub(crate) const DOC_META_EXTRAS: [&str; 9] = [
    "collaborators",
    "track_changes",
    "track_changes_enabled",
    "comments",
    "footnotes",
    "endnotes",
    "styles",
    "toc",
    // #3718 — a body-only autosave must never erase the document label.
    "classification",
];

/// GHSA-7g4m-qrx4-c49j — a public Drive link resolves bytes by `(bucket, key)`,
/// not by content, so a save-back that overwrites the key must first revoke the
/// file's live links. Fail closed: the save is refused when revocation fails,
/// otherwise the link would publish the new bytes to its old audience.
fn revoke_public_links(state: &DocState, key: &str) -> Result<(), String> {
    #[cfg(test)]
    if state.skip_public_link_revocation { return Ok(()); }
    botdrive::drive_handlers::revoke_links_for_pool(&state.pool, &state.bucket_name, key)
}

/// Save-test seam: the revision contract must not require a live database.
type RevokeLinks = fn(&DocState, &str) -> Result<(), String>;

async fn read_doc_meta(state: &DocState, meta_path: &str) -> serde_json::Value {
    match state.drive.get_object(&state.bucket_name, meta_path).await {
        Ok(bytes) => String::from_utf8(bytes)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(serde_json::Value::Null),
        Err(_) => serde_json::Value::Null,
    }
}

fn meta_field<T: serde::de::DeserializeOwned>(meta: &serde_json::Value, key: &str) -> Option<T> {
    meta.get(key)
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
}

/// What a Docs save wrote, for the response payload (#3267).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveSaveReport {
    /// Object key of the document body in the bot bucket.
    pub path: String,
    /// Sidecar version after this write.
    pub version: u64,
    /// Sidecar version before this write (0 when the document is new).
    pub previous_version: u64,
    /// Bytes written.
    pub size: u64,
    /// True when a document already existed at `path`.
    pub overwrote: bool,
    /// #3264 — what happened to the DOCX package kept beside the document.
    /// `None` when the document never had one. A save whose package could not
    /// be patched reports `NotWritten` here instead of quietly rebuilding it.
    pub docx: Option<DocxPackage>,
}

pub async fn save_document_to_drive(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    title: &str,
    content: &str,
) -> Result<String, String> {
    save_document_with_report(state, user_identifier, doc_id, title, content)
        .await
        .map(|report| report.path)
}

pub async fn save_document_with_report(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    title: &str,
    content: &str,
) -> Result<DriveSaveReport, String> {
    // #3264 — a plain save never rebuilds a package it cannot patch.
    save_document_with_report_and_policy(
        state,
        user_identifier,
        doc_id,
        title,
        content,
        DocxRegenerate::Refuse,
    )
    .await
}

/// #3264 — same save, with the caller's explicit package policy. Only
/// `allow_regenerate:true` on the request maps to [`DocxRegenerate::Allow`].
/// Callers without a version precondition keep the historical write.
pub async fn save_document_with_report_and_policy(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    title: &str,
    content: &str,
    regenerate: DocxRegenerate,
) -> Result<DriveSaveReport, String> {
    save_document_with_report_and_policy_at(
        state,
        user_identifier,
        doc_id,
        title,
        content,
        regenerate,
        None,
    )
    .await
    .map_err(DocsSaveError::into_message)
}

/// #3710 — same save, with the caller's base revision. `expected_version`
/// `None` keeps the old unconditional write; `Some` refuses a stale save with
/// [`DocsSaveError::VersionConflict`] before anything is written.
pub async fn save_document_with_report_and_policy_at(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    title: &str,
    content: &str,
    regenerate: DocxRegenerate,
    expected_version: Option<u64>,
) -> Result<DriveSaveReport, DocsSaveError> {
    save_document_with_extras(
        state,
        user_identifier,
        doc_id,
        title,
        content,
        None,
        regenerate,
        expected_version,
        revoke_public_links,
    )
    .await
}

async fn save_document_with_extras(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    title: &str,
    content: &str,
    document: Option<&Document>,
    regenerate: DocxRegenerate,
    expected_version: Option<u64>,
    revoke: RevokeLinks,
) -> Result<DriveSaveReport, DocsSaveError> {
    if doc_id == "current" {
        return Err(DocsSaveError::Failed(
            "Document id 'current' is reserved and cannot be persisted".to_string(),
        ));
    }
    let base_path = get_user_docs_path(user_identifier);
    let doc_path = format!("{base_path}/{doc_id}.html");
    let meta_path = format!("{base_path}/{doc_id}.meta.json");

    // #3710 — version read, precondition and writes are one critical section
    // per document in this process; a store-level CAS is the remaining gap.
    let save_guard = state.lock_document_save(&doc_path).await;

    // #3710 — a body without a sidecar is the legacy case load reports as
    // revision 1, so the body's existence is part of the revision.
    let existing = read_doc_meta(state, &meta_path).await;
    let body_exists = !existing.is_null()
        || !matches!(
            state
                .drive
                .object_exists(&state.bucket_name, &doc_path)
                .await,
            Ok(false)
        );
    let previous_version = stored_revision(&existing, body_exists);
    if !version_allows(expected_version, previous_version) {
        // Only on refusal: read the body the caller would have replaced, so
        // the client can merge it instead of guessing or overwriting it.
        let current_content = state
            .drive
            .get_object(&state.bucket_name, &doc_path)
            .await
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok());
        return Err(DocsSaveError::VersionConflict(Box::new(DocsVersionConflict {
            doc_id: doc_id.to_string(),
            expected_version: expected_version.unwrap_or(previous_version),
            current_version: previous_version,
            current_title: stored_title(&existing),
            current_content,
            current_updated_at: stored_updated_at(&existing),
        })));
    }

    // GHSA-7g4m-qrx4-c49j — revoke only for a write that will happen: a stale
    // save must not strip the sharing of a document it is not overwriting.
    revoke(state, &doc_path).map_err(DocsSaveError::Failed)?;

    state
        .drive
        .put_object(
            &state.bucket_name,
            &doc_path,
            content.as_bytes().to_vec(),
            Some("text/html"),
        )
        .await
        .map_err(|e| DocsSaveError::Failed(format!("Failed to save document: {e}")))?;

    // The sidecar was read before the write: `created_at` and the structured
    // collections belong to the document, not to the latest keystroke.
    let created_at = existing
        .get("created_at")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| Utc::now().to_rfc3339());
    let version = previous_version.saturating_add(1);
    let overwrote = body_exists;

    // #3014 — a body-only autosave reaches the storage layer with an empty
    // title when the existing document could not be read (a slow or failed
    // read must never rename the document). The sidecar already carries the
    // previous title, so keep it; only a document that never had one gets
    // the default.
    let title = if title.trim().is_empty() {
        existing
            .get("title")
            .and_then(serde_json::Value::as_str)
            .filter(|stored| !stored.trim().is_empty())
            .unwrap_or("Untitled Document")
    } else {
        title
    };

    let mut metadata = serde_json::json!({
        "id": doc_id,
        "title": title,
        "created_at": created_at,
        "updated_at": Utc::now().to_rfc3339(),
        "word_count": count_words(content),
        "version": version,
    });

    let doc_value = document.and_then(|doc| serde_json::to_value(doc).ok());
    for key in DOC_META_EXTRAS {
        if let Some(value) = doc_value.as_ref().and_then(|value| value.get(key)) {
            metadata[key] = value.clone();
            continue;
        }
        if let Some(value) = existing.get(key) {
            metadata[key] = value.clone();
        }
    }
    // #3718 — a body-only save of a document opened from a classified DOCX
    // must not drop the label: the sibling package is the source of truth.
    if metadata.get("classification").is_none() {
        let docx_path = format!("{base_path}/{doc_id}.docx");
        if let Ok(bytes) = state.drive.get_object(&state.bucket_name, &docx_path).await {
            if let Ok(classification) =
                botsecurity_core::artifact_classification::read_ooxml_classification(&bytes)
            {
                if let Ok(value) = serde_json::to_value(classification) {
                    metadata["classification"] = value;
                }
            }
        }
    }

    revoke(state, &meta_path).map_err(DocsSaveError::Failed)?;
    state
        .drive
        .put_object(
            &state.bucket_name,
            &meta_path,
            metadata.to_string().into_bytes(),
            Some("application/json"),
        )
        .await
        .map_err(|e| DocsSaveError::Failed(format!("Failed to save metadata: {e}")))?;

    // #2042 — keep the .docx sibling in step with the HTML for documents that
    // came from a DOCX. Without this a plain editor save never refreshed the
    // package, so the next export rebuilt from HTML. The Drive copy is checked
    // too, because after a restart the process cache is empty.
    let docx_path = format!("{base_path}/{doc_id}.docx");
    let docx = crate::storage_drive_package::refresh_package(
        state,
        user_identifier,
        doc_id,
        &docx_path,
        title,
        content,
        regenerate,
    )
    .await;

    // #3710 — release the per-document lock only after the package refresh, so
    // the next save reads the version this one just wrote.
    drop(save_guard);

    Ok(DriveSaveReport {
        path: doc_path,
        version,
        previous_version,
        size: content.len() as u64,
        overwrote,
        docx,
    })
}

/// #3718 — set or replace the document's source classification.
///
/// The classifier is validated by the shared policy before anything is
/// written; an unparseable/unknown level is refused. The update runs under the
/// same per-document save lock as a body save so a concurrent autosave cannot
/// overwrite it with the previous sidecar value.
pub async fn set_document_classification(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    classification: &serde_json::Value,
) -> Result<(), String> {
    // Fail closed: never persist an object the policy cannot read.
    botsecurity_core::artifact_classification::Classification::from_metadata(classification)
        .map_err(|error| error.to_string())?;
    let base_path = get_user_docs_path(user_identifier);
    let doc_path = format!("{base_path}/{doc_id}.html");
    let meta_path = format!("{base_path}/{doc_id}.meta.json");
    let _save_guard = state.lock_document_save(&doc_path).await;
    let mut meta = read_doc_meta(state, &meta_path).await;
    if meta.is_null() {
        return Err("Document not found".to_string());
    }
    meta["classification"] = classification.clone();
    state
        .drive
        .put_object(
            &state.bucket_name,
            &meta_path,
            meta.to_string().into_bytes(),
            Some("application/json"),
        )
        .await
        .map_err(|error| format!("Failed to save classification: {error}"))
}

pub async fn save_document(
    state: &DocState,
    user_identifier: &str,
    doc: &Document,
) -> Result<String, String> {
    save_document_with_extras(
        state,
        user_identifier,
        &doc.id,
        &doc.title,
        &doc.content,
        Some(doc),
        DocxRegenerate::Refuse,
        None,
        revoke_public_links,
    )
    .await
    .map(|report| report.path)
    .map_err(DocsSaveError::into_message)
}

pub async fn load_document_from_drive(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
) -> Result<Option<Document>, String> {
    let base_path = get_user_docs_path(user_identifier);
    let doc_path = format!("{base_path}/{doc_id}.html");
    let meta_path = format!("{base_path}/{doc_id}.meta.json");

    let mut content = match state.drive.get_object(&state.bucket_name, &doc_path).await {
        Ok(bytes) => String::from_utf8(bytes).map_err(|e| e.to_string())?,
        Err(_) => return Ok(None),
    };
    crate::storage_docx_upgrade::upgrade_loaded_content(state, user_identifier, doc_id, &mut content).await;

    let meta = read_doc_meta(state, &meta_path).await;
    let title = meta
        .get("title")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("Untitled")
        .to_string();
    let created_at = meta
        .get("created_at")
        .and_then(serde_json::Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(Utc::now);
    let updated_at = meta
        .get("updated_at")
        .and_then(serde_json::Value::as_str)
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or_else(Utc::now);
    Ok(Some(Document {
        id: doc_id.to_string(),
        title,
        content,
        owner_id: user_identifier.to_string(),
        storage_path: doc_path,
        created_at,
        updated_at,
        collaborators: meta_field(&meta, "collaborators").unwrap_or_else(Vec::new),
        // #3710 — the number a reconnecting editor echoes back on save.
        version: stored_revision(&meta, true),
        track_changes: meta_field(&meta, "track_changes"),
        comments: meta_field(&meta, "comments"),
        footnotes: meta_field(&meta, "footnotes"),
        endnotes: meta_field(&meta, "endnotes"),
        styles: meta_field(&meta, "styles"),
        toc: meta_field(&meta, "toc"),
        track_changes_enabled: meta
            .get("track_changes_enabled")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        // #3718 — the classifier travels with the sidecar so previews and
        // exports of the sibling package use the same label.
        classification: meta_field(&meta, "classification"),
    }))
}
#[cfg(test)]
#[path = "storage_drive_revision_tests.rs"] mod revision_tests;
#[cfg(test)] #[path = "storage_drive_cold_save_tests.rs"] mod cold_save_tests;
#[cfg(test)] #[path = "storage_drive_import_rebuild_tests.rs"] mod import_rebuild_tests;
