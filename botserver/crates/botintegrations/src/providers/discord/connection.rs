//! Discord connection metadata and Vault envelope rules (#4589).
//!
//! A Discord destination authenticates with either a webhook URL or a bot
//! token. Both values are credentials: they are stored only in the Vault
//! envelope, removed from non-secret configuration, and never logged or
//! returned. Channel and guild ids are non-secret target selectors.

use botchannels::discord::{validate_webhook_url, DiscordProvider};
use botchannels::ChannelError;
use serde_json::{json, Map, Value};

use crate::error::IntegrationError;

const MAX_WEBHOOK_URL_LEN: usize = 2048;
const MAX_BOT_TOKEN_LEN: usize = 512;
const MAX_SNOWFLAKE_LEN: usize = 32;
const CONFIG_FORBIDDEN_KEYS: &[&str] = &[
    "webhook_url",
    "webhook",
    "bot_token",
    "token",
    "authorization",
    "password",
    "secret",
];
const SECRET_ALIAS_KEYS: &[&str] = &[
    "webhook_url",
    "bot_token",
    "token",
    "channel_id",
    "guild_id",
    "server_id",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscordCredentials {
    pub webhook_url: Option<String>,
    pub bot_token: Option<String>,
    pub channel_id: Option<String>,
    pub guild_id: Option<String>,
}

fn clean_optional(
    raw: Option<&str>,
    max_len: usize,
    field: &str,
) -> Result<Option<String>, String> {
    let Some(value) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    if value.len() > max_len {
        return Err(format!("{field} must be at most {max_len} characters"));
    }
    if value.chars().any(char::is_control) {
        return Err(format!("{field} must not contain control characters"));
    }
    Ok(Some(value.to_string()))
}

fn validate_snowflake_field(raw: Option<&str>, field: &str) -> Result<Option<String>, String> {
    let Some(value) = clean_optional(raw, MAX_SNOWFLAKE_LEN, field)? else {
        return Ok(None);
    };
    if !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!("discord {field} must contain digits only"));
    }
    Ok(Some(value))
}

fn validate_bot_token(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("discord bot_token is required".to_string());
    }
    if trimmed.len() > MAX_BOT_TOKEN_LEN {
        return Err(format!(
            "discord bot_token must be at most {MAX_BOT_TOKEN_LEN} characters"
        ));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err("discord bot_token must not contain whitespace or control characters".to_string());
    }
    Ok(trimmed.to_string())
}

impl DiscordCredentials {
    pub fn validate(&self) -> Result<(), String> {
        Self::from_parts(
            self.webhook_url.as_deref(),
            self.bot_token.as_deref(),
            self.channel_id.as_deref(),
            self.guild_id.as_deref(),
        )
        .map(|_| ())
    }

    pub fn from_parts(
        webhook_url: Option<&str>,
        bot_token: Option<&str>,
        channel_id: Option<&str>,
        guild_id: Option<&str>,
    ) -> Result<Self, String> {
        let webhook = clean_optional(webhook_url, MAX_WEBHOOK_URL_LEN, "discord webhook_url")?;
        let token = clean_optional(bot_token, MAX_BOT_TOKEN_LEN, "discord bot_token")?;
        if webhook.is_some() && token.is_some() {
            return Err(
                "discord connection accepts either webhook_url or bot_token, not both".to_string(),
            );
        }
        if webhook.is_none() && token.is_none() {
            return Err("discord connection requires webhook_url or bot_token".to_string());
        }
        let webhook = match webhook {
            Some(value) => {
                validate_webhook_url(&value)?;
                Some(value)
            }
            None => None,
        };
        let token = match token {
            Some(value) => Some(validate_bot_token(&value)?),
            None => None,
        };
        let channel_id = validate_snowflake_field(channel_id, "channel_id")?;
        let guild_id = validate_snowflake_field(guild_id, "guild_id")?;
        Ok(Self {
            webhook_url: webhook,
            bot_token: token,
            channel_id,
            guild_id,
        })
    }

