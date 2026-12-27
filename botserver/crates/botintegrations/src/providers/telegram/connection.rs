//! Telegram connection metadata and Vault envelope rules (#4582).
//!
//! The bot token (and optional inbound webhook secret) stay in the Vault
//! envelope; target `chat_id` is a non-secret connection configuration value.
//! Credentials are never read from configuration, logs, errors or outcomes.

use botchannels::telegram::{validate_bot_token, validate_chat_id, TelegramProvider};
use botchannels::ChannelError;
use serde_json::{json, Map, Value};

use crate::error::IntegrationError;

const CONFIG_FORBIDDEN_KEYS: &[&str] = &[
    "bot_token",
    "token",
    "telegram-bot-token",
    "webhook_secret",
    "telegram-webhook-secret",
    "password",
    "secret",
    "authorization",
];
const SECRET_ALIAS_KEYS: &[&str] = &[
    "bot_token",
    "token",
    "telegram-bot-token",
    "webhook_secret",
    "telegram-webhook-secret",
];
const TOKEN_KEYS: &[&str] = &["bot_token", "token", "telegram-bot-token"];
const WEBHOOK_KEYS: &[&str] = &["webhook_secret", "telegram-webhook-secret"];
const CHAT_KEYS: &[&str] = &["chat_id", "channel_id", "telegram_chat_id"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TelegramCredentials {
    pub bot_token: String,
    pub chat_id: Option<String>,
}

impl TelegramCredentials {
    pub fn validate(&self) -> Result<(), String> {
        Self::from_parts(Some(self.bot_token.as_str()), self.chat_id.as_deref()).map(|_| ())
    }

    pub fn from_parts(
        bot_token: Option<&str>,
        chat_id: Option<&str>,
    ) -> Result<Self, String> {
        let bot_token = validate_bot_token(bot_token.unwrap_or(""))?;
        let chat_id = match chat_id.map(str::trim).filter(|value| !value.is_empty()) {
            Some(raw) => Some(validate_chat_id(raw)?),
            None => None,
        };
        Ok(Self { bot_token, chat_id })
    }

    pub fn from_envelope(envelope: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "telegram credential envelope must be an object".to_string())?;
        let token = first_text(object, TOKEN_KEYS);
        let chat = first_text(object, CHAT_KEYS);
        Self::from_parts(token.as_deref(), chat.as_deref())
    }

    pub fn from_stored(envelope: &Value, configuration: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "telegram credential envelope must be an object".to_string())?;
        if let Some(config) = configuration.as_object() {
            for key in CONFIG_FORBIDDEN_KEYS {
                if first_text(config, &[key]).is_some() {
                    return Err(format!(
                        "telegram {key} must be stored in Vault, not configuration"
                    ));
                }
            }
        }
        let token = first_text(object, TOKEN_KEYS);
        let config = configuration.as_object();
        let read_config = |keys: &[&str]| -> Option<String> {
            config.and_then(|object| first_text(object, keys))
        };
        let chat = first_text(object, CHAT_KEYS)
            .or_else(|| read_config(CHAT_KEYS));
        Self::from_parts(token.as_deref(), chat.as_deref())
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

fn first_text_value(value: &Value, keys: &[&str]) -> Option<String> {
    value.as_object().and_then(|object| first_text(object, keys))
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

fn take_configuration(
    configuration: &mut Map<String, Value>,
    keys: &[&str],
) -> Option<String> {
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
    if !provider_slug.eq_ignore_ascii_case("telegram") {
        return Ok(());
    }
    let token = take_secret(secrets, TOKEN_KEYS)
        .or_else(|| take_configuration(configuration, TOKEN_KEYS));
    let webhook = take_secret(secrets, WEBHOOK_KEYS)
        .or_else(|| take_configuration(configuration, WEBHOOK_KEYS));
    let chat = take_secret(secrets, CHAT_KEYS)
        .or_else(|| take_configuration(configuration, CHAT_KEYS));
    for key in CONFIG_FORBIDDEN_KEYS {
        configuration.remove(*key);
    }
    for key in SECRET_ALIAS_KEYS {
        secrets.remove(*key);
    }
    for key in CHAT_KEYS {
        configuration.remove(*key);
        secrets.remove(*key);
    }
    let credentials = TelegramCredentials::from_parts(token.as_deref(), chat.as_deref())
        .map_err(IntegrationError::Validation)?;
    secrets.insert("bot_token".to_string(), json!(credentials.bot_token));
    if let Some(webhook) = webhook {
        if webhook
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
        {
            return Err(IntegrationError::Validation(
                "telegram webhook_secret must not contain whitespace or control characters"
                    .to_string(),
            ));
        }
        secrets.insert("webhook_secret".to_string(), json!(webhook));
    }
    if let Some(chat_id) = credentials.chat_id.as_ref() {
        configuration.insert("chat_id".to_string(), json!(chat_id));
    }
    Ok(())
}

/// Moves the Telegram bot token and webhook secret into the Vault secret map
/// and removes secret material from non-secret configuration.
pub fn normalize_request_secrets(
    provider_slug: &str,
    secrets: &mut Map<String, Value>,
    configuration: &mut Map<String, Value>,
) -> Result<(), IntegrationError> {
    put_secret_and_clear(provider_slug, secrets, configuration)
}

/// Preserves the stored token or webhook secret when rotating only one of the
/// credentials, then canonicalizes the Vault envelope.
pub fn merge_rotation(
    provider_slug: &str,
    secrets: &mut Value,
    existing: &Value,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("telegram") {
        return Ok(());
    }
    let mut object = secrets
        .as_object()
        .cloned()
        .ok_or_else(|| IntegrationError::Validation("secrets must be a JSON object".to_string()))?;
    if !TOKEN_KEYS.iter().any(|key| object.contains_key(*key)) {
        if let Some(token) = first_text_value(existing, TOKEN_KEYS) {
            object.insert("bot_token".to_string(), json!(token));
        }
    }
    if !WEBHOOK_KEYS.iter().any(|key| object.contains_key(*key)) {
        if let Some(webhook) = first_text_value(existing, WEBHOOK_KEYS) {
            object.insert("webhook_secret".to_string(), json!(webhook));
        }
    }
    let mut configuration = Map::new();
    put_secret_and_clear(provider_slug, &mut object, &mut configuration)?;
    *secrets = Value::Object(object);
    Ok(())
}

pub fn credentials_from_envelope(
    envelope: &Value,
    configuration: &Value,
) -> Result<TelegramCredentials, IntegrationError> {
    TelegramCredentials::from_stored(envelope, configuration).map_err(|_| {
        IntegrationError::Validation("Telegram bot token or chat id is invalid".to_string())
    })
}

fn map_verify_error(error: ChannelError) -> IntegrationError {
    match error {
        ChannelError::AuthenticationFailed(_) => {
            IntegrationError::Validation("Telegram bot token was rejected".to_string())
        }
        ChannelError::RateLimited { .. } => IntegrationError::ProviderUnavailable,
        ChannelError::ApiError { code, .. } => match code.as_deref() {
            Some("403") => IntegrationError::Validation(
                "Telegram bot cannot access the configured chat".to_string(),
            ),
            Some("chat_not_found") => {
                IntegrationError::Validation("Telegram chat was not found".to_string())
            }
            Some("400") => {
                IntegrationError::Validation("Telegram rejected the stored chat id".to_string())
            }
            _ => IntegrationError::ProviderUnavailable,
        },
        _ => IntegrationError::ProviderUnavailable,
    }
}

/// Tests the stored bot token with `getMe` and, when a chat is configured,
/// verifies the chat kind and bot posting rights via `getChat`/`getChatMember`.
pub async fn verify_with_provider(
    provider: &TelegramProvider,
    credentials: &TelegramCredentials,
) -> Result<(), IntegrationError> {
    credentials.validate().map_err(IntegrationError::Validation)?;
    let me = provider
        .get_me(&credentials.bot_token)
        .await
        .map_err(map_verify_error)?;
    if let Some(chat_id) = credentials.chat_id.as_deref() {
        super::resolve_chat_for_bot(provider, &credentials.bot_token, chat_id, me.id)
            .await
            .map_err(IntegrationError::Validation)?;
    }
    Ok(())
}

pub async fn verify_connection(
    envelope: &Value,
    configuration: &Value,
) -> Result<(), IntegrationError> {
    let credentials = credentials_from_envelope(envelope, configuration)?;
    let provider = TelegramProvider::new();
    verify_with_provider(&provider, &credentials).await
}
