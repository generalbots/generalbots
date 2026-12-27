//! Telegram destination adapter for the shared publishing contract (#4582).
//!
//! Reuses `botchannels::telegram::TelegramProvider` for the official Bot API
//! (`sendMessage`, `sendPhoto`, `sendVideo`). Text, captions, image/video size
//! and MIME types are validated locally before any provider request; provider
//! permission, rate-limit and chat errors are returned explicitly.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use botchannels::telegram::{
    message_permalink, validate_chat_id, TelegramMessage, TelegramProvider, TelegramTransport,
};
use botchannels::ChannelError;

use super::connection::TelegramCredentials;
use super::limits::{
    safe_attachment_filename, validate_caption, validate_image_size, validate_image_type,
    validate_text, validate_video_size, validate_video_type, MAX_CAPTION_CHARS, MAX_IMAGE_BYTES,
    MAX_TEXT_CHARS, MAX_VIDEO_BYTES,
};
use crate::publishing::{AdapterOutcome, MediaKind, PublishAdapter, PublishError, PublishRequest};

struct PreparedAttachment {
    mime: &'static str,
    filename: String,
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

fn extension_for(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "video/mp4" => "mp4",
        _ => "bin",
    }
}

fn map_channel_error(error: ChannelError, attachment_limit: Option<u64>) -> PublishError {
    match error {
        ChannelError::RateLimited { retry_after } => {
            let detail = match retry_after {
                Some(seconds) => format!("telegram rate limited; retry after {seconds} seconds"),
                None => "telegram rate limited; retry later".to_string(),
            };
            PublishError::ProviderFailure(detail)
        }
        ChannelError::AuthenticationFailed(_) => {
            PublishError::ProviderFailure("telegram bot token was rejected".to_string())
        }
        ChannelError::ContentTooLong { .. } => PublishError::CaptionTooLong {
            limit: MAX_TEXT_CHARS,
        },
        ChannelError::ApiError { code, message } => {
            let status = code.unwrap_or_default();
            if status == "429" {
                PublishError::ProviderFailure("telegram rate limited; retry later".to_string())
            } else if status == "401" {
                PublishError::ProviderFailure("telegram bot token was rejected".to_string())
            } else if status == "403" {
                PublishError::ProviderFailure(
                    "telegram permission denied for the selected chat".to_string(),
                )
            } else if status == "chat_not_found" {
                PublishError::ProviderFailure("telegram target chat was not found".to_string())
            } else if status == "file_too_large" || status == "413" {
                match attachment_limit {
                    Some(limit) => PublishError::AssetTooLarge { limit },
                    None => PublishError::ProviderFailure(
                        "telegram rejected the file as too large".to_string(),
                    ),
                }
            } else if status == "invalid_request" {
                PublishError::InvalidRequest(message)
            } else if status == "400" {
                PublishError::ProviderFailure("telegram rejected the request".to_string())
            } else {
                PublishError::ProviderFailure("telegram provider request failed".to_string())
            }
        }
        ChannelError::NetworkError(_) => {
            PublishError::ProviderFailure("telegram network request failed".to_string())
        }
        _ => PublishError::ProviderFailure("telegram provider request failed".to_string()),
    }
}

async fn load_asset(
    provider: &TelegramProvider,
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
        Err(error) => Err(map_channel_error(error, None)),
    }
}

async fn prepare_image(
    provider: &TelegramProvider,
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
        bytes,
        limit: MAX_IMAGE_BYTES,
    })
}

async fn prepare_video(
    provider: &TelegramProvider,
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
        bytes,
        limit: MAX_VIDEO_BYTES,
    })
}

fn selected_chat(
    credentials: &TelegramCredentials,
    request: &PublishRequest,
) -> Result<String, PublishError> {
    let requested = request
        .target_channel
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let configured = credentials.chat_id.as_deref();
    if let (Some(configured), Some(requested)) = (configured, requested) {
        if configured != requested {
            return Err(PublishError::InvalidRequest(
                "target_channel does not match the selected Telegram chat".to_string(),
            ));
        }
    }
    let selected = configured.or(requested).ok_or_else(|| {
        PublishError::InvalidRequest(
            "telegram chat_id is required; select a channel or group in Integrations".to_string(),
        )
    })?;
    validate_chat_id(selected).map_err(PublishError::InvalidRequest)
}

