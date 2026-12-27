//! Mastodon destination adapter for the shared publishing contract (#4587).
//!
//! Status publishing validates text, visibility, spoiler text and media
//! locally, uploads one image or video through the media API (polling
//! asynchronous processing), then creates the status with the media id.
//! Every request targets the connection's pinned HTTPS instance origin and
//! provider errors are mapped to static, credential-free messages.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::{json, Map, Value};

use super::client::{MastodonClient, MastodonTransport};
use super::connection::MastodonCredentials;
use super::errors::map_client_error;
use super::limits::{
    metadata_flag, safe_filename, validate_alt_text, validate_image_size, validate_image_type,
    validate_language, validate_spoiler_text, validate_text, validate_video_size,
    validate_video_type, validate_visibility, MAX_IMAGE_BYTES, MAX_TEXT_CHARS, MAX_VIDEO_BYTES,
};
use crate::publishing::{
    AdapterOutcome, MediaKind, PublishAdapter, PublishError, PublishRequest,
};

struct PreparedMedia {
    bytes: Vec<u8>,
    mime: &'static str,
    filename: String,
    description: String,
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

fn alt_text(request: &PublishRequest) -> Result<String, PublishError> {
    let text = request
        .metadata
        .get("alt")
        .or_else(|| request.metadata.get("description"))
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    validate_alt_text(&text).map_err(PublishError::InvalidRequest)?;
    Ok(text)
}

fn extension_for(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "video/quicktime" => "mov",
        _ => "bin",
    }
}

async fn load_asset(
    client: &MastodonClient,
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
            if error.contains("response_too_large") || error.starts_with("asset_too_large") =>
        {
            Err(PublishError::AssetTooLarge { limit: max_bytes })
        }
        Err(error) => Err(map_client_error(error)),
    }
}

async fn prepare_image(
    client: &MastodonClient,
    request: &PublishRequest,
) -> Result<PreparedMedia, PublishError> {
    let bytes = load_asset(client, request, MAX_IMAGE_BYTES).await?;
    validate_image_size(bytes.len() as u64).map_err(|detail| {
        if bytes.len() as u64 > MAX_IMAGE_BYTES {
            PublishError::AssetTooLarge { limit: MAX_IMAGE_BYTES }
        } else {
            PublishError::InvalidRequest(detail)
        }
    })?;
    let mime =
        validate_image_type(&bytes, &request.metadata).map_err(PublishError::InvalidRequest)?;
    let filename = safe_filename(
        request.metadata.get("filename").map(String::as_str),
        "image",
        extension_for(mime),
    );
    Ok(PreparedMedia {
        bytes,
        mime,
        filename,
        description: alt_text(request)?,
    })
}

async fn prepare_video(
    client: &MastodonClient,
    request: &PublishRequest,
) -> Result<PreparedMedia, PublishError> {
    let bytes = load_asset(client, request, MAX_VIDEO_BYTES).await?;
    validate_video_size(bytes.len() as u64).map_err(|detail| {
        if bytes.len() as u64 > MAX_VIDEO_BYTES {
            PublishError::AssetTooLarge { limit: MAX_VIDEO_BYTES }
        } else {
            PublishError::InvalidRequest(detail)
        }
    })?;
    let mime =
        validate_video_type(&bytes, &request.metadata).map_err(PublishError::InvalidRequest)?;
    let filename = safe_filename(
        request.metadata.get("filename").map(String::as_str),
        "video",
        extension_for(mime),
    );
    Ok(PreparedMedia {
        bytes,
        mime,
        filename,
        description: alt_text(request)?,
    })
}

async fn prepare_media(
    client: &MastodonClient,
    request: &PublishRequest,
) -> Result<Option<PreparedMedia>, PublishError> {
    match request.media_kind {
        MediaKind::Image => Ok(Some(prepare_image(client, request).await?)),
        MediaKind::Video => Ok(Some(prepare_video(client, request).await?)),
        MediaKind::Text | MediaKind::Link => Ok(None),
    }
}

fn status_payload(
    request: &PublishRequest,
    text: &str,
    media_id: Option<&str>,
) -> Result<Value, PublishError> {
    let visibility =
        validate_visibility(request.metadata.get("visibility").map(String::as_str))
            .map_err(PublishError::InvalidRequest)?;
    let spoiler = request
        .metadata
        .get("spoiler_text")
        .or_else(|| request.metadata.get("spoiler"))
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    if !spoiler.is_empty() {
        validate_spoiler_text(&spoiler).map_err(PublishError::InvalidRequest)?;
    }
    let language =
        validate_language(request.metadata.get("language").map(String::as_str))
            .map_err(PublishError::InvalidRequest)?;
    let sensitive = metadata_flag(&request.metadata, &["sensitive"]);
    let mut payload = Map::new();
    if !text.is_empty() {
        payload.insert("status".to_string(), json!(text));
    }
    payload.insert("visibility".to_string(), json!(visibility));
    if !spoiler.is_empty() {
        payload.insert("spoiler_text".to_string(), json!(spoiler));
    }
    if sensitive {
        payload.insert("sensitive".to_string(), json!(true));
    }
    if let Some(language) = language {
        payload.insert("language".to_string(), json!(language));
    }
    if let Some(media_id) = media_id {
        payload.insert("media_ids".to_string(), json!([media_id]));
    }
    Ok(Value::Object(payload))
}

