//! #3014 — listing and deleting the documents in one caller's namespace.
//!
//! Split out of `storage_drive.rs` to keep both files inside the size limit;
//! `storage_drive` re-exports these, so every existing import path is unchanged.

use chrono::{DateTime, Utc};

use crate::state::DocState;
use crate::storage_core::{get_user_docs_path, remove_from_cache};
use crate::types::DocumentMetadata;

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
            storage_type: "docx".to_string(),
            shared: false,
            owner_name: None,
            shared_role: None,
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
        ".regenerated.docx",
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