    pub fn from_envelope(envelope: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "discord credential envelope must be an object".to_string())?;
        let webhook = first_text(object, &["webhook_url", "webhook"]);
        let token = first_text(object, &["bot_token", "token"]);
        let channel = first_text(object, &["channel_id"]);
        let guild = first_text(object, &["guild_id", "server_id"]);
        Self::from_parts(
            webhook.as_deref(),
            token.as_deref(),
            channel.as_deref(),
            guild.as_deref(),
        )
    }

    pub fn from_stored(envelope: &Value, configuration: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "discord credential envelope must be an object".to_string())?;
        if let Some(config) = configuration.as_object() {
            for key in ["webhook_url", "webhook", "bot_token", "token"] {
                if first_text(config, &[key]).is_some() {
                    return Err(format!(
                        "discord {key} must be stored in Vault, not configuration"
                    ));
                }
            }
        }
        let config = configuration.as_object();
        let read_config = |keys: &[&str]| -> Option<String> {
            config.and_then(|object| first_text(object, keys))
        };
        let webhook = first_text(object, &["webhook_url", "webhook"]);
        let token = first_text(object, &["bot_token", "token"]);
        let channel = first_text(object, &["channel_id"]).or_else(|| read_config(&["channel_id"]));
        let guild = first_text(object, &["guild_id", "server_id"])
            .or_else(|| read_config(&["guild_id", "guild", "server_id"]));
        Self::from_parts(
            webhook.as_deref(),
            token.as_deref(),
            channel.as_deref(),
            guild.as_deref(),
        )
    }
}

fn first_text(object: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        object
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}

fn take_secret(secrets: &mut Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        let value = secrets
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string);
        if value.is_some() {
            secrets.remove(*key);
        }
        value
    })
}

fn take_configuration(configuration: &mut Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        let value = configuration
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string);
        if value.is_some() {
            configuration.remove(*key);
        }
        value
    })
}

fn put_secret_and_clear(
    provider_slug: &str,
    secrets: &mut Map<String, Value>,
    configuration: &mut Map<String, Value>,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("discord") {
        return Ok(());
    }
    let webhook = take_secret(secrets, &["webhook_url", "webhook"])
        .or_else(|| take_configuration(configuration, &["webhook_url", "webhook"]));
    let token = take_secret(secrets, &["bot_token", "token"])
        .or_else(|| take_configuration(configuration, &["bot_token", "token"]));
    let channel = take_secret(secrets, &["channel_id"])
        .or_else(|| take_configuration(configuration, &["channel_id"]));
    let guild = take_secret(secrets, &["guild_id", "server_id"])
        .or_else(|| take_configuration(configuration, &["guild_id", "guild", "server_id"]));
    for key in CONFIG_FORBIDDEN_KEYS {
        configuration.remove(*key);
    }
    for key in SECRET_ALIAS_KEYS {
        secrets.remove(*key);
    }
    let credentials = DiscordCredentials::from_parts(
        webhook.as_deref(),
        token.as_deref(),
        channel.as_deref(),
        guild.as_deref(),
    )
    .map_err(IntegrationError::Validation)?;
    if let Some(channel_id) = credentials.channel_id.as_ref() {
        configuration.insert("channel_id".to_string(), json!(channel_id));
    }
    if let Some(guild_id) = credentials.guild_id.as_ref() {
        configuration.insert("guild_id".to_string(), json!(guild_id));
    }
    if let Some(webhook_url) = credentials.webhook_url.as_ref() {
        secrets.insert("webhook_url".to_string(), json!(webhook_url));
        configuration.insert("auth_mode".to_string(), json!("webhook"));
    } else if let Some(bot_token) = credentials.bot_token.as_ref() {
        secrets.insert("bot_token".to_string(), json!(bot_token));
        configuration.insert("auth_mode".to_string(), json!("bot"));
    }
    Ok(())
}