fn status_permalink(value: &Value, base_url: &str) -> Option<String> {
    let base = reqwest::Url::parse(base_url).ok();
    if let Some(url) = value
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| url.starts_with("https://"))
    {
        if let Ok(parsed) = reqwest::Url::parse(url) {
            let same_origin = base.as_ref().is_some_and(|origin| {
                parsed.scheme() == "https"
                    && parsed.host_str() == origin.host_str()
                    && parsed.port_or_known_default() == origin.port_or_known_default()
                    && parsed.username().is_empty()
                    && parsed.password().is_none()
            });
            if same_origin {
                return Some(url.to_string());
            }
        }
    }
    let id = value.get("id").and_then(Value::as_str)?.trim();
    if id.is_empty() {
        return None;
    }
    let encoded_id = urlencoding::encode(id);
    if let Some(acct) = value
        .pointer("/account/acct")
        .and_then(Value::as_str)
        .or_else(|| value.pointer("/account/username").and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let encoded_acct = urlencoding::encode(acct).replace("%40", "@");
        return Some(format!(
            "{}/@{}/{}",
            base_url.trim_end_matches('/'),
            encoded_acct,
            encoded_id
        ));
    }
    Some(format!(
        "{}/web/statuses/{}",
        base_url.trim_end_matches('/'),
        encoded_id
    ))
}

/// Shared implementation used by the publishing outbox adapter and the
/// `posts.create` integration action.
pub async fn publish_mastodon_request(
    client: &MastodonClient,
    credentials: &MastodonCredentials,
    request: &PublishRequest,
) -> Result<AdapterOutcome, PublishError> {
    credentials
        .validate()
        .map_err(PublishError::InvalidRequest)?;
    let text = compose_text(request);
    if matches!(request.media_kind, MediaKind::Text | MediaKind::Link)
        && text.trim().is_empty()
    {
        return Err(PublishError::InvalidRequest(
            "text publish requires a caption".to_string(),
        ));
    }
    if let Err(detail) = validate_text(&text) {
        return Err(if text.chars().count() > MAX_TEXT_CHARS {
            PublishError::CaptionTooLong {
                limit: MAX_TEXT_CHARS,
            }
        } else {
            PublishError::InvalidRequest(detail)
        });
    }
    let prepared = prepare_media(client, request).await?;
    let media_id = match prepared.as_ref() {
        Some(media) => Some(
            client
                .upload_media(
                    &credentials.access_token,
                    &media.bytes,
                    media.mime,
                    &media.filename,
                    &media.description,
                )
                .await
                .map_err(map_client_error)?,
        ),
        None => None,
    };
    let payload = status_payload(request, &text, media_id.as_deref())?;
    let created = client
        .create_status(&credentials.access_token, &payload)
        .await
        .map_err(map_client_error)?;
    let remote_id = created
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            PublishError::ProviderFailure(
                "mastodon status response did not include an id".to_string(),
            )
        })?;
    let permalink = status_permalink(&created, &credentials.base_url);
    Ok(AdapterOutcome {
        remote_id,
        permalink,
        async_job_id: None,
    })
}

/// Uploads one media attachment for the `media.upload` action and returns its
/// media id after asynchronous processing completes.
pub async fn upload_mastodon_media(
    client: &MastodonClient,
    credentials: &MastodonCredentials,
    request: &PublishRequest,
) -> Result<String, PublishError> {
    credentials
        .validate()
        .map_err(PublishError::InvalidRequest)?;
    let media = prepare_media(client, request).await?.ok_or_else(|| {
        PublishError::InvalidRequest(
            "mastodon media upload requires an image or video asset".to_string(),
        )
    })?;
    client
        .upload_media(
            &credentials.access_token,
            &media.bytes,
            media.mime,
            &media.filename,
            &media.description,
        )
        .await
        .map_err(map_client_error)
}

#[derive(Clone)]
pub struct MastodonPublishAdapter {
    client: MastodonClient,
    credentials: MastodonCredentials,
}

impl MastodonPublishAdapter {
    pub fn new(
        transport: Arc<dyn MastodonTransport>,
        credentials: MastodonCredentials,
    ) -> Result<Self, PublishError> {
        credentials
            .validate()
            .map_err(PublishError::InvalidRequest)?;
        let client = MastodonClient::new(transport, &credentials.base_url)
            .map_err(PublishError::InvalidRequest)?;
        Ok(Self {
            client,
            credentials,
        })
    }

    pub fn with_client(client: MastodonClient, credentials: MastodonCredentials) -> Self {
        Self {
            client,
            credentials,
        }
    }
}

impl PublishAdapter for MastodonPublishAdapter {
    fn provider(&self) -> &str {
        "mastodon"
    }

    fn publish<'a>(
        &'a self,
        request: &'a PublishRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AdapterOutcome, PublishError>> + Send + 'a>> {
        Box::pin(async move {
            publish_mastodon_request(&self.client, &self.credentials, request).await
        })
    }
}
