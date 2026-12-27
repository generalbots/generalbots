//! Document persistence.
//!
//! **Storage boundary (#2137).** A document lives at
//! `users/{owner}/papers/current/{id}.md` (or
//! `users/{owner}/papers/named/{title}/document.md` for a named copy) inside
//! the bot's Drive bucket (`PaperState::bucket_name`). `{owner}` is the
//! verified user id from [`crate::auth::PaperUser`], so the user prefix is the
//! owner boundary; neither the owner nor the bucket comes from a header.
//!
//! Each document also has a metadata sidecar with its real title, timestamps
//! and word count, and every overwrite keeps a bounded revision under
//! `users/{owner}/papers/history/{id}/` (see `history`).

use crate::doc_meta::{metadata_value, parse_title_from_content, read_metadata, write_metadata};
use crate::history;
use crate::state::PaperState;
use chrono::{DateTime, Utc};
use std::sync::Arc;

use super::models::{Document, DocumentMetadata};

pub use crate::doc_meta::safe_document_id;
pub(crate) use crate::doc_meta::safe_named_folder;

pub(crate) fn get_user_papers_path(user_identifier: &str) -> String {
    let safe_id = user_identifier
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
        .to_lowercase();
    format!("users/{}/papers", safe_id)
}

pub async fn save_document_to_drive(
    state: &Arc<PaperState>,
    user_identifier: &str,
    doc_id: &str,
    title: &str,
    content: &str,
    is_named: bool,
) -> Result<String, String> {
    save_document_to_drive_with_history(
        state,
        user_identifier,
        doc_id,
        title,
        content,
        is_named,
        true,
    )
    .await
}

pub async fn save_document_to_drive_with_history(
    state: &Arc<PaperState>,
    user_identifier: &str,
    doc_id: &str,
    title: &str,
    content: &str,
    is_named: bool,
    with_history: bool,
) -> Result<String, String> {
    let safe_id = safe_document_id(doc_id).ok_or_else(|| "Invalid document id".to_string())?;
    let base_path = get_user_papers_path(user_identifier);
    let storage_type = if is_named { "named" } else { "current" };
    let now = Utc::now();

    let current_path = format!("{}/current/{}.md", base_path, safe_id);
    let current_meta_path = format!("{}/current/{}.metadata.json", base_path, safe_id);
    let named_folder = safe_named_folder(title);
    let named_path = format!("{}/named/{}/document.md", base_path, named_folder);
    let named_meta_path = format!("{}/named/{}/metadata.json", base_path, named_folder);
    let (doc_path, metadata_path) = if is_named {
        (named_path, named_meta_path)
    } else {
        (current_path.clone(), current_meta_path.clone())
    };

    let previous_meta = read_metadata(
        state,
        if is_named { &metadata_path } else { &current_meta_path },
    )
    .await;
    let previous_created = previous_meta.as_ref().and_then(|meta| meta.created_at);

    if !is_named && with_history {
        if let Ok(previous_bytes) = (state.s3_get)(&state.bucket_name, &current_path).await {
            if let Ok(previous_content) = String::from_utf8(previous_bytes) {
                let previous_title = match previous_meta.as_ref() {
                    Some(meta) => meta.title.clone(),
                    None => parse_title_from_content(&previous_content),
                };
                let changed = previous_content != content || previous_title != title;
                if changed && !(previous_content.trim().is_empty() && previous_title == "Untitled") {
                    if let Err(error) = history::append_version(
                        state,
                        user_identifier,
                        &safe_id,
                        &previous_title,
                        &previous_content,
                        now,
                    )
                    .await
                    {
                        log::warn!("paper history snapshot failed for {safe_id}: {error}");
                    }
                }
            }
        }
    }

    (state.s3_put)(
        &state.bucket_name,
        &doc_path,
        content.as_bytes().to_vec(),
        Some("text/markdown"),
    )
    .await
    .map_err(|error| format!("Failed to save document: {error}"))?;

    let metadata = metadata_value(
        &safe_id,
        title,
        content,
        storage_type,
        previous_created.unwrap_or(now),
        now,
    );
    write_metadata(state, &metadata_path, &metadata).await?;
    Ok(doc_path)
}

fn document_from_parts(
    id: &str,
    title: String,
    content: String,
    owner_id: &str,
    storage_path: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
) -> Document {
    Document {
        id: id.to_string(),
        title,
        content,
        owner_id: owner_id.to_string(),
        storage_path,
        created_at,
        updated_at,
    }
}

