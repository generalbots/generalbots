//! Converts LinkedIn Organic integration action parameters into shared
//! publish requests (#4578).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::publishing::{MediaKind, PublishError, PublishRequest, ProviderId};

fn read_value(params: &Value, data: Option<&Value>, keys: &[&str]) -> Option<String> {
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
}

/// Builds a publish request from `posts.create` action parameters. Supports
/// both flat fields (`text`/`commentary`, `link`, `image_url`, `video_url`,
/// `author`, `member_id`, `organization_id`) and the catalog `data` JSON
/// envelope used by the Integration runner.
pub fn request_from_action_params(params: &Value) -> Result<PublishRequest, PublishError> {
    let data = params.get("data").filter(|value| value.is_object());
    let text = read_value(params, data, &["commentary", "text", "caption"]);
    let link = read_value(params, data, &["link"]);
    let image_url = read_value(params, data, &["image_url"]);
    let video_url = read_value(params, data, &["video_url"]);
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
    let author = read_value(params, data, &["author", "author_urn", "target_author"]);
    let member_id = read_value(params, data, &["member_id", "target_account"]);
    let organization_id = read_value(
        params,
        data,
        &["organization_id", "page_id", "target_page"],
    );
    let mut target_account = member_id;
    let mut target_page = organization_id;
    if let Some(author) = author {
        let lowered = author.to_ascii_lowercase();
        let organization = lowered
            .starts_with("urn:li:organization:")
            || lowered.starts_with("organization:");
        let member = lowered.starts_with("urn:li:person:")
            || lowered.starts_with("urn:li:member:")
            || lowered.starts_with("member:")
            || lowered.starts_with("person:");
        if organization {
            let raw = author
                .strip_prefix("urn:li:organization:")
                .or_else(|| author.strip_prefix("organization:"))
                .unwrap_or(author.as_str())
                .to_string();
            if target_page.is_none() {
                target_page = Some(raw);
            }
        } else if member {
            if target_account.is_none() {
                target_account = Some(author);
            }
        } else if target_account.is_none() && target_page.is_none() {
            target_account = Some(author);
        }
    }
    if target_account.is_some() && target_page.is_some() {
        return Err(PublishError::InvalidRequest(
            "posts.create accepts either a member author or an organization page, not both"
                .to_string(),
        ));
    }
    let mut metadata = BTreeMap::new();
    for key in [
        "alt",
        "filename",
        "mime_type",
        "mime",
        "duration_secs",
        "duration_seconds",
        "visibility",
    ] {
        if let Some(value) = read_value(params, data, &[key]) {
            metadata.insert(key.to_string(), value);
        }
    }
    let idempotency_key =
        read_value(params, data, &["idempotency_key"]).unwrap_or_else(|| "integration-action".to_string());
    let destination = ProviderId::parse("linkedin_organic")?;
    Ok(PublishRequest {
        source_id: uuid::Uuid::from_u128(0x4578),
        source_kind: "integration_action".to_string(),
        destination,
        media_kind,
        asset_url: image_url.or(video_url),
        asset_bytes: None,
        caption: text,
        link,
        schedule_at: None,
        target_account,
        target_page,
        target_channel: None,
        metadata,
        idempotency_key,
    })
}