fn media_caption(request: &PublishRequest) -> Result<Option<String>, PublishError> {
    let caption = compose_text(request);
    if caption.trim().is_empty() {
        return Ok(None);
    }
    if caption.chars().count() > MAX_CAPTION_CHARS {
        return Err(PublishError::CaptionTooLong {
            limit: MAX_CAPTION_CHARS,
        });
    }
    validate_caption(&caption).map_err(PublishError::InvalidRequest)?;
    Ok(Some(caption))
}

fn outcome_for(message: TelegramMessage, chat_id: &str) -> AdapterOutcome {
    let message_id = message.message_id.to_string();
    let target = message
        .chat
        .as_ref()
        .and_then(|chat| chat.username.as_deref())
        .map(|username| format!("@{username}"))
        .unwrap_or_else(|| chat_id.to_string());
    let permalink = message_permalink(&target, &message_id);
    AdapterOutcome {
        remote_id: message_id,
        permalink,
        async_job_id: None,
    }
}

/// Shared implementation used by the publishing outbox adapter and tests.
pub async fn publish_telegram_request(
    provider: &TelegramProvider,
    credentials: &TelegramCredentials,
    request: &PublishRequest,
) -> Result<AdapterOutcome, PublishError> {
    credentials
        .validate()
        .map_err(PublishError::InvalidRequest)?;
    let chat_id = selected_chat(credentials, request)?;
    match request.media_kind {
        MediaKind::Text | MediaKind::Link => {
            let text = compose_text(request);
            if text.trim().is_empty() {
                return Err(PublishError::InvalidRequest(
                    "text publish requires a caption".to_string(),
                ));
            }
            let count = text.chars().count();
            if count > MAX_TEXT_CHARS {
                return Err(PublishError::CaptionTooLong {
                    limit: MAX_TEXT_CHARS,
                });
            }
            validate_text(&text).map_err(PublishError::InvalidRequest)?;
            let message = provider
                .send_message(&credentials.bot_token, &chat_id, &text)
                .await
                .map_err(|error| map_channel_error(error, None))?;
            Ok(outcome_for(message, &chat_id))
        }
        MediaKind::Image => {
            let caption = media_caption(request)?;
            let PreparedAttachment {
                mime,
                filename,
                bytes,
                limit,
            } = prepare_image(provider, request).await?;
            let message = provider
                .send_photo(
                    &credentials.bot_token,
                    &chat_id,
                    caption.as_deref(),
                    bytes,
                    mime,
                    &filename,
                )
                .await
                .map_err(|error| map_channel_error(error, Some(limit)))?;
            Ok(outcome_for(message, &chat_id))
        }
        MediaKind::Video => {
            let caption = media_caption(request)?;
            let PreparedAttachment {
                mime,
                filename,
                bytes,
                limit,
            } = prepare_video(provider, request).await?;
            let message = provider
                .send_video(
                    &credentials.bot_token,
                    &chat_id,
                    caption.as_deref(),
                    bytes,
                    mime,
                    &filename,
                )
                .await
                .map_err(|error| map_channel_error(error, Some(limit)))?;
            Ok(outcome_for(message, &chat_id))
        }
    }
}

#[derive(Clone)]
pub struct TelegramPublishAdapter {
    provider: TelegramProvider,
    credentials: TelegramCredentials,
}

impl TelegramPublishAdapter {
    pub fn new(transport: Arc<dyn TelegramTransport>, credentials: TelegramCredentials) -> Self {
        Self {
            provider: TelegramProvider::with_transport(transport),
            credentials,
        }
    }

    pub fn with_provider(provider: TelegramProvider, credentials: TelegramCredentials) -> Self {
        Self {
            provider,
            credentials,
        }
    }
}

impl PublishAdapter for TelegramPublishAdapter {
    fn provider(&self) -> &str {
        "telegram"
    }

    fn publish<'a>(
        &'a self,
        request: &'a PublishRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AdapterOutcome, PublishError>> + Send + 'a>> {
        Box::pin(async move {
            publish_telegram_request(&self.provider, &self.credentials, request).await
        })
    }
}
