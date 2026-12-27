//! Maps `reddit.posts.create` action parameters onto the shared publish
//! request contract (#4588). Params are accepted either directly or under the
//! legacy `data` JSON object; unknown media kinds fail explicitly.

use std::collections::BTreeMap;

use serde_json::Value;
use uuid::Uuid;

use crate::providers::rest_client;
use crate::publishing::{MediaKind, ProviderId, PublishRequest};

const ACTION_SOURCE_ID: u128 = 0x4588;
const DEFAULT_IDEMPOTENCY_KEY: &str = "reddit-action";

fn source_object(params: &Value) -> &Value {
    params
        .get("data")
        .filter(|value| value.is_object())
        .unwrap_or(params)
}

fn text_field(object: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        let value = object.get(*key)?;
        match value {
            Value::String(text) => {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                }
            }
            Value::Bool(flag) => Some(flag.to_string()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        }
    })
}

fn required_text(object: &Value, keys: &[&str], label: &str, max_len: usize) -> Result<String, String> {
    let raw = text_field(object, keys)
        .ok_or_else(|| rest_client::invalid(format!("{label} is required")))?;
    if raw.chars().count() > max_len {
        return Err(rest_client::invalid(format!(
            "{label} must be at most {max_len} characters"
        )));
    }
    Ok(raw)
}

fn parse_kind(raw: Option<&str>, object: &Value) -> Result<MediaKind, String> {
    let kind = match raw.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => value.to_ascii_lowercase(),
        None => {
            if text_field(object, &["video_url"]).is_some() {
                "video".to_string()
            } else if text_field(object, &["image_url"]).is_some() {
                "image".to_string()
            } else if text_field(object, &["url", "link"]).is_some() {
                "link".to_string()
            } else {
                "text".to_string()
            }
        }
    };
    match kind.as_str() {
        "self" | "text" | "selftext" => Ok(MediaKind::Text),
        "link" => Ok(MediaKind::Link),
        "image" => Ok(MediaKind::Image),
        "video" | "videogif" => Ok(MediaKind::Video),
        _ => Err(rest_client::invalid(
            "kind must be self, link, image or video".to_string(),
        )),
    }
}

/// Builds a deterministic publish request from integration action params.
pub fn request_from_action_params(params: &Value) -> Result<PublishRequest, String> {
    let object = source_object(params);
    let subreddit = required_text(object, &["subreddit", "sr"], "subreddit", 100)?;
    let title = required_text(object, &["title"], "title", 300)?;
    let kind = parse_kind(text_field(object, &["kind", "post_kind"]).as_deref(), object)?;
    let mut metadata = BTreeMap::new();
    metadata.insert("title".to_string(), title.clone());
    for (key, aliases) in [
        ("nsfw", &["nsfw"][..]),
        ("spoiler", &["spoiler"][..]),
        ("flair_id", &["flair_id"][..]),
        ("flair_text", &["flair_text"][..]),
        ("mime_type", &["mime_type", "mime"][..]),
        ("filename", &["filename"][..]),
    ] {
        if let Some(value) = text_field(object, aliases) {
            if value.chars().count() <= 512 {
                metadata.insert(key.to_string(), value);
            }
        }
    }
    let (link, asset_url) = match kind {
        MediaKind::Text => {
            let body = text_field(object, &["content", "text", "selftext"]).unwrap_or_default();
            metadata.insert("body".to_string(), body);
            (None, None)
        }
        MediaKind::Link => {
            let link = text_field(object, &["url", "link", "content"]).ok_or_else(|| {
                rest_client::invalid("link posts require url".to_string())
            })?;
            (Some(link), None)
        }
        MediaKind::Image => {
            let image = text_field(object, &["image_url", "url", "asset_url"]).ok_or_else(|| {
                rest_client::invalid("image posts require image_url".to_string())
            })?;
            (None, Some(image))
        }
        MediaKind::Video => {
            let video = text_field(object, &["video_url", "url", "asset_url"]).ok_or_else(|| {
                rest_client::invalid("video posts require video_url".to_string())
            })?;
            (None, Some(video))
        }
    };
    let idempotency_key = text_field(object, &["idempotency_key"])
        .filter(|value| value.chars().count() <= 200)
        .unwrap_or_else(|| DEFAULT_IDEMPOTENCY_KEY.to_string());
    Ok(PublishRequest {
        source_id: Uuid::from_u128(ACTION_SOURCE_ID),
        source_kind: "integration_action".to_string(),
        destination: ProviderId::parse("reddit")
            .map_err(|_| rest_client::invalid("reddit provider id is invalid".to_string()))?,
        media_kind: kind,
        asset_url,
        asset_bytes: None,
        caption: Some(title),
        link,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: Some(subreddit),
        metadata,
        idempotency_key,
    })
}
