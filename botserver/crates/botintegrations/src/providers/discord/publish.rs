//! Discord destination adapter for the shared publishing contract (#4589).
//!
//! Reuses `botchannels::discord::DiscordProvider` for the actual REST calls
//! (webhook or bot-token channel messages, multipart attachments and message
//! permalink construction). Text, images and videos are validated locally
//! before any provider request so limits and MIME errors are explicit.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use botchannels::discord::{
    DiscordAttachmentPayload, DiscordFile, DiscordProvider, DiscordTransport, MessageContent,
    WebhookContent,
};
use botchannels::ChannelError;

use super::connection::DiscordCredentials;
use super::limits::{
    safe_attachment_filename, validate_image_size, validate_image_type, validate_text,
    validate_video_size, validate_video_type, MAX_IMAGE_BYTES, MAX_TEXT_CHARS, MAX_VIDEO_BYTES,
};
use crate::publishing::{AdapterOutcome, MediaKind, PublishAdapter, PublishError, PublishRequest};

struct PreparedAttachment {
    mime: &'static str,
    filename: String,
    description: Option<String>,
    bytes: Vec<u8>,
    limit: u64,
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

fn alt_text(request: &PublishRequest) -> Option<String> {
    request
        .metadata
        .get("alt")
        .map(|value| value.chars().take(1_000).collect::<String>())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn extension_for(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        _ => "bin",
    }
}

fn map_channel_error(error: ChannelError, attachment_limit: Option<u64>) -> PublishError {
    match error {
        ChannelError::RateLimited { retry_after } => {
            let detail = match retry_after {
                Some(seconds) => format!("discord rate limited; retry after {seconds} seconds"),
                None => "discord rate limited; retry later".to_string(),
            };
            PublishError::ProviderFailure(detail)
        }
        ChannelError::AuthenticationFailed(_) => {
            PublishError::ProviderFailure("discord credentials were rejected".to_string())
        }
        ChannelError::ContentTooLong { .. } => PublishError::CaptionTooLong {
            limit: MAX_TEXT_CHARS,
        },
        ChannelError::ApiError { code, message } => {
            let status = code.unwrap_or_default();
            if status.contains("429") {
                PublishError::ProviderFailure("discord rate limited; retry later".to_string())
            } else if status.contains("413") {
                match attachment_limit {
                    Some(limit) => PublishError::AssetTooLarge { limit },
                    None => PublishError::ProviderFailure(
                        "discord rejected the request as too large".to_string(),
                    ),
                }
            } else if status.contains("401") {
                PublishError::ProviderFailure("discord credentials were rejected".to_string())
            } else if status.contains("403") {
                PublishError::ProviderFailure(
                    "discord permission denied for the selected channel".to_string(),
                )
            } else if status.contains("404") {
                PublishError::ProviderFailure(
                    "discord channel or webhook was not found".to_string(),
                )
            } else if status == "invalid_request" {
                PublishError::InvalidRequest(message)
            } else {
                PublishError::ProviderFailure("discord provider request failed".to_string())
            }
        }
        ChannelError::NetworkError(_) => {
            PublishError::ProviderFailure("discord network request failed".to_string())
        }
        _ => PublishError::ProviderFailure("discord provider request failed".to_string()),
    }
}

async fn load_asset(
    provider: &DiscordProvider,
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
    match provider.fetch_asset(url, max_bytes).await {
        Ok(bytes) => {
            if bytes.len() as u64 > max_bytes {
                Err(PublishError::AssetTooLarge { limit: max_bytes })
            } else {
                Ok(bytes)
            }
        }
        Err(ChannelError::ApiError { code, .. })
            if code.as_deref() == Some("asset_too_large") =>
        {
            Err(PublishError::AssetTooLarge { limit: max_bytes })
        }
        Err(ChannelError::ApiError { code, message })
            if code.as_deref() == Some("invalid_asset_url") =>
        {
            Err(PublishError::InvalidRequest(message))
        }
        Err(ChannelError::ApiError { code, .. })
            if code.as_deref().is_some_and(|status| status.contains("413")) =>
        {
            Err(PublishError::AssetTooLarge { limit: max_bytes })
        }
        Err(error) => Err(map_channel_error(error, None)),
    }
}

async fn prepare_image(
    provider: &DiscordProvider,
    request: &PublishRequest,
) -> Result<PreparedAttachment, PublishError> {
    let bytes = load_asset(provider, request, MAX_IMAGE_BYTES).await?;
    validate_image_size(bytes.len() as u64).map_err(|detail| {
        if bytes.len() as u64 > MAX_IMAGE_BYTES {
            PublishError::AssetTooLarge { limit: MAX_IMAGE_BYTES }
        } else {
            PublishError::InvalidRequest(detail)
        }
    })?;
    let mime = validate_image_type(&bytes, &request.metadata).map_err(PublishError::InvalidRequest)?;
    let filename = safe_attachment_filename(
        request.metadata.get("filename").map(String::as_str),
        "image",
        extension_for(mime),
    );
    Ok(PreparedAttachment {
        mime,
        filename,
        description: alt_text(request),
        bytes,
        limit: MAX_IMAGE_BYTES,
    })
}

async fn prepare_video(
    provider: &DiscordProvider,
    request: &PublishRequest,
) -> Result<PreparedAttachment, PublishError> {
    let bytes = load_asset(provider, request, MAX_VIDEO_BYTES).await?;
    validate_video_size(bytes.len() as u64).map_err(|detail| {
        if bytes.len() as u64 > MAX_VIDEO_BYTES {
            PublishError::AssetTooLarge { limit: MAX_VIDEO_BYTES }
        } else {
            PublishError::InvalidRequest(detail)
        }
    })?;
    let mime = validate_video_type(&bytes, &request.metadata).map_err(PublishError::InvalidRequest)?;
    let filename = safe_attachment_filename(
        request.metadata.get("filename").map(String::as_str),
        "video",
        extension_for(mime),
    );
    Ok(PreparedAttachment {
        mime,
        filename,
        description: alt_text(request),
        bytes,
        limit: MAX_VIDEO_BYTES,
    })
}

fn selected_channel(
    credentials: &DiscordCredentials,
    request: &PublishRequest,
) -> Result<Option<String>, PublishError> {
    let requested = request
        .target_channel
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let configured = credentials.channel_id.as_deref();
    if let (Some(configured), Some(requested)) = (configured, requested) {
        if configured != requested {
            return Err(PublishError::InvalidRequest(
                "target_channel does not match the selected Discord channel".to_string(),
            ));
        }
    }
    if credentials.webhook_url.is_some() && requested.is_some() && configured.is_none() {
        return Err(PublishError::InvalidRequest(
            "discord webhook connections post to the webhook's fixed channel".to_string(),
        ));
    }
    let selected = configured.or(requested);
    if let Some(channel_id) = selected {
        if !channel_id.bytes().all(|byte| byte.is_ascii_digit()) || channel_id.len() > 32 {
            return Err(PublishError::InvalidRequest(
                "discord target_channel must be a numeric channel id".to_string(),
            ));
        }
    }
    Ok(selected.map(str::to_string))
}

async fn validate_bot_channel(
    provider: &DiscordProvider,
    token: &str,
    channel_id: &str,
    expected_guild: Option<&str>,
) -> Result<(), PublishError> {
    let channel = provider
        .get_channel(token, channel_id)
        .await
        .map_err(|error| map_channel_error(error, None))?;
    if !channel.is_writable_channel() {
        return Err(PublishError::InvalidRequest(
            "discord channel must be a text or announcement channel".to_string(),
        ));
    }
    if let (Some(expected), Some(actual)) = (expected_guild, channel.guild_id.as_deref()) {
        if expected != actual {
            return Err(PublishError::InvalidRequest(
                "discord channel does not belong to the selected guild".to_string(),
            ));
        }
    }
    Ok(())
}

/// Shared implementation used by the publishing outbox adapter and tests.
pub async fn publish_discord_request(
    provider: &DiscordProvider,
    credentials: &DiscordCredentials,
    request: &PublishRequest,
) -> Result<AdapterOutcome, PublishError> {
    credentials
        .validate()
        .map_err(PublishError::InvalidRequest)?;
    let text = compose_text(request);
    if request.media_kind == MediaKind::Text && text.trim().is_empty() {
        return Err(PublishError::InvalidRequest(
            "text publish requires a caption".to_string(),
        ));
    }
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(PublishError::CaptionTooLong {
            limit: MAX_TEXT_CHARS,
        });
    }
    validate_text(&text).map_err(PublishError::InvalidRequest)?;
    let channel_id = selected_channel(credentials, request)?;
    let prepared = match request.media_kind {
        MediaKind::Image => Some(prepare_image(provider, request).await?),
        MediaKind::Video => Some(prepare_video(provider, request).await?),
        MediaKind::Text | MediaKind::Link => None,
    };
    let link = request
        .link
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let embeds = DiscordProvider::link_embeds(link, &[]);
    let embeds = if embeds.is_empty() {
        None
    } else {
        Some(embeds)
    };
    let attachments = prepared.as_ref().map(|asset| {
        vec![DiscordAttachmentPayload {
            id: 0,
            filename: asset.filename.clone(),
            description: asset.description.clone(),
        }]
    });
    let content_text = if text.is_empty() {
        None
    } else {
        Some(text.clone())
    };
    let attachment_limit = prepared.as_ref().map(|asset| asset.limit);
    let files = match prepared {
        Some(asset) => vec![DiscordFile {
            filename: asset.filename,
            content_type: asset.mime.to_string(),
            bytes: asset.bytes,
            description: asset.description,
        }],
        None => Vec::new(),
    };