async fn load_named_by_id(
    state: &Arc<PaperState>,
    owner: &str,
    base_path: &str,
    doc_id: &str,
) -> Result<Option<Document>, String> {
    let named_prefix = format!("{}/named/", base_path);
    let keys = match (state.s3_list)(&state.bucket_name, &named_prefix).await {
        Ok(keys) => keys,
        Err(_) => return Ok(None),
    };
    for folder in unique_named_folders(keys, &named_prefix) {
        let meta_path = format!("{named_prefix}{folder}/metadata.json");
        let meta = match read_metadata(state, &meta_path).await {
            Some(meta) => meta,
            None => continue,
        };
        let meta_raw = match (state.s3_get)(&state.bucket_name, &meta_path).await {
            Ok(bytes) => String::from_utf8(bytes).unwrap_or_default(),
            Err(_) => continue,
        };
        let meta_json: serde_json::Value = serde_json::from_str(&meta_raw).unwrap_or_default();
        if meta_json["id"].as_str() != Some(doc_id) {
            continue;
        }
        let doc_path = format!("{named_prefix}{folder}/document.md");
        let bytes = (state.s3_get)(&state.bucket_name, &doc_path)
            .await
            .map_err(|error| error.to_string())?;
        let content = String::from_utf8(bytes).map_err(|error| error.to_string())?;
        let now = Utc::now();
        return Ok(Some(document_from_parts(
            doc_id,
            meta.title,
            content,
            owner,
            doc_path,
            meta.created_at.unwrap_or(now),
            meta.updated_at.unwrap_or(now),
        )));
    }
    Ok(None)
}

pub async fn load_document_from_drive(
    state: &Arc<PaperState>,
    user_identifier: &str,
    doc_id: &str,
) -> Result<Option<Document>, String> {
    let safe_id = match safe_document_id(doc_id) {
        Some(id) => id,
        None => return Ok(None),
    };
    let base_path = get_user_papers_path(user_identifier);
    let current_path = format!("{}/current/{}.md", base_path, safe_id);
    let current_meta_path = format!("{}/current/{}.metadata.json", base_path, safe_id);

    match (state.s3_get)(&state.bucket_name, &current_path).await {
        Ok(bytes) => {
            let content = String::from_utf8(bytes).map_err(|error| error.to_string())?;
            let meta = read_metadata(state, &current_meta_path).await;
            let now = Utc::now();
            let title = meta
                .as_ref()
                .map(|meta| meta.title.clone())
                .unwrap_or_else(|| parse_title_from_content(&content));
            let created_at = meta.as_ref().and_then(|meta| meta.created_at).unwrap_or(now);
            let updated_at = meta.as_ref().and_then(|meta| meta.updated_at).unwrap_or(now);
            Ok(Some(document_from_parts(
                &safe_id,
                title,
                content,
                user_identifier,
                current_path,
                created_at,
                updated_at,
            )))
        }
        Err(_) => load_named_by_id(state, user_identifier, &base_path, &safe_id).await,
    }
}

pub(crate) fn unique_named_folders(keys: Vec<String>, named_prefix: &str) -> Vec<String> {
    let mut folders: Vec<String> = keys
        .into_iter()
        .filter_map(|key| {
            let rest = key.strip_prefix(named_prefix).unwrap_or(key.as_str());
            rest.split('/')
                .next()
                .filter(|name| !name.is_empty())
                .map(str::to_string)
        })
        .collect();
    folders.sort();
    folders.dedup();
    folders
}

