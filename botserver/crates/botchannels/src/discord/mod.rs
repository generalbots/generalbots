pub(crate) use crate::{ ChannelAccount, ChannelCredentials, ChannelError, ChannelProvider, ChannelType, PostContent, PostResult, };
pub(crate) use serde::{Deserialize, Serialize};
pub(crate) use std::sync::Arc;

mod transport;
pub use transport::{
    DiscordFile, DiscordRequest, DiscordResponse, DiscordTransport, ReqwestDiscordTransport,
    JSON_RESPONSE_CAP,
};

/// Existing Discord channel provider, now backed by a transport seam so the
/// Integrations publishing adapter (#4589) reuses the same message logic.
#[derive(Clone)]
pub struct DiscordProvider {
    transport: Arc<dyn DiscordTransport>,
    base_url: String,
    verify_webhook_dns: bool,
}

impl DiscordProvider {
    pub fn new() -> Self {
        Self {
            transport: Arc::new(ReqwestDiscordTransport::new()),
            base_url: "https://discord.com/api/v10".to_string(),
            verify_webhook_dns: true,
        }
    }

    /// Builds a provider around an injected transport (used by offline tests).
    pub fn with_transport(transport: Arc<dyn DiscordTransport>) -> Self {
        Self {
            transport,
            base_url: "https://discord.com/api/v10".to_string(),
            verify_webhook_dns: false,
        }
    }

    pub fn with_base_url(mut self, base_url: &str) -> Self {
        self.base_url = base_url.trim_end_matches('/').to_string();
        self
    }

    pub fn with_webhook_dns_check(mut self, enabled: bool) -> Self {
        self.verify_webhook_dns = enabled;
        self
    }
}

impl Default for DiscordProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DiscordAttachmentPayload {
    pub id: u32,
    pub filename: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MessageContent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embeds: Option<Vec<DiscordEmbed>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<DiscordAttachmentPayload>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tts: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct WebhookContent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embeds: Option<Vec<DiscordEmbed>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<DiscordAttachmentPayload>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tts: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DiscordEmbed {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<EmbedImage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<EmbedImage>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub fields: Vec<EmbedField>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footer: Option<EmbedFooter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EmbedImage {
    pub url: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EmbedField {
    pub name: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline: Option<bool>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EmbedFooter {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DiscordMessage {
    pub id: String,
    pub channel_id: String,
    #[serde(default)]
    pub guild_id: Option<String>,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub timestamp: String,
    #[serde(default)]
    pub author: Option<DiscordUser>,
}

#[derive(Debug, Deserialize)]
pub struct DiscordUser {
    pub id: String,
    pub username: String,
    #[serde(default)]
    pub discriminator: String,
    #[serde(default)]
    pub bot: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Guild {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Debug, Serialize)]
struct CreateDMChannel {
    recipient_id: String,
}

pub struct DiscordBotConfig {
    pub token: String,
    pub application_id: String,
    pub guild_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct GuildChannel {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub channel_type: u8,
    pub guild_id: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    pub position: Option<i32>,
    pub topic: Option<String>,
}

mod send_message;
mod channel_type;
mod send_dm;
mod is_text_channel;

pub use send_message::{parse_webhook_url, validate_webhook_url};

pub(super) fn valid_snowflake_id(raw: &str) -> bool {
    !raw.is_empty() && raw.len() <= 32 && raw.bytes().all(|byte| byte.is_ascii_digit())
}

pub(super) fn checked_id<'a>(raw: &'a str, label: &str) -> Result<&'a str, ChannelError> {
    if valid_snowflake_id(raw) {
        Ok(raw)
    } else {
        Err(ChannelError::ApiError {
            code: Some("invalid_request".to_string()),
            message: format!("Discord {label} is invalid"),
        })
    }
}

#[cfg(test)]
#[path = "webhook_tests.rs"]
mod webhook_tests;
