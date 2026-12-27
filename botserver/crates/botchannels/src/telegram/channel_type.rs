//! Legacy `ChannelProvider` implementation backed by the Telegram Bot API.

use super::{
    message_permalink, validate_bot_token, validate_chat_id, TelegramMessage, TelegramProvider,
    TELEGRAM_MAX_IMAGE_BYTES, TELEGRAM_MAX_TEXT_CHARS, TELEGRAM_MAX_VIDEO_BYTES,
};
use crate::{
    ChannelAccount, ChannelCredentials, ChannelError, ChannelProvider, ChannelType, PostContent,
    PostResult,
};

fn detect_image_mime(bytes: &[u8]) -> (&'static str, &'static str) {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        ("image/png", "png")
    } else {
        ("image/jpeg", "jpg")
    }
}

fn text_with_extras(content: &PostContent) -> String {
    let mut text = content.text.clone().unwrap_or_default();
    if let Some(link) = content
        .link
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if !text.contains(link) {
            if text.is_empty() {
                text = link.to_string();
            } else {
                text.push('\n');
                text.push_str(link);
            }
        }
    }
    if !content.hashtags.is_empty() {
        let tags = content
            .hashtags
            .iter()
            .map(|tag| {
                if tag.starts_with('#') {
                    tag.clone()
                } else {
                    format!("#{tag}")
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        if text.is_empty() {
            text = tags;
        } else {
            text.push_str("\n\n");
            text.push_str(&tags);
        }
    }
    text
}

fn channel_credentials(
    account: &ChannelAccount,
) -> Result<(String, String), ChannelError> {
    let (token, chat) = match &account.credentials {
        ChannelCredentials::ApiKey { api_key, api_secret } => (
            api_key.clone(),
            api_secret.clone().or_else(|| {
                account
                    .settings
                    .custom
                    .get("chat_id")
                    .and_then(|value| value.as_str())
                    .map(str::to_string)
            }),
        ),
        ChannelCredentials::Custom { data } => (
            data.get("bot_token")
                .or_else(|| data.get("telegram-bot-token"))
                .cloned()
                .unwrap_or_default(),
            data.get("chat_id")
                .or_else(|| data.get("channel_id"))
                .cloned(),
        ),
        _ => {
            return Err(ChannelError::AuthenticationFailed(
                "Invalid credentials type for Telegram".to_string(),
            ))
        }
    };
    let token = validate_bot_token(&token).map_err(ChannelError::AuthenticationFailed)?;
    let chat = chat
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            ChannelError::AuthenticationFailed("Telegram chat_id is required".to_string())
        })?;
    let chat = validate_chat_id(chat).map_err(|detail| ChannelError::ApiError {
        code: Some("invalid_request".to_string()),
        message: detail,
    })?;
    Ok((token, chat))
}

fn result_for(message: TelegramMessage, chat_id: &str) -> PostResult {
    let message_id = message.message_id.to_string();
    let target = message
        .chat
        .as_ref()
        .and_then(|chat| chat.username.as_deref())
        .map(|username| format!("@{username}"))
        .unwrap_or_else(|| chat_id.to_string());
    let url = message_permalink(&target, &message_id);
    PostResult::success(ChannelType::Telegram, message_id, url)
}

#[async_trait::async_trait]
impl ChannelProvider for TelegramProvider {
    fn channel_type(&self) -> ChannelType {
        ChannelType::Telegram
    }

    fn max_text_length(&self) -> usize {
        TELEGRAM_MAX_TEXT_CHARS
    }

    fn supports_images(&self) -> bool {
        true
    }

    fn supports_video(&self) -> bool {
        true
    }

    fn supports_links(&self) -> bool {
        true
    }

    async fn post(
        &self,
        account: &ChannelAccount,
        content: &PostContent,
    ) -> Result<PostResult, ChannelError> {
        let (token, chat_id) = channel_credentials(account)?;
        let full_text = text_with_extras(content);
        let text_length = full_text.chars().count();
        if text_length > self.max_text_length() {
            return Err(ChannelError::ContentTooLong {
                max_length: self.max_text_length(),
                actual_length: text_length,
            });
        }
        if let Some(video_url) = content
            .video_url
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            let bytes = self.fetch_asset(video_url, TELEGRAM_MAX_VIDEO_BYTES).await?;
            let caption = if full_text.trim().is_empty() {
                None
            } else {
                Some(full_text.as_str())
            };
            let message = self
                .send_video(&token, &chat_id, caption, bytes, "video/mp4", "video.mp4")
                .await?;
            return Ok(result_for(message, &chat_id));
        }
        if let Some(image_url) = content
            .image_urls
            .iter()
            .map(|value| value.trim())
            .find(|value| !value.is_empty())
        {
            let bytes = self.fetch_asset(image_url, TELEGRAM_MAX_IMAGE_BYTES).await?;
            let (mime, extension) = detect_image_mime(&bytes);
            let filename = format!("image.{extension}");
            let caption = if full_text.trim().is_empty() {
                None
            } else {
                Some(full_text.as_str())
            };
            let message = self
                .send_photo(&token, &chat_id, caption, bytes, mime, &filename)
                .await?;
            return Ok(result_for(message, &chat_id));
        }
        let message = self.send_message(&token, &chat_id, &full_text).await?;
        Ok(result_for(message, &chat_id))
    }

    async fn validate_credentials(
        &self,
        credentials: &ChannelCredentials,
    ) -> Result<bool, ChannelError> {
        let token = match credentials {
            ChannelCredentials::ApiKey { api_key, .. } => api_key.as_str(),
            ChannelCredentials::Custom { data } => match data
                .get("bot_token")
                .or_else(|| data.get("telegram-bot-token"))
            {
                Some(token) => token.as_str(),
                None => return Ok(false),
            },
            _ => return Ok(false),
        };
        match self.get_me(token).await {
            Ok(_) => Ok(true),
            Err(ChannelError::AuthenticationFailed(_)) => Ok(false),
            Err(error) => Err(error),
        }
    }

    async fn refresh_token(&self, _account: &mut ChannelAccount) -> Result<(), ChannelError> {
        Ok(())
    }
}
