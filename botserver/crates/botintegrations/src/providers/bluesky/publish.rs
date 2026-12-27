//! Bluesky destination adapter for the shared publishing contract (#4581).
//!
//! Text posts carry AT Protocol rich-text facets, images upload via
//! `com.atproto.repo.uploadBlob`, and videos use the documented
//! `app.bsky.video.uploadVideo` + `app.bsky.video.getJobStatus` polling flow
//! before the post record embeds the returned blob.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::{json, Map, Value};

use super::client::{AtpTransport, BlueskyClient, BlueskySession};
use super::connection::BlueskyCredentials;
use super::limits::{
    build_facets, image_mime, is_mp4, metadata_u64, parse_image_dimensions,
    parse_mp4_duration_secs, validate_aspect_ratio, validate_image_size, validate_text,
    validate_video_duration, validate_video_size, MAX_IMAGE_BYTES, MAX_VIDEO_BYTES,
};
use crate::publishing::{
    AdapterOutcome, MediaKind, PublishAdapter, PublishError, PublishRequest,
};

struct PreparedImage {
    bytes: Vec<u8>,
    mime: &'static str,
    width: u32,
    height: u32,
}

struct PreparedVideo {
    bytes: Vec<u8>,
    filename: String,
    width: Option<u32>,
    height: Option<u32>,
}

fn compose_text(request: &PublishRequest) -> String {
    let mut text = request.caption.as_deref().unwrap_or("").trim().to_string();
    let link = request
        .link
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(link) = link {
        if !text.contains(link) {
            if text.is_empty() {
                text = link.to_string();
            } else {
                text.push('\n');
                text.push_str(link);
            }
        }
    }
    text
}

fn alt_text(request: &PublishRequest) -> String {
    request
        .metadata
        .get("alt")
        .map(|value| value.chars().take(1_000).collect())
        .unwrap_or_default()
}

fn safe_video_filename(request: &PublishRequest) -> String {
    let raw = request
        .metadata
        .get("filename")
        .map(String::as_str)
        .unwrap_or("video.mp4");
    let base = raw.rsplit('/').next().unwrap_or("video.mp4");
    let cleaned: String = base
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
        .take(120)
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return "video.mp4".to_string();
    }
    if cleaned.contains('.') {
        cleaned
    } else {
        format!("{cleaned}.mp4")
    }
}

fn map_client_error(error: String) -> PublishError {
    if let Some(detail) = error.strip_prefix("invalid_request:") {
        return PublishError::InvalidRequest(detail.trim().to_string());
    }
    if let Some(limit) = error.strip_prefix("asset_too_large:") {
        if let Ok(parsed) = limit.trim().parse::<u64>() {
            return PublishError::AssetTooLarge { limit: parsed };
        }
    }
    PublishError::ProviderFailure(error)
}

async fn load_asset(
    client: &BlueskyClient,
    request: &PublishRequest,
    max_bytes: u64,
) -> Result<Vec<u8>, PublishError> {
    if let Some(bytes) = request.asset_bytes.as_ref() {
        if !bytes.is_empty() {
            if bytes.len() as u64 > max_bytes {
                return Err(PublishError::AssetTooLarge { limit: max_bytes });
            }
            return Ok(bytes.clone());
        }
    }
    let Some(url) = request
        .asset_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Err(PublishError::MissingAsset);
    };
    match client.fetch_asset(url, max_bytes).await {
        Ok(bytes) => {
            if bytes.len() as u64 > max_bytes {
                Err(PublishError::AssetTooLarge { limit: max_bytes })
            } else {
                Ok(bytes)
            }
        }
        Err(error)
            if error.starts_with("response_too_large")
                || error.starts_with("asset_too_large") =>
        {
            Err(PublishError::AssetTooLarge { limit: max_bytes })
        }
        Err(error) => Err(map_client_error(error)),
    }
}

