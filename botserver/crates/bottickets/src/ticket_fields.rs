//! Request normalization shared by the ticket create/update/comment routes.
//!
//! Keeping these rules pure means the API, the server-rendered UI and the
//! offline tests agree on what a valid status, due date, tag list, KB link set
//! and comment attachment payload looks like.

use super::*;
use serde::Deserialize;

pub(crate) const MAX_COMMENT_ATTACHMENTS: usize = 5;
pub(crate) const MAX_ATTACHMENT_BYTES: usize = 2 * 1024 * 1024;
pub(crate) const MAX_ATTACHMENT_URL_BYTES: usize = 4 * 1024 * 1024;
pub(crate) const MAX_TAGS: usize = 20;

pub(crate) const STATUSES: [&str; 5] = ["open", "pending", "in_progress", "resolved", "closed"];
pub(crate) const PRIORITIES: [&str; 4] = ["low", "medium", "high", "urgent"];

#[derive(Deserialize)]
#[serde(untagged)]
enum TagsInput {
    List(Vec<String>),
    Text(String),
}

/// Accept a JSON array, a comma-separated string or a urlencoded field.
pub(crate) fn deserialize_optional_tags<'de, D>(
    deserializer: D,
) -> Result<Option<Vec<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<TagsInput>::deserialize(deserializer)?;
    Ok(value.map(|input| match input {
        TagsInput::List(items) => normalize_tags(&items),
        TagsInput::Text(text) => {
            let parts: Vec<String> = text.split(',').map(str::to_string).collect();
            normalize_tags(&parts)
        }
    }))
}

pub(crate) fn normalize_tags(raw: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut tags = Vec::new();
    for value in raw {
        let trimmed = value.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 100 {
            continue;
        }
        let key = trimmed.to_lowercase();
        if seen.insert(key) {
            tags.push(trimmed.to_string());
        }
        if tags.len() >= MAX_TAGS {
            break;
        }
    }
    tags
}

pub(crate) fn normalize_status(raw: &str) -> Result<String, (StatusCode, String)> {
    let value = raw.trim().to_ascii_lowercase();
    let alias = match value.as_str() {
        "in-progress" | "inprogress" | "progress" => "in_progress",
        "in progress" => "in_progress",
        other => other,
    };
    if STATUSES.contains(&alias) {
        Ok(alias.to_string())
    } else {
        Err((StatusCode::BAD_REQUEST, format!("Invalid status: {raw}")))
    }
}

pub(crate) fn normalize_priority(raw: &str) -> Result<String, (StatusCode, String)> {
    let value = raw.trim().to_ascii_lowercase();
    let alias = match value.as_str() {
        "normal" => "medium",
        "critical" => "urgent",
        other => other,
    };
    if PRIORITIES.contains(&alias) {
        Ok(alias.to_string())
    } else {
        Err((StatusCode::BAD_REQUEST, format!("Invalid priority: {raw}")))
    }
}

pub(crate) fn parse_due_date(raw: &str) -> Result<Option<DateTime<Utc>>, (StatusCode, String)> {
    let value = raw.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if let Ok(parsed) = DateTime::parse_from_rfc3339(value) {
        return Ok(Some(parsed.with_timezone(&Utc)));
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        if let Some(midnight) = date.and_hms_opt(0, 0, 0) {
            return Ok(Some(midnight.and_utc()));
        }
    }
    if let Ok(local) = chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M") {
        return Ok(Some(local.and_utc()));
    }
    Err((StatusCode::BAD_REQUEST, format!("Invalid due_date: {raw}")))
}

/// Timestamp pair derived from a status transition. Reopening a case clears
/// both terminal stamps; resolving and closing stamp the time they happened.
pub(crate) fn status_timestamps(
    status: &str,
    now: DateTime<Utc>,
    existing_resolved: Option<DateTime<Utc>>,
    existing_closed: Option<DateTime<Utc>>,
) -> (Option<DateTime<Utc>>, Option<DateTime<Utc>>) {
    match status {
        "resolved" => (existing_resolved.or(Some(now)), None),
        "closed" => (
            existing_resolved.or(Some(now)),
            existing_closed.or(Some(now)),
        ),
        _ => (None, None),
    }
}

fn safe_attachment_url(url: &str) -> bool {
    url.starts_with("data:") || url.starts_with("https://") || url.starts_with("http://")
}

fn normalize_attachment_entry(
    entry: &serde_json::Value,
) -> Result<serde_json::Value, (StatusCode, String)> {
    let object = entry
        .as_object()
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Attachment must be an object".to_string()))?;
    let name = object
        .get("name")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .unwrap_or("");
    if name.is_empty() || name.chars().count() > 255 {
        return Err((
            StatusCode::BAD_REQUEST,
            "Attachment name is required (max 255 characters)".to_string(),
        ));
    }
    let url = object
        .get("url")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .trim();
    if url.is_empty() || url.len() > MAX_ATTACHMENT_URL_BYTES {
        return Err((
            StatusCode::BAD_REQUEST,
            "Attachment URL is missing or too large".to_string(),
        ));
    }
    if !safe_attachment_url(url) {
        return Err((
            StatusCode::BAD_REQUEST,
            "Attachment URL must be a data URL or http(s) link".to_string(),
        ));
    }
    let kind = match object.get("kind").and_then(|value| value.as_str()) {
        Some("link") => "link",
        Some("kb") => "kb",
        _ => "file",
    };
    let content_type = object
        .get("content_type")
        .and_then(|value| value.as_str())
        .unwrap_or("application/octet-stream");
    let size = object
        .get("size")
        .and_then(|value| value.as_u64())
        .unwrap_or(0);
    if size as usize > MAX_ATTACHMENT_BYTES {
        return Err((
            StatusCode::BAD_REQUEST,
            "Attachment exceeds the 2 MB limit".to_string(),
        ));
    }
    Ok(serde_json::json!({
        "name": name,
        "url": url,
        "kind": kind,
        "content_type": content_type,
        "size": size,
    }))
}

pub(crate) fn normalize_attachments(
    raw: Option<&serde_json::Value>,
) -> Result<serde_json::Value, (StatusCode, String)> {
    let Some(value) = raw else {
        return Ok(serde_json::json!([]));
    };
    let array = value.as_array().ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "attachments must be an array".to_string(),
        )
    })?;
    if array.len() > MAX_COMMENT_ATTACHMENTS {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("At most {MAX_COMMENT_ATTACHMENTS} attachments are allowed"),
        ));
    }
    let mut normalized = Vec::with_capacity(array.len());
    for entry in array {
        normalized.push(normalize_attachment_entry(entry)?);
    }
    Ok(serde_json::Value::Array(normalized))
}

pub(crate) fn normalize_kb_ids(ids: &[Uuid]) -> Vec<Uuid> {
    let mut seen = std::collections::HashSet::new();
    let mut normalized = Vec::new();
    for id in ids {
        if seen.insert(*id) {
            normalized.push(*id);
        }
    }
    normalized
}

#[cfg(test)]
#[path = "ticket_fields_tests.rs"]
mod ticket_fields_tests;
