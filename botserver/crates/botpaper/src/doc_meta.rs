//! Document id validation and metadata sidecars shared by storage and seed.

use crate::state::PaperState;
use chrono::{DateTime, Utc};
use std::sync::Arc;

/// Reject document ids that could escape the owner's storage prefix. Generated
/// ids (UUIDs, `note-*`, seeded ids) only use ASCII letters, digits, `-`, `_`
/// and `.`; traversal or separators are never valid.
pub fn safe_document_id(doc_id: &str) -> Option<String> {
    let trimmed = doc_id.trim();
    if trimmed.is_empty() || trimmed.len() > 128 || trimmed == "." || trimmed == ".." {
        return None;
    }
    if !trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn safe_named_folder(title: &str) -> String {
    let cleaned: String = title
        .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
        .to_lowercase()
        .chars()
        .take(50)
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    if trimmed.is_empty() {
        "untitled".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn parse_title_from_content(content: &str) -> String {
    content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| line.trim_start_matches('#').trim().to_string())
        .filter(|line| !line.is_empty())
        .unwrap_or_else(|| "Untitled".to_string())
}

pub fn metadata_value(
    id: &str,
    title: &str,
    content: &str,
    storage_type: &str,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "title": title,
        "created_at": created_at.to_rfc3339(),
        "updated_at": updated_at.to_rfc3339(),
        "word_count": content.split_whitespace().count(),
        "storage_type": storage_type,
    })
}

pub async fn write_metadata(
    state: &Arc<PaperState>,
    path: &str,
    value: &serde_json::Value,
) -> Result<(), String> {
    (state.s3_put)(
        &state.bucket_name,
        path,
        value.to_string().into_bytes(),
        Some("application/json"),
    )
    .await
    .map_err(|error| format!("Failed to save metadata: {error}"))
}

pub struct StoredMeta {
    pub title: String,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub word_count: usize,
}

pub async fn read_metadata(state: &Arc<PaperState>, path: &str) -> Option<StoredMeta> {
    let bytes = (state.s3_get)(&state.bucket_name, path).await.ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    Some(StoredMeta {
        title: value["title"]
            .as_str()
            .unwrap_or("Untitled")
            .to_string(),
        created_at: value["created_at"]
            .as_str()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|d| d.with_timezone(&Utc)),
        updated_at: value["updated_at"]
            .as_str()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|d| d.with_timezone(&Utc)),
        word_count: value["word_count"].as_u64().unwrap_or(0) as usize,
    })
}
