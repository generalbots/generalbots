//! Telegram Bot API publishing provider (#4582).
//!
//! Text, photo and video publishing plus channel/group discovery and
//! administrator checks for the Integrations Telegram destination. Network I/O
//! goes through [`TelegramTransport`] so offline tests never call the live Bot
//! API. Bot tokens travel only in the request URL path and are never logged or
//! returned in errors.

use std::sync::Arc;

pub mod api;
pub mod channel_type;
mod error;
pub mod transport;

pub use api::{
    TelegramChat, TelegramChatMember, TelegramMessage, TelegramUser,
};
pub use transport::{
    ReqwestTelegramTransport, TelegramFile, TelegramRequest, TelegramResponse, TelegramTransport,
    JSON_RESPONSE_CAP,
};

/// Official Telegram Bot API origin.
pub const TELEGRAM_API_BASE: &str = "https://api.telegram.org";
/// `sendMessage` text ceiling (characters).
pub const TELEGRAM_MAX_TEXT_CHARS: usize = 4096;
/// `sendPhoto` and `sendVideo` caption ceiling (characters).
pub const TELEGRAM_MAX_CAPTION_CHARS: usize = 1024;
/// Bot API photo upload ceiling (10 MiB).
pub const TELEGRAM_MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
/// Bot API video upload ceiling (50 MiB).
pub const TELEGRAM_MAX_VIDEO_BYTES: u64 = 50 * 1024 * 1024;
/// Longest Telegram bot token accepted from Vault.
pub const TELEGRAM_MAX_TOKEN_LEN: usize = 512;
/// Longest Telegram chat selector accepted (`-100...` or `@channel`).
pub const TELEGRAM_MAX_CHAT_ID_LEN: usize = 64;

/// Bot API token validation shared by connection setup, discovery and publish.
pub fn validate_bot_token(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("telegram bot_token is required".to_string());
    }
    if trimmed.len() > TELEGRAM_MAX_TOKEN_LEN {
        return Err(format!(
            "telegram bot_token must be at most {TELEGRAM_MAX_TOKEN_LEN} characters"
        ));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control() || matches!(ch, '/' | '?' | '#' | '\\' | '%'))
    {
        return Err("telegram bot_token must not contain whitespace or URL separators".to_string());
    }
    if !trimmed
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'_' | b'-' | b'.'))
    {
        return Err("telegram bot_token contains invalid characters".to_string());
    }
    Ok(trimmed.to_string())
}

/// Chat selector validation: numeric chat id (`-100...`, group id) or
/// `@channelusername`.
pub fn validate_chat_id(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("telegram chat_id is required".to_string());
    }
    if trimmed.len() > TELEGRAM_MAX_CHAT_ID_LEN
        || trimmed.chars().any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err("telegram chat_id is invalid".to_string());
    }
    if let Some(username) = trimmed.strip_prefix('@') {
        let valid = username.len() >= 4
            && username.len() <= 32
            && username
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
        if !valid {
            return Err(
                "telegram chat username must be 4-32 letters, digits or underscores".to_string(),
            );
        }
        return Ok(trimmed.to_string());
    }
    let digits = trimmed.strip_prefix('-').unwrap_or(trimmed);
    let valid = !digits.is_empty()
        && digits.len() <= 20
        && digits.bytes().all(|byte| byte.is_ascii_digit());
    if !valid {
        return Err("telegram chat_id must be a numeric id or @channel username".to_string());
    }
    Ok(trimmed.to_string())
}

/// Message permalink for public `@channels` and private `-100...` chats.
pub fn message_permalink(chat_id: &str, message_id: &str) -> Option<String> {
    let chat = chat_id.trim();
    let message = message_id.trim();
    if message.is_empty() || !message.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if let Some(username) = chat.strip_prefix('@') {
        if username.is_empty() {
            return None;
        }
        return Some(format!("https://t.me/{username}/{message}"));
    }
    let internal = chat.strip_prefix("-100")?;
    if internal.is_empty() || !internal.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(format!("https://t.me/c/{internal}/{message}"))
}

/// Supported publishing target chat kinds (channel/group broadcasts).
pub fn chat_type_supported(chat_type: &str) -> bool {
    matches!(chat_type, "channel" | "group" | "supergroup")
}

/// True when the bot member record can post to the chat kind.
pub fn member_can_post(chat_type: &str, member: &TelegramChatMember) -> bool {
    let status = member.status.trim().to_ascii_lowercase();
    match status.as_str() {
        "creator" => true,
        "administrator" => {
            if chat_type == "channel" {
                member.can_post_messages != Some(false)
            } else {
                member.can_send_messages != Some(false)
            }
        }
        "member" => chat_type != "channel",
        "restricted" => {
            if chat_type == "channel" {
                member.can_post_messages == Some(true)
            } else {
                member.can_send_messages == Some(true)
            }
        }
        _ => false,
    }
}

/// Provider backed by the official Telegram Bot API.
#[derive(Clone)]
pub struct TelegramProvider {
    pub(super) transport: Arc<dyn TelegramTransport>,
    pub(super) base_url: String,
}

impl TelegramProvider {
    pub fn new() -> Self {
        Self {
            transport: Arc::new(ReqwestTelegramTransport::new()),
            base_url: TELEGRAM_API_BASE.to_string(),
        }
    }

    /// Builds a provider around an injected transport (used by offline tests).
    pub fn with_transport(transport: Arc<dyn TelegramTransport>) -> Self {
        Self {
            transport,
            base_url: TELEGRAM_API_BASE.to_string(),
        }
    }

    pub fn with_base_url(mut self, base_url: &str) -> Self {
        self.base_url = base_url.trim_end_matches('/').to_string();
        self
    }

    pub(super) fn method_url(&self, bot_token: &str, method: &str) -> String {
        format!("{}/bot{}/{}", self.base_url, bot_token.trim(), method)
    }
}

impl Default for TelegramProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChannelProvider;

    #[test]
    fn provider_limits_match_telegram_bot_api() {
        let provider = TelegramProvider::new();
        assert_eq!(provider.channel_type(), crate::ChannelType::Telegram);
        assert_eq!(provider.max_text_length(), 4_096);
        assert!(provider.supports_images());
        assert!(provider.supports_video());
        assert!(provider.supports_links());
    }

    #[test]
    fn telegram_identifiers_and_permalinks_are_validated() {
        assert!(validate_bot_token("123456:ABCdef_ghi-klm").is_ok());
        assert!(validate_bot_token("").is_err());
        assert!(validate_bot_token("token/with/slash").is_err());
        assert!(validate_bot_token("token with space").is_err());
        assert_eq!(validate_chat_id(" -1001234567890 ").as_deref(), Ok("-1001234567890"));
        assert!(validate_chat_id("@updates_channel").is_ok());
        assert!(validate_chat_id("bad chat").is_err());
        assert_eq!(
            message_permalink("-1001234567890", "42").as_deref(),
            Some("https://t.me/c/1234567890/42")
        );
        assert_eq!(
            message_permalink("@updates", "42").as_deref(),
            Some("https://t.me/updates/42")
        );
        assert!(message_permalink("-12345", "42").is_none());
        assert!(member_can_post(
            "channel",
            &TelegramChatMember {
                status: "administrator".to_string(),
                can_post_messages: Some(true),
                can_send_messages: None,
            }
        ));
        assert!(!member_can_post(
            "channel",
            &TelegramChatMember {
                status: "member".to_string(),
                can_post_messages: None,
                can_send_messages: None,
            }
        ));
    }
}
