//! Converts integration action parameters into shared publish requests (#4581).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::publishing::{MediaKind, PublishError, PublishRequest};

/// Builds a publish request from `posts.create` action parameters. Supports
/// both the flat `text`/`link`/`image_url`/`video_url` shape and the catalog
/// `data` JSON envelope used by the Integration runner.
pub fn request_from_action_params(
    params: &Value,
) -> Result<PublishRequest, PublishError> {
    let data = params.get("data").filter(|value| value.is_object());
    let read = |keys: &[&str]| -> Option<String> {
        keys.iter().find_map(|key| {
            params
                .get(*key)
                .and_then(Value::as_str)
                .or_else(|| {
                    data.and_then(|object| object.get(*key))
                        .and_then(Value::as_str)
                })
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
    };
    let text = read(&["text", "caption"]);
    let link = read(&["link"]);
    let image_url = read(&["image_url"]);
    let video_url = read(&["video_url"]);
    if image_url.is_some() && video_url.is_some() {
        return Err(PublishError::InvalidRequest(
            "posts.create accepts either image_url or video_url, not both".to_string(),
        ));
    }
    let media_kind = if video_url.is_some() {
        MediaKind::Video
    } else if image_url.is_some() {
        MediaKind::Image
    } else if link.is_some() && text.is_none() {
        MediaKind::Link
    } else {
        MediaKind::Text
    };
    let mut metadata = BTreeMap::new();
    if let Some(alt) = read(&["alt"]) {
        metadata.insert("alt".to_string(), alt);
    }
    if let Some(filename) = read(&["filename"]) {
        metadata.insert("filename".to_string(), filename);
    }
    let destination = crate::publishing::ProviderId::parse("bluesky")?;
    Ok(PublishRequest {
        source_id: uuid::Uuid::from_u128(0),
        source_kind: "integration_action".to_string(),
        destination,
        media_kind,
        asset_url: image_url.or(video_url),
        asset_bytes: None,
        caption: text,
        link,
        schedule_at: None,
        target_account: None,
        target_page: None,
        target_channel: None,
        metadata,
        idempotency_key: "integration-action".to_string(),
    })
}
