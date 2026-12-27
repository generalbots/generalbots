//! Telegram publishing destination (#4582).
//!
//! Discovery uses `getUpdates`, `getChat` and `getChatMember` to list channels
//! and groups where the bot can post. Publishing reuses the existing
//! `botchannels::telegram` Bot API client for text, photo and video behind the
//! shared #4577 contract; credentials stay in Vault and never appear in logs,
//! errors or outcomes.

use botchannels::telegram::{
    chat_type_supported, member_can_post, validate_bot_token, validate_chat_id, TelegramChat,
};
use botchannels::ChannelError;

pub mod connection;
pub mod limits;
pub mod publish;

#[cfg(test)]
mod tests;

pub use botchannels::telegram::TelegramProvider;
pub use connection::{
    credentials_from_envelope, merge_rotation, normalize_request_secrets, verify_connection,
    verify_with_provider, TelegramCredentials,
};
pub use limits::{
    IMAGE_MIME_TYPES, MAX_CAPTION_CHARS, MAX_IMAGE_BYTES, MAX_TEXT_CHARS, MAX_VIDEO_BYTES,
    VIDEO_MIME_TYPES,
};
pub use publish::{publish_telegram_request, TelegramPublishAdapter};

fn discovery_error(error: ChannelError) -> String {
    match error {
        ChannelError::AuthenticationFailed(_) => "Telegram rejected the stored bot token".to_string(),
        ChannelError::RateLimited { .. } => {
            "Telegram rate limited chat discovery; try again shortly".to_string()
        }
        ChannelError::ApiError { code, .. } => match code.as_deref() {
            Some("webhook_active") => {
                "Telegram webhook is active; send a message in the target channel or enter its chat id directly"
                    .to_string()
            }
            Some("403") => "Telegram bot cannot access that channel or group".to_string(),
            Some("chat_not_found") => "Telegram chat was not found".to_string(),
            _ => "Telegram chat discovery failed".to_string(),
        },
        ChannelError::NetworkError(_) => "Telegram chat discovery failed".to_string(),
        _ => "Telegram chat discovery failed".to_string(),
    }
}

fn selection_error(error: ChannelError) -> String {
    match error {
        ChannelError::AuthenticationFailed(_) => "Telegram rejected the stored bot token".to_string(),
        ChannelError::RateLimited { .. } => {
            "Telegram rate limited chat verification; try again shortly".to_string()
        }
        ChannelError::ApiError { code, .. } => match code.as_deref() {
            Some("403") => "Telegram bot cannot access the selected channel or group".to_string(),
            Some("chat_not_found") => "Telegram chat was not found".to_string(),
            Some("webhook_active") => "Telegram webhook is active".to_string(),
            _ => "Telegram chat verification failed".to_string(),
        },
        ChannelError::NetworkError(_) => "Telegram chat verification failed".to_string(),
        _ => "Telegram chat verification failed".to_string(),
    }
}

fn chat_error_is_skippable(error: &ChannelError) -> bool {
    matches!(
        error,
        ChannelError::ApiError { code, .. }
            if matches!(
                code.as_deref(),
                Some("chat_not_found") | Some("403") | Some("400")
            )
    )
}

fn update_chats(updates: &serde_json::Value) -> Vec<TelegramChat> {
    let mut candidates: Vec<TelegramChat> = Vec::new();
    let Some(items) = updates.as_array() else {
        return candidates;
    };
    for update in items {
        let chat_value = [
            "message",
            "channel_post",
            "edited_message",
            "edited_channel_post",
            "my_chat_member",
            "callback_query",
        ]
        .iter()
        .find_map(|key| update.get(*key).and_then(|value| value.get("chat")));
        let Some(chat_value) = chat_value else {
            continue;
        };
        let Ok(chat) = serde_json::from_value::<TelegramChat>(chat_value.clone()) else {
            continue;
        };
        if !chat_type_supported(&chat.chat_type) {
            continue;
        }
        if candidates.iter().any(|existing| existing.id == chat.id) {
            continue;
        }
        candidates.push(chat);
    }
    candidates
}

/// Lists channels/groups the bot can post to, discovered from recent updates
/// and verified with `getChat` + `getChatMember`.
pub async fn list_chats(
    provider: &TelegramProvider,
    bot_token: &str,
) -> Result<Vec<TelegramChat>, String> {
    let token = validate_bot_token(bot_token)?;
    let me = provider.get_me(&token).await.map_err(discovery_error)?;
    let updates = provider
        .get_updates(&token)
        .await
        .map_err(discovery_error)?;
    let mut eligible = Vec::new();
    for candidate in update_chats(&updates) {
        let chat = match provider.get_chat(&token, &candidate.id.to_string()).await {
            Ok(chat) => chat,
            Err(error) if chat_error_is_skippable(&error) => continue,
            Err(error) => return Err(discovery_error(error)),
        };
        if !chat_type_supported(&chat.chat_type) {
            continue;
        }
        let member = match provider
            .get_chat_member(&token, &chat.id.to_string(), me.id)
            .await
        {
            Ok(member) => member,
            Err(error) if chat_error_is_skippable(&error) => continue,
            Err(error) => return Err(discovery_error(error)),
        };
        if member_can_post(&chat.chat_type, &member) {
            eligible.push(chat);
        }
    }
    eligible.sort_by(|left, right| {
        (left.title.clone().unwrap_or_default(), left.id)
            .cmp(&(right.title.clone().unwrap_or_default(), right.id))
    });
    Ok(eligible)
}

pub(crate) async fn resolve_chat_for_bot(
    provider: &TelegramProvider,
    bot_token: &str,
    chat_id: &str,
    bot_id: i64,
) -> Result<TelegramChat, String> {
    let token = validate_bot_token(bot_token)?;
    let chat_ref = validate_chat_id(chat_id)?;
    let chat = provider
        .get_chat(&token, &chat_ref)
        .await
        .map_err(selection_error)?;
    if !chat_type_supported(&chat.chat_type) {
        return Err("Telegram target must be a channel, group or supergroup".to_string());
    }
    let member = provider
        .get_chat_member(&token, &chat.id.to_string(), bot_id)
        .await
        .map_err(selection_error)?;
    if !member_can_post(&chat.chat_type, &member) {
        return Err(
            "Telegram bot cannot post in the selected channel or group; grant posting rights"
                .to_string(),
        );
    }
    Ok(chat)
}

/// Verifies one selected chat id belongs to a supported kind and the bot can
/// post there (creator/administrator/eligible member checks).
pub async fn resolve_chat(
    provider: &TelegramProvider,
    bot_token: &str,
    chat_id: &str,
) -> Result<TelegramChat, String> {
    let token = validate_bot_token(bot_token)?;
    let me = provider.get_me(&token).await.map_err(discovery_error)?;
    resolve_chat_for_bot(provider, &token, chat_id, me.id).await
}