    let message = if let Some(webhook_url) = credentials.webhook_url.as_deref() {
        let webhook = WebhookContent {
            content: content_text,
            username: None,
            avatar_url: None,
            embeds,
            attachments,
            tts: Some(false),
        };
        let message = provider
            .send_webhook_message_with_files(webhook_url, &webhook, files)
            .await
            .map_err(|error| map_channel_error(error, attachment_limit))?;
        if let Some(expected) = credentials.channel_id.as_deref() {
            if message.channel_id.as_str() != expected {
                return Err(PublishError::ProviderFailure(
                    "discord webhook posted to an unexpected channel".to_string(),
                ));
            }
        }
        message
    } else {
        let token = credentials.bot_token.as_deref().ok_or_else(|| {
            PublishError::InvalidRequest("discord bot_token is required".to_string())
        })?;
        let channel = channel_id.as_deref().ok_or_else(|| {
            PublishError::InvalidRequest(
                "discord channel_id is required; select a channel in Integrations".to_string(),
            )
        })?;
        validate_bot_channel(provider, token, channel, credentials.guild_id.as_deref()).await?;
        let content = MessageContent {
            content: content_text,
            embeds,
            attachments,
            tts: Some(false),
        };
        let message = provider
            .send_message_with_files(token, channel, &content, files)
            .await
            .map_err(|error| map_channel_error(error, attachment_limit))?;
        if message.channel_id.as_str() != channel {
            return Err(PublishError::ProviderFailure(
                "discord responded with a different channel id".to_string(),
            ));
        }
        message
    };
    let guild_id = credentials
        .guild_id
        .as_deref()
        .or(message.guild_id.as_deref());
    let permalink = DiscordProvider::message_permalink(
        guild_id,
        &message.channel_id,
        &message.id,
    );
    Ok(AdapterOutcome {
        remote_id: message.id,
        permalink: Some(permalink),
        async_job_id: None,
    })
}

#[derive(Clone)]
pub struct DiscordPublishAdapter {
    provider: DiscordProvider,
    credentials: DiscordCredentials,
}

impl DiscordPublishAdapter {
    pub fn new(transport: Arc<dyn DiscordTransport>, credentials: DiscordCredentials) -> Self {
        Self {
            provider: DiscordProvider::with_transport(transport),
            credentials,
        }
    }

    pub fn with_provider(provider: DiscordProvider, credentials: DiscordCredentials) -> Self {
        Self {
            provider,
            credentials,
        }
    }
}

impl PublishAdapter for DiscordPublishAdapter {
    fn provider(&self) -> &str {
        "discord"
    }

    fn publish<'a>(
        &'a self,
        request: &'a PublishRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AdapterOutcome, PublishError>> + Send + 'a>> {
        Box::pin(async move {
            publish_discord_request(&self.provider, &self.credentials, request).await
        })
    }
}
