//! Discord publishing destination (#4589).
//!
//! Connection setup accepts a Discord webhook URL or a bot token plus
//! channel/guild selection, storing credentials only in Vault. Publishing
//! reuses the existing `botchannels::discord` message sender for text, image
//! and video attachments behind the shared #4577 contract.

use botchannels::discord::{Guild, GuildChannel};
use botchannels::ChannelError;

pub mod connection;
pub mod limits;
pub mod publish;

#[cfg(test)]
mod tests;

pub use connection::{
    auth_mode_for_envelope, credentials_from_envelope, merge_rotation,
    normalize_request_secrets, verify_connection, verify_with_provider, DiscordCredentials,
};
pub use limits::{
    IMAGE_MIME_TYPES, MAX_IMAGE_BYTES, MAX_TEXT_CHARS, MAX_VIDEO_BYTES, VIDEO_MIME_TYPES,
};
pub use publish::{publish_discord_request, DiscordPublishAdapter};

pub use botchannels::discord::DiscordProvider;

fn discovery_error(error: ChannelError) -> String {
    match error {
        ChannelError::AuthenticationFailed(_) => {
            "Discord rejected the stored bot token".to_string()
        }
        ChannelError::RateLimited { .. } => {
            "Discord rate limited channel discovery; try again shortly".to_string()
        }
        ChannelError::ApiError { code, .. } => {
            let status = code.unwrap_or_default();
            if status.contains("403") || status.contains("404") {
                "Discord bot cannot access that guild or channel".to_string()
            } else if status.contains("429") {
                "Discord rate limited channel discovery; try again shortly".to_string()
            } else {
                "Discord channel discovery failed".to_string()
            }
        }
        ChannelError::NetworkError(_) => "Discord channel discovery failed".to_string(),
        _ => "Discord channel discovery failed".to_string(),
    }
}

/// Lists guilds visible to the stored bot token.
pub async fn list_guilds(
    provider: &DiscordProvider,
    bot_token: &str,
) -> Result<Vec<Guild>, String> {
    provider.list_guilds(bot_token).await.map_err(discovery_error)
}

/// Lists only writable (text and announcement) channels in one guild.
pub async fn list_writable_channels(
    provider: &DiscordProvider,
    bot_token: &str,
    guild_id: &str,
) -> Result<Vec<GuildChannel>, String> {
    let mut channels = provider
        .get_guild_channels(bot_token, guild_id)
        .await
        .map_err(discovery_error)?;
    channels.retain(|channel| channel.is_writable_channel());
    channels.sort_by_key(|channel| (channel.position.unwrap_or(i32::MAX), channel.id.clone()));
    Ok(channels)
}
/// Verifies a selected channel is writable and, when a guild id is supplied,
/// belongs to that guild. Returns the resolved channel metadata.
pub async fn resolve_writable_channel(
    provider: &DiscordProvider,
    bot_token: &str,
    guild_id: Option<&str>,
    channel_id: &str,
) -> Result<GuildChannel, String> {
    if let Some(guild_id) = guild_id {
        let channels = list_writable_channels(provider, bot_token, guild_id).await?;
        return channels
            .into_iter()
            .find(|channel| channel.id == channel_id)
            .ok_or_else(|| "Discord channel is not a writable channel in the selected guild".to_string());
    }
    let channel = provider
        .get_channel(bot_token, channel_id)
        .await
        .map_err(discovery_error)?;
    if !channel.is_writable_channel() {
        return Err("Discord channel must be a text or announcement channel".to_string());
    }
    Ok(channel)
}
