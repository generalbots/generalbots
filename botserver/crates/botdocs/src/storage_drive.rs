use chrono::{DateTime, Utc};

use crate::state::DocState;
use crate::storage_core::{
    count_words, get_cached_document_bytes, get_user_docs_path, remove_from_cache,
};
use crate::types::{Document, DocumentMetadata};

/// #2042 — the original package for a document, from the process cache or the
/// Drive copy written beside the HTML. The Drive copy is what makes fidelity
/// survive a restart: the cache dies with the process.
pub async fn save_document_as_docx(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    title: &str,
    content: &str,
) -> Result<Vec<u8>, String> {
    let (docx_bytes, fidelity, patch) = crate::storage_docx_source::docx_bytes_with_fidelity(
        state,
        user_identifier,
        doc_id,
        title,
        content,
    )
    .await?;
    // Persist through the same path as the import so the package and its
    // fingerprint stay in step: a later save then knows the HTML this package
    // represents and only patches when the text actually changed.
    crate::storage_docx_source::persist_original_docx(
        state,
        user_identifier,
        doc_id,
        &docx_bytes,
        content,
    )
    .await?;
    if patch.is_refused() {
        log::warn!(
            "docs: saved {doc_id} with the {} package; patch refused ({})",
            fidelity.as_str(),
            patch.warning_codes()
        );
    } else {
        log::info!(
            "docs: saved {doc_id} with the {} package ({} paragraph(s) preserved, {} re-emitted)",
            fidelity.as_str(),
            patch.preserved,
            patch.re_emitted
        );
    }

    Ok(docx_bytes)
}

/// Document fields persisted beside the HTML body. The editor's title+content
/// autosave must never erase them, so every write merges the previous
/// sidecar and a full `Document` save overlays its own values.
const DOC_META_EXTRAS: [&str; 8] = [
    "collaborators",
    "track_changes",
    "track_changes_enabled",
    "comments",
    "footnotes",
    "endnotes",
    "styles",
    "toc",
];

/// GHSA-7g4m-qrx4-c49j — a public Drive link resolves bytes by `(bucket, key)`,
/// not by content, so a save-back that overwrites the key must first revoke the
/// file's live links. Fail closed: the save is refused when revocation fails,
/// otherwise the link would publish the new bytes to its old audience.
fn revoke_public_links(state: &DocState, key: &str) -> Result<(), String> {
    botdrive::drive_handlers::revoke_links_for_pool(&state.pool, &state.bucket_name, key)
}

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
    save_document_with_extras(state, user_identifier, doc_id, title, content, None).await
}

async fn save_document_with_extras(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
    title: &str,
    content: &str,
    document: Option<&Document>,
) -> Result<DriveSaveReport, String> {
    if doc_id == "current" {
        return Err("Document id 'current' is reserved and cannot be persisted".to_string());
    }
    let base_path = get_user_docs_path(user_identifier);
    let doc_path = format!("{base_path}/{doc_id}.html");
    let meta_path = format!("{base_path}/{doc_id}.meta.json");

    revoke_public_links(state, &doc_path)?;
    state
        .drive
        .put_object(
            &state.bucket_name,
            &doc_path,
            content.as_bytes().to_vec(),
            Some("text/html"),
        )
        .await
        .map_err(|e| format!("Failed to save document: {e}"))?;

    // Read the previous sidecar first: `created_at` and the structured
    // collections belong to the document, not to the latest keystroke.
    let existing = read_doc_meta(state, &meta_path).await;
    let created_at = existing
        .get("created_at")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| Utc::now().to_rfc3339());
    let previous_version = existing
        .get("version")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let version = previous_version.saturating_add(1);
    let overwrote = !existing.is_null();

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

    revoke_public_links(state, &meta_path)?;
    state
        .drive
        .put_object(
            &state.bucket_name,
            &meta_path,
            metadata.to_string().into_bytes(),
            Some("application/json"),
        )
        .await
        .map_err(|e| format!("Failed to save metadata: {e}"))?;

    // #2042 — keep the .docx sibling in step with the HTML for documents that
    // came from a DOCX. Without this a plain editor save never refreshed the
    // package, so the next export rebuilt from HTML. The Drive copy is checked
    // too, because after a restart the process cache is empty.
    let docx_path = format!("{base_path}/{doc_id}.docx");
    let has_source_package = get_cached_document_bytes(doc_id).await.is_some()
        || matches!(
            state
                .drive
                .object_exists(&state.bucket_name, &docx_path)
                .await,
            Ok(true)
        );
    if has_source_package {
        if let Err(error) =
            save_document_as_docx(state, user_identifier, doc_id, title, content).await
        {
            log::warn!("docs: could not refresh the DOCX for {doc_id}: {error}");
        }
    }

    Ok(DriveSaveReport {
        path: doc_path,
        version,
        previous_version,
        size: content.len() as u64,
        overwrote,
    })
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
    )
    .await
    .map(|report| report.path)
}