async fn prepare_image(
    client: &BlueskyClient,
    request: &PublishRequest,
) -> Result<PreparedImage, PublishError> {
    let bytes = load_asset(client, request, MAX_IMAGE_BYTES).await?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(PublishError::AssetTooLarge {
            limit: MAX_IMAGE_BYTES,
        });
    }
    validate_image_size(bytes.len() as u64).map_err(PublishError::InvalidRequest)?;
    let mime = image_mime(&bytes).ok_or_else(|| {
        PublishError::InvalidRequest(
            "bluesky image must be PNG, JPEG, GIF or WebP".to_string(),
        )
    })?;
    let dimensions = parse_image_dimensions(&bytes);
    let (width, height) = match dimensions {
        Some(dims) => (dims.width, dims.height),
        None => (
            metadata_u64(&request.metadata, &["width"])
                .and_then(|value| u32::try_from(value).ok())
                .unwrap_or(0),
            metadata_u64(&request.metadata, &["height"])
                .and_then(|value| u32::try_from(value).ok())
                .unwrap_or(0),
        ),
    };
    if width == 0 || height == 0 {
        return Err(PublishError::InvalidRequest(
            "bluesky image dimensions could not be determined".to_string(),
        ));
    }
    validate_aspect_ratio(width, height, "bluesky image")
        .map_err(PublishError::InvalidRequest)?;
    Ok(PreparedImage {
        bytes,
        mime,
        width,
        height,
    })
}

async fn prepare_video(
    client: &BlueskyClient,
    request: &PublishRequest,
) -> Result<PreparedVideo, PublishError> {
    if let Some(mime) = request
        .metadata
        .get("mime_type")
        .or_else(|| request.metadata.get("mime"))
    {
        if !mime.trim().eq_ignore_ascii_case("video/mp4") {
            return Err(PublishError::InvalidRequest(
                "bluesky video must use video/mp4".to_string(),
            ));
        }
    }
    let bytes = load_asset(client, request, MAX_VIDEO_BYTES).await?;
    if bytes.len() as u64 > MAX_VIDEO_BYTES {
        return Err(PublishError::AssetTooLarge {
            limit: MAX_VIDEO_BYTES,
        });
    }
    validate_video_size(bytes.len() as u64).map_err(PublishError::InvalidRequest)?;
    if !is_mp4(&bytes) {
        return Err(PublishError::InvalidRequest(
            "bluesky video must be an MP4 file".to_string(),
        ));
    }
    let duration = metadata_u64(&request.metadata, &["duration_secs", "duration_seconds"])
        .or_else(|| parse_mp4_duration_secs(&bytes))
        .ok_or_else(|| {
            PublishError::InvalidRequest(
                "bluesky video duration could not be determined".to_string(),
            )
        })?;
    validate_video_duration(duration).map_err(PublishError::InvalidRequest)?;
    let width = metadata_u64(&request.metadata, &["width"])
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0);
    let height = metadata_u64(&request.metadata, &["height"])
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0);
    if let (Some(width), Some(height)) = (width, height) {
        validate_aspect_ratio(width, height, "bluesky video")
            .map_err(PublishError::InvalidRequest)?;
    }
    Ok(PreparedVideo {
        bytes,
        filename: safe_video_filename(request),
        width,
        height,
    })
}

async fn upload_image_embed(
    client: &BlueskyClient,
    session: &BlueskySession,
    prepared: &PreparedImage,
    alt: &str,
) -> Result<Value, PublishError> {
    let blob = client
        .upload_blob(&session.access_jwt, &prepared.bytes, prepared.mime)
        .await
        .map_err(map_client_error)?;
    Ok(json!({
        "$type": "app.bsky.embed.images",
        "images": [{
            "alt": alt,
            "image": blob,
            "aspectRatio": { "width": prepared.width, "height": prepared.height }
        }]
    }))
}