/// Moves webhook URL / bot token into the Vault secret map for Discord
/// connections and removes them from non-secret configuration.
pub fn normalize_request_secrets(
    provider_slug: &str,
    secrets: &mut Map<String, Value>,
    configuration: &mut Map<String, Value>,
) -> Result<(), IntegrationError> {
    put_secret_and_clear(provider_slug, secrets, configuration)
}

/// Normalizes a Discord rotation payload; switching between webhook and bot
/// credentials replaces the stored secret mode while keeping channel/guild
/// configuration untouched on the connection row.
pub fn merge_rotation(
    provider_slug: &str,
    secrets: &mut Value,
    _existing: &Value,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("discord") {
        return Ok(());
    }
    let mut object = secrets
        .as_object()
        .cloned()
        .ok_or_else(|| IntegrationError::Validation("secrets must be a JSON object".to_string()))?;
    let mut configuration = Map::new();
    put_secret_and_clear(provider_slug, &mut object, &mut configuration)?;
    *secrets = Value::Object(object);
    Ok(())
}

pub fn credentials_from_envelope(
    envelope: &Value,
    configuration: &Value,
) -> Result<DiscordCredentials, IntegrationError> {
    DiscordCredentials::from_stored(envelope, configuration).map_err(|_| {
        IntegrationError::Validation("Discord webhook URL or bot token is invalid".to_string())
    })
}

fn map_verify_error(error: ChannelError) -> IntegrationError {
    match error {
        ChannelError::AuthenticationFailed(_) => {
            IntegrationError::Validation("Discord bot token was rejected".to_string())
        }
        ChannelError::ApiError { code, .. } => {
            let text = code.unwrap_or_default();
            if text.contains("401") || text.contains("403") || text.contains("404") {
                IntegrationError::Validation(
                    "Discord bot cannot access the configured guild or channel".to_string(),
                )
            } else {
                IntegrationError::ProviderUnavailable
            }
        }
        _ => IntegrationError::ProviderUnavailable,
    }
}

/// Tests stored Discord credentials. Webhooks are validated syntactically;
/// bot tokens verify `/users/@me` and, when a channel is configured, that the
/// bot can read a text or announcement channel in the selected guild.
pub async fn verify_with_provider(
    provider: &DiscordProvider,
    credentials: &DiscordCredentials,
) -> Result<(), IntegrationError> {
    credentials.validate().map_err(IntegrationError::Validation)?;
    if credentials.webhook_url.is_some() {
        return Ok(());
    }
    let token = credentials.bot_token.as_deref().ok_or_else(|| {
        IntegrationError::Validation("Discord bot token is invalid".to_string())
    })?;
    provider
        .get_current_user(token)
        .await
        .map_err(map_verify_error)?;
    if let Some(channel_id) = credentials.channel_id.as_deref() {
        let channel = provider
            .get_channel(token, channel_id)
            .await
            .map_err(map_verify_error)?;
        if !channel.is_writable_channel() {
            return Err(IntegrationError::Validation(
                "Discord channel must be a text or announcement channel".to_string(),
            ));
        }
        if let (Some(expected), Some(actual)) = (
            credentials.guild_id.as_deref(),
            channel.guild_id.as_deref(),
        ) {
            if expected != actual {
                return Err(IntegrationError::Validation(
                    "Discord channel does not belong to the selected guild".to_string(),
                ));
            }
        }
    }
    Ok(())
}

pub async fn verify_connection(
    envelope: &Value,
    configuration: &Value,
) -> Result<(), IntegrationError> {
    let credentials = credentials_from_envelope(envelope, configuration)?;
    let provider = DiscordProvider::new();
    verify_with_provider(&provider, &credentials).await
}

pub fn auth_mode_for_envelope(envelope: &Value) -> Option<&'static str> {
    let object = envelope.as_object()?;
    if first_text(object, &["webhook_url", "webhook"]).is_some() {
        Some("webhook")
    } else if first_text(object, &["bot_token", "token"]).is_some() {
        Some("bot")
    } else {
        None
    }
}
