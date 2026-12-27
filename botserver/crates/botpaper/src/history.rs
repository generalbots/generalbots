//! Document version history stored next to the working copy.
//!
//! Layout: `users/{owner}/papers/history/{document_id}/{version}.json`.
//! Every snapshot keeps the full Markdown/HTML content plus metadata, is
//! owner-scoped, and the newest [`MAX_VERSIONS`] entries are retained.

use crate::state::PaperState;
use crate::doc_meta::safe_document_id;
use crate::storage::get_user_papers_path;
use crate::models::{DocumentVersion, DocumentVersionSummary};
use chrono::{DateTime, Utc};
use std::sync::Arc;

pub const MAX_VERSIONS: usize = 20;

fn content_hash(value: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in value.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub fn version_id(saved_at: DateTime<Utc>, title: &str, content: &str) -> String {
    let millis = saved_at.timestamp_millis().max(0);
    let hash = content_hash(&format!("{title}\n{content}")) ^ (content_hash(&saved_at.to_rfc3339()));
    format!("{millis:013}-{:08x}", (hash & 0xffff_ffff) as u32)
}

fn history_prefix(owner: &str, doc_id: &str) -> String {
    format!("{}/history/{}/", get_user_papers_path(owner), doc_id)
}

pub fn version_payload(version: &str, doc_id: &str, title: &str, content: &str, saved_at: DateTime<Utc>) -> String {
    let payload = serde_json::json!({
        "version": version,
        "id": doc_id,
        "title": title,
        "content": content,
        "saved_at": saved_at.to_rfc3339(),
        "word_count": content.split_whitespace().count(),
    });
    payload.to_string()
}

/// Write one version object. Callers may use this for deterministic fixtures;
/// normal saves go through [`append_version`].
pub async fn write_version(
    state: &Arc<PaperState>,
    owner: &str,
    doc_id: &str,
    version: &str,
    title: &str,
    content: &str,
    saved_at: DateTime<Utc>,
) -> Result<String, String> {
    let safe_id = safe_document_id(doc_id).ok_or_else(|| "Invalid document id".to_string())?;
    let safe_version = safe_version_id(version).ok_or_else(|| "Invalid version id".to_string())?;
    let path = format!("{}{}.json", history_prefix(owner, &safe_id), safe_version);
    let body = version_payload(&safe_version, &safe_id, title, content, saved_at);
    (state.s3_put)(&state.bucket_name, &path, body.into_bytes(), Some("application/json"))
        .await
        .map_err(|error| format!("Failed to write version history: {error}"))?;
    Ok(path)
}

pub async fn append_version(
    state: &Arc<PaperState>,
    owner: &str,
    doc_id: &str,
    title: &str,
    content: &str,
    saved_at: DateTime<Utc>,
) -> Result<(), String> {
    let version = version_id(saved_at, title, content);
    write_version(state, owner, doc_id, &version, title, content, saved_at).await?;
    prune_versions(state, owner, doc_id).await
}

async fn prune_versions(state: &Arc<PaperState>, owner: &str, doc_id: &str) -> Result<(), String> {
    let safe_id = match safe_document_id(doc_id) {
        Some(id) => id,
        None => return Ok(()),
    };
    let prefix = history_prefix(owner, &safe_id);
    let keys = match (state.s3_list)(&state.bucket_name, &prefix).await {
        Ok(keys) => keys,
        Err(_) => return Ok(()),
    };
    let mut versions: Vec<String> = keys
        .into_iter()
        .filter(|key| key.ends_with(".json"))
        .filter_map(|key| key.strip_prefix(&prefix).map(str::to_string))
        .filter_map(|name| name.strip_suffix(".json").map(str::to_string))
        .collect();
    versions.sort();
    if versions.len() <= MAX_VERSIONS {
        return Ok(());
    }
    let remove_count = versions.len() - MAX_VERSIONS;
    for name in versions.into_iter().take(remove_count) {
        let path = format!("{prefix}{name}.json");
        if let Err(error) = (state.s3_delete)(&state.bucket_name, &path).await {
            log::warn!("paper version prune failed for {path}: {error}");
        }
    }
    Ok(())
}

pub fn safe_version_id(version: &str) -> Option<String> {
    let trimmed = version.trim();
    if trimmed.is_empty() || trimmed.len() > 96 || trimmed == "." || trimmed == ".." {
        return None;
    }
    if !trimmed.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.')) {
        return None;
    }
    Some(trimmed.to_string())
}

pub async fn load_version(
    state: &Arc<PaperState>,
    owner: &str,
    doc_id: &str,
    version: &str,
) -> Result<Option<DocumentVersion>, String> {
    let safe_id = safe_document_id(doc_id).ok_or_else(|| "Invalid document id".to_string())?;
    let safe_version = safe_version_id(version).ok_or_else(|| "Invalid version id".to_string())?;
    let path = format!("{}{}.json", history_prefix(owner, &safe_id), safe_version);
    match (state.s3_get)(&state.bucket_name, &path).await {
        Ok(bytes) => {
            let text = String::from_utf8(bytes).map_err(|error| error.to_string())?;
            let parsed: DocumentVersion =
                serde_json::from_str(&text).map_err(|error| format!("Invalid version payload: {error}"))?;
            Ok(Some(parsed))
        }
        Err(_) => Ok(None),
    }
}

pub async fn list_versions(
    state: &Arc<PaperState>,
    owner: &str,
    doc_id: &str,
) -> Result<Vec<DocumentVersionSummary>, String> {
    let safe_id = safe_document_id(doc_id).ok_or_else(|| "Invalid document id".to_string())?;
    let prefix = history_prefix(owner, &safe_id);
    let keys = match (state.s3_list)(&state.bucket_name, &prefix).await {
        Ok(keys) => keys,
        Err(_) => return Ok(Vec::new()),
    };
    let mut summaries = Vec::new();
    for key in keys {
        if !key.ends_with(".json") {
            continue;
        }
        let bytes = match (state.s3_get)(&state.bucket_name, &key).await {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        let text = match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => continue,
        };
        let version: DocumentVersion = match serde_json::from_str(&text) {
            Ok(version) => version,
            Err(_) => continue,
        };
        let preview: String = crate::utils::strip_document_text(&version.content)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let preview = if preview.chars().count() > 120 {
            format!("{}…", preview.chars().take(120).collect::<String>())
        } else {
            preview
        };
        summaries.push(DocumentVersionSummary {
            version: version.version,
            saved_at: version.saved_at,
            title: version.title,
            word_count: version.word_count,
            preview,
        });
    }
    summaries.sort_by(|a, b| b.saved_at.cmp(&a.saved_at).then_with(|| b.version.cmp(&a.version)));
    Ok(summaries)
}