pub async fn load_document_from_drive(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
) -> Result<Option<Document>, String> {
    let base_path = get_user_docs_path(user_identifier);
    let doc_path = format!("{base_path}/{doc_id}.html");
    let meta_path = format!("{base_path}/{doc_id}.meta.json");

    let content = match state.drive.get_object(&state.bucket_name, &doc_path).await {
        Ok(bytes) => String::from_utf8(bytes).map_err(|e| e.to_string())?,
        Err(_) => return Ok(None),
    };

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
        version: meta
            .get("version")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(1),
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
    }))
}

pub async fn list_documents_from_drive(
    state: &DocState,
    user_identifier: &str,
) -> Result<Vec<DocumentMetadata>, String> {
    let base_path = get_user_docs_path(user_identifier);
    let prefix = format!("{base_path}/");

    let objects = state
        .drive
        .list_objects(&state.bucket_name, Some(&prefix))
        .await
        .map_err(|e| format!("Failed to list documents: {e}"))?;

    // #3014 — every sidecar is a round trip to a remote store, and a
    // sequential loop made one Drive read per document add up to minutes on
    // the sidebar. Read them concurrently and collect what parses.
    let mut handles = Vec::new();
    for key in objects.iter().filter(|key| key.ends_with(".meta.json")) {
        let drive = state.drive.clone();
        let bucket = state.bucket_name.clone();
        let key = key.clone();
        handles.push(tokio::spawn(async move {
            let bytes = drive.get_object(&bucket, &key).await.ok()?;
            let meta_str = String::from_utf8(bytes).ok()?;
            let meta: serde_json::Value = serde_json::from_str(&meta_str).ok()?;
            Some((key, meta))
        }));
    }
    let mut documents = Vec::new();
    for handle in handles {
        let Ok(Some((_, meta))) = handle.await else {
            continue;
        };
        documents.push(DocumentMetadata {
            id: meta["id"].as_str().unwrap_or("").to_string(),
            title: meta["title"].as_str().unwrap_or("Untitled").to_string(),
            owner_id: user_identifier.to_string(),
            created_at: meta["created_at"]
                .as_str()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(Utc::now),
            updated_at: meta["updated_at"]
                .as_str()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(Utc::now),
            word_count: meta["word_count"].as_u64().unwrap_or(0) as usize,
            storage_type: "html".to_string(),
        });
    }

    documents.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
    Ok(documents)
}

pub async fn delete_document_from_drive(
    state: &DocState,
    user_identifier: &str,
    doc_id: &str,
) -> Result<(), String> {
    let base_path = get_user_docs_path(user_identifier);

    for ext in &[
        ".html",
        ".docx",
        ".docx.source.json",
        ".meta.json",
        // #3209 — the co-editing sidecar goes with the document; leaving it
        // behind would hand a future document with a reused id stale state.
        ".collab.json",
        // #3267 — the Drive source binding belongs to this document only.
        ".source.json",
    ] {
        let path = format!("{base_path}/{doc_id}{ext}");
        if let Err(e) = state.drive.delete_object(&state.bucket_name, &path).await {
            log::warn!("Docs delete: failed to remove {path} from drive: {e}");
        }
    }

    remove_from_cache(doc_id).await;

    Ok(())
}
