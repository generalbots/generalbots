//! Converts Mastodon integration action parameters into shared publish
//! requests (#4587).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::publishing::{MediaKind, ProviderId, PublishError, PublishRequest};

fn read_value(params: &Value, keys: &[&str]) -> Option<String> {
    let data = params.get("data").filter(|value| value.is_object());
    keys.iter().find_map(|key| {
        let value = params.get(*key).or_else(|| {
            data.and_then(|object| object.get(*key))
        })?;
        match value {
            Value::String(text) => {
                let trimmed = text.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_string())
            }
            Value::Bool(flag) => Some(flag.to_string()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        }
    })
}

fn insert_metadata(metadata: &mut BTreeMap<String, String>, key: &str, value: Option<String>) {
    if let Some(value) = value {
        metadata.insert(key.to_string(), value);
    }
}

fn build_request(
    media_kind: MediaKind,
    asset_url: Option<String>,
    text: Option<String>,
    link: Option<String>,
    metadata: BTreeMap<String, String>,
) -> Result<PublishRequest, PublishError> {
    Ok(PublishRequest {
        source_id: uuid::Uuid::from_u128(0),
        source_kind: "integration_action".to_string(),
        destination: ProviderId::parse("mastodon")?,
        media_kind,
        asset_url,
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

fn collect_metadata(params: &Value) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    insert_metadata(&mut metadata, "alt", read_value(params, &["alt"]));
    insert_metadata(
        &mut metadata,
        "filename",
        read_value(params, &["filename"]),
    );
    insert_metadata(
        &mut metadata,
        "visibility",
        read_value(params, &["visibility"]),
    );
    insert_metadata(
        &mut metadata,
        "spoiler_text",
        read_value(params, &["spoiler_text", "spoiler"]),
    );
    insert_metadata(
        &mut metadata,
        "sensitive",
        read_value(params, &["sensitive"]),
    );
    insert_metadata(
        &mut metadata,
        "language",
        read_value(params, &["language"]),
    );
    insert_metadata(
        &mut metadata,
        "mime_type",
        read_value(params, &["mime_type", "mime"]),
    );
    metadata
}

/// Builds a publish request from `posts.create` action parameters. Supports
/// both the flat `text`/`link`/`image_url`/`video_url` shape and the catalog
/// `data` JSON envelope used by the Integration runner.
pub fn request_from_action_params(params: &Value) -> Result<PublishRequest, PublishError> {
    let text = read_value(params, &["text", "status", "caption"]);
    let link = read_value(params, &["link"]);
    let image_url = read_value(params, &["image_url"]);
    let video_url = read_value(params, &["video_url"]);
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
    build_request(
        media_kind,
        image_url.or(video_url),
        text,
        link,
        collect_metadata(params),
    )
}

/// Builds a media upload request for the `media.upload` action.
pub fn media_request_from_action_params(params: &Value) -> Result<PublishRequest, PublishError> {
    let image_url = read_value(params, &["image_url"]);
    let video_url = read_value(params, &["video_url"]);
    let asset_url = read_value(params, &["asset_url"]);
    if image_url.is_some() && (video_url.is_some() || asset_url.is_some()) {
        return Err(PublishError::InvalidRequest(
            "media.upload accepts one media asset".to_string(),
        ));
    }
    if video_url.is_some() && asset_url.is_some() {
        return Err(PublishError::InvalidRequest(
            "media.upload accepts one media asset".to_string(),
        ));
    }
    let (media_kind, chosen) = if let Some(url) = video_url {
        (MediaKind::Video, Some(url))
    } else if let Some(url) = image_url {
        (MediaKind::Image, Some(url))
    } else if let Some(url) = asset_url {
        let lower = url.to_ascii_lowercase();
        let kind = if lower.ends_with(".mp4")
            || lower.ends_with(".webm")
            || lower.ends_with(".mov")
        {
            MediaKind::Video
        } else {
            MediaKind::Image
        };
        (kind, Some(url))
    } else {
        (MediaKind::Image, None)
    };
    let Some(asset_url) = chosen else {
        return Err(PublishError::MissingAsset);
    };
    let mut metadata = collect_metadata(params);
    if let Some(alt) = read_value(params, &["description"]) {
        metadata.entry("alt".to_string()).or_insert(alt);
    }
    build_request(media_kind, Some(asset_url), None, None, metadata)
}