pub async fn list_documents_from_drive(
    state: &Arc<PaperState>,
    user_identifier: &str,
) -> Result<Vec<DocumentMetadata>, String> {
    let base_path = get_user_papers_path(user_identifier);
    let mut documents = Vec::new();
    let current_prefix = format!("{}/current/", base_path);
    if let Ok(keys) = (state.s3_list)(&state.bucket_name, &current_prefix).await {
        for key in keys {
            let name = key
                .strip_prefix(&current_prefix)
                .unwrap_or(key.as_str());
            if !name.ends_with(".md") || name.contains('/') {
                continue;
            }
            let id = name.trim_end_matches(".md").to_string();
            if safe_document_id(&id).is_none() {
                continue;
            }
            let meta_path = format!("{current_prefix}{id}.metadata.json");
            let meta = read_metadata(state, &meta_path).await;
            let now = Utc::now();
            let (title, created_at, updated_at, word_count) = match meta {
                Some(meta) => (
                    meta.title,
                    meta.created_at.unwrap_or(now),
                    meta.updated_at.unwrap_or(now),
                    meta.word_count,
                ),
                None => {
                    let content = (state.s3_get)(&state.bucket_name, &key)
                        .await
                        .ok()
                        .and_then(|bytes| String::from_utf8(bytes).ok())
                        .unwrap_or_default();
                    let title = parse_title_from_content(&content);
                    let word_count = content.split_whitespace().count();
                    (title, now, now, word_count)
                }
            };
            documents.push(DocumentMetadata {
                id,
                title,
                owner_id: user_identifier.to_string(),
                created_at,
                updated_at,
                word_count,
                storage_type: "current".to_string(),
            });
        }
    }

    let named_prefix = format!("{}/named/", base_path);
    if let Ok(keys) = (state.s3_list)(&state.bucket_name, &named_prefix).await {
        for folder in unique_named_folders(keys, &named_prefix) {
            let meta_path = format!("{named_prefix}{folder}/metadata.json");
            let raw = match (state.s3_get)(&state.bucket_name, &meta_path).await {
                Ok(bytes) => String::from_utf8(bytes).unwrap_or_default(),
                Err(_) => String::new(),
            };
            let meta_value: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
            let id = meta_value["id"].as_str().unwrap_or(&folder).to_string();
            let title = meta_value["title"].as_str().unwrap_or(&folder).to_string();
            let created_at = meta_value["created_at"]
                .as_str()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(Utc::now);
            let updated_at = meta_value["updated_at"]
                .as_str()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(Utc::now);
            documents.push(DocumentMetadata {
                id,
                title,
                owner_id: user_identifier.to_string(),
                created_at,
                updated_at,
                word_count: meta_value["word_count"].as_u64().unwrap_or(0) as usize,
                storage_type: "named".to_string(),
            });
        }
    }

    documents.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(documents)
}

pub async fn search_documents_from_drive(
    state: &Arc<PaperState>,
    user_identifier: &str,
    query: &str,
) -> Result<Vec<DocumentMetadata>, String> {
    let documents = list_documents_from_drive(state, user_identifier).await?;
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Ok(documents);
    }
    let mut matches = Vec::new();
    for doc in documents {
        if doc.title.to_lowercase().contains(&needle) {
            matches.push(doc);
            continue;
        }
        if let Ok(Some(full)) = load_document_from_drive(state, user_identifier, &doc.id).await {
            let plain = crate::utils::strip_document_text(&full.content).to_lowercase();
            if plain.contains(&needle) {
                matches.push(doc);
            }
        }
    }
    Ok(matches)
}

pub async fn delete_document_from_drive(
    state: &Arc<PaperState>,
    user_identifier: &str,
    doc_id: &str,
) -> Result<(), String> {
    let safe_id = safe_document_id(doc_id).ok_or_else(|| "Document not found".to_string())?;
    let base_path = get_user_papers_path(user_identifier);
    let current_path = format!("{}/current/{}.md", base_path, safe_id);
    let current_meta = format!("{}/current/{}.metadata.json", base_path, safe_id);
    let history_prefix = format!("{}/history/{}/", base_path, safe_id);
    let current_exists = (state.s3_get)(&state.bucket_name, &current_path)
        .await
        .is_ok();

    let named_prefix = format!("{}/named/", base_path);
    let named_keys = (state.s3_list)(&state.bucket_name, &named_prefix)
        .await
        .unwrap_or_default();
    let mut named_targets = Vec::new();
    for folder in unique_named_folders(named_keys, &named_prefix) {
        let meta_path = format!("{named_prefix}{folder}/metadata.json");
        let raw = (state.s3_get)(&state.bucket_name, &meta_path)
            .await
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .unwrap_or_default();
        let meta: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
        if meta["id"].as_str() == Some(safe_id.as_str()) || folder == safe_id {
            named_targets.push(folder);
        }
    }

    if !current_exists && named_targets.is_empty() {
        return Err("Document not found".to_string());
    }

    if current_exists {
        if let Err(error) = (state.s3_delete)(&state.bucket_name, &current_path).await {
            log::warn!("paper document deletion failed: {error}");
        }
        if let Err(error) = (state.s3_delete)(&state.bucket_name, &current_meta).await {
            log::warn!("paper metadata deletion failed: {error}");
        }
        if let Ok(keys) = (state.s3_list)(&state.bucket_name, &history_prefix).await {
            for key in keys {
                if let Err(error) = (state.s3_delete)(&state.bucket_name, &key).await {
                    log::warn!("paper history deletion failed: {error}");
                }
            }
        }
    }
    for folder in named_targets {
        let prefix = format!("{named_prefix}{folder}/");
        if let Ok(keys) = (state.s3_list)(&state.bucket_name, &prefix).await {
            for key in keys {
                if let Err(error) = (state.s3_delete)(&state.bucket_name, &key).await {
                    log::warn!("paper named deletion failed: {error}");
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "storage_tests.rs"]
mod storage_tests;