async fn upload_video_embed(
    client: &BlueskyClient,
    session: &BlueskySession,
    prepared: &PreparedVideo,
    alt: &str,
) -> Result<Value, PublishError> {
    let job = client
        .upload_video(
            &session.access_jwt,
            &session.pds_host,
            &session.did,
            &prepared.bytes,
            &prepared.filename,
        )
        .await
        .map_err(map_client_error)?;
    let blob = client
        .wait_for_video(&session.access_jwt, &session.pds_host, job)
        .await
        .map_err(map_client_error)?;
    let mut embed = Map::new();
    embed.insert("$type".to_string(), json!("app.bsky.embed.video"));
    embed.insert("video".to_string(), blob);
    if !alt.is_empty() {
        embed.insert("alt".to_string(), json!(alt));
    }
    if let (Some(width), Some(height)) = (prepared.width, prepared.height) {
        embed.insert(
            "aspectRatio".to_string(),
            json!({ "width": width, "height": height }),
        );
    }
    Ok(Value::Object(embed))
}

pub fn permalink_for(uri: &str, handle: &str) -> Option<String> {
    let rkey = uri.rsplit('/').next().filter(|value| !value.is_empty())?;
    Some(format!(
        "https://bsky.app/profile/{}/post/{}",
        urlencoding::encode(handle),
        urlencoding::encode(rkey),
    ))
}

/// Shared implementation used by both the publishing outbox adapter and the
/// `posts.create` integration action.
pub async fn publish_bluesky_request(
    client: &BlueskyClient,
    credentials: &BlueskyCredentials,
    request: &PublishRequest,
) -> Result<AdapterOutcome, PublishError> {
    credentials.validate().map_err(PublishError::InvalidRequest)?;
    let text = compose_text(request);
    if matches!(request.media_kind, MediaKind::Text | MediaKind::Link)
        && text.trim().is_empty()
    {
        return Err(PublishError::InvalidRequest(
            "text publish requires a caption".to_string(),
        ));
    }
    validate_text(&text).map_err(PublishError::InvalidRequest)?;
    let facets = build_facets(&text);
    let alt = alt_text(request);
    let prepared_image = if request.media_kind == MediaKind::Image {
        Some(prepare_image(client, request).await?)
    } else {
        None
    };
    let prepared_video = if request.media_kind == MediaKind::Video {
        Some(prepare_video(client, request).await?)
    } else {
        None
    };
    let session = client
        .create_session(credentials)
        .await
        .map_err(map_client_error)?;
    let embed = if let Some(image) = prepared_image.as_ref() {
        Some(upload_image_embed(client, &session, image, &alt).await?)
    } else if let Some(video) = prepared_video.as_ref() {
        Some(upload_video_embed(client, &session, video, &alt).await?)
    } else {
        None
    };
    let mut record = Map::new();
    record.insert("$type".to_string(), json!("app.bsky.feed.post"));
    record.insert("text".to_string(), json!(text));
    record.insert(
        "createdAt".to_string(),
        json!(chrono::Utc::now().to_rfc3339()),
    );
    if !facets.is_empty() {
        record.insert("facets".to_string(), Value::Array(facets));
    }
    if let Some(embed) = embed {
        record.insert("embed".to_string(), embed);
    }
    let created = client
        .create_record(&session.access_jwt, &session.did, Value::Object(record))
        .await
        .map_err(map_client_error)?;
    let permalink = permalink_for(&created.uri, &session.handle);
    Ok(AdapterOutcome {
        remote_id: created.uri,
        permalink,
        async_job_id: None,
    })
}

#[derive(Clone)]
pub struct BlueskyPublishAdapter {
    client: BlueskyClient,
    credentials: BlueskyCredentials,
}

impl BlueskyPublishAdapter {
    pub fn new(transport: Arc<dyn AtpTransport>, credentials: BlueskyCredentials) -> Self {
        Self {
            client: BlueskyClient::new(transport),
            credentials,
        }
    }

    pub fn with_client(client: BlueskyClient, credentials: BlueskyCredentials) -> Self {
        Self {
            client,
            credentials,
        }
    }
}

impl PublishAdapter for BlueskyPublishAdapter {
    fn provider(&self) -> &str {
        "bluesky"
    }

    fn publish<'a>(
        &'a self,
        request: &'a PublishRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AdapterOutcome, PublishError>> + Send + 'a>> {
        Box::pin(async move {
            publish_bluesky_request(&self.client, &self.credentials, request).await
        })
    }
}
