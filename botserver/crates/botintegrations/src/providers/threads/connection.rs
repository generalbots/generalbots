//! Threads connection metadata and Vault envelope rules (#4579).
//!
//! The Threads access token is stored only in the Vault envelope. The
//! resolved user id and username are non-secret target selectors and live in
//! the connection configuration; they are never read from a secret field.

use std::sync::Arc;

use botchannels::threads::{ThreadsProvider, ThreadsTransport, REFRESH_URL};
use serde_json::{json, Map, Value};

use crate::error::IntegrationError;

const MAX_TOKEN_LEN: usize = 4096;
const MAX_ACCOUNT_ID_LEN: usize = 32;
const MAX_USERNAME_LEN: usize = 64;
const CONFIG_FORBIDDEN_KEYS: &[&str] = &[
    "token",
    "access_token",
    "threads_access_token",
    "refresh_token",
    "threads_refresh_token",
];
const TOKEN_ALIASES: &[&str] = &["token", "access_token", "threads_access_token"];
const REFRESH_ALIASES: &[&str] = &["refresh_token", "threads_refresh_token"];
const ACCOUNT_ALIASES: &[&str] = &["account_id", "user_id", "threads_user_id"];
const USERNAME_ALIASES: &[&str] = &["username", "handle", "threads_username"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadsCredentials {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub account_id: Option<String>,
    pub username: Option<String>,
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

fn clean_token(raw: Option<&str>, field: &str) -> Result<Option<String>, String> {
    let Some(value) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    if value.len() > MAX_TOKEN_LEN {
        return Err(format!("threads {field} must be at most {MAX_TOKEN_LEN} characters"));
    }
    if value
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(format!(
            "threads {field} must not contain whitespace or control characters"
        ));
    }
    Ok(Some(value.to_string()))
}

fn clean_account_id(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(value) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    if value.len() > MAX_ACCOUNT_ID_LEN || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!(
            "threads account_id must be 1..={MAX_ACCOUNT_ID_LEN} digits"
        ));
    }
    Ok(Some(value.to_string()))
}

fn clean_username(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(value) = raw
        .map(str::trim)
        .map(|text| text.trim_start_matches('@'))
        .filter(|text| !text.is_empty())
    else {
        return Ok(None);
    };
    if value.len() > MAX_USERNAME_LEN {
        return Err(format!(
            "threads username must be at most {MAX_USERNAME_LEN} characters"
        ));
    }
    let valid = value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-'));
    if !valid {
        return Err("threads username contains unsupported characters".to_string());
    }
    Ok(Some(value.to_string()))
}

impl ThreadsCredentials {
    pub fn validate(&self) -> Result<(), String> {
        Self::from_parts(
            Some(&self.access_token),
            self.refresh_token.as_deref(),
            self.account_id.as_deref(),
            self.username.as_deref(),
        )
        .map(|_| ())
    }

    pub fn from_parts(
        access_token: Option<&str>,
        refresh_token: Option<&str>,
        account_id: Option<&str>,
        username: Option<&str>,
    ) -> Result<Self, String> {
        let access_token = clean_token(access_token, "access_token")?
            .ok_or_else(|| "threads access_token is required".to_string())?;
        Ok(Self {
            access_token,
            refresh_token: clean_token(refresh_token, "refresh_token")?,
            account_id: clean_account_id(account_id)?,
            username: clean_username(username)?,
        })
    }

    pub fn from_envelope(envelope: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "threads credential envelope must be an object".to_string())?;
        let token = first_text(object, TOKEN_ALIASES);
        let refresh = first_text(object, REFRESH_ALIASES);
        let account = first_text(object, ACCOUNT_ALIASES);
        let username = first_text(object, USERNAME_ALIASES);
        Self::from_parts(
            token.as_deref(),
            refresh.as_deref(),
            account.as_deref(),
            username.as_deref(),
        )
    }

    pub fn from_stored(envelope: &Value, configuration: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "threads credential envelope must be an object".to_string())?;
        if let Some(config) = configuration.as_object() {
            for key in CONFIG_FORBIDDEN_KEYS {
                if first_text(config, &[key]).is_some() {
                    return Err(format!(
                        "threads {key} must be stored in Vault, not configuration"
                    ));
                }
            }
        }
        let config = configuration.as_object();
        let read_config = |keys: &[&str]| -> Option<String> {
            config.and_then(|object| first_text(object, keys))
        };
        let token = first_text(object, TOKEN_ALIASES);
        let refresh = first_text(object, REFRESH_ALIASES);
        let account =
            first_text(object, ACCOUNT_ALIASES).or_else(|| read_config(ACCOUNT_ALIASES));
        let username =
            first_text(object, USERNAME_ALIASES).or_else(|| read_config(USERNAME_ALIASES));
        Self::from_parts(
            token.as_deref(),
            refresh.as_deref(),
            account.as_deref(),
            username.as_deref(),
        )
    }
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
    if !provider_slug.eq_ignore_ascii_case("threads") {
        return Ok(());
    }
    let token = take_secret(secrets, TOKEN_ALIASES)
        .or_else(|| take_configuration(configuration, TOKEN_ALIASES));
    let refresh = take_secret(secrets, REFRESH_ALIASES)
        .or_else(|| take_configuration(configuration, REFRESH_ALIASES));
    let account = take_secret(secrets, ACCOUNT_ALIASES)
        .or_else(|| take_configuration(configuration, ACCOUNT_ALIASES));
    let username = take_secret(secrets, USERNAME_ALIASES)
        .or_else(|| take_configuration(configuration, USERNAME_ALIASES));
    for key in CONFIG_FORBIDDEN_KEYS {
        configuration.remove(*key);
    }
    for key in TOKEN_ALIASES
        .iter()
        .chain(REFRESH_ALIASES.iter())
        .chain(ACCOUNT_ALIASES.iter())
        .chain(USERNAME_ALIASES.iter())
    {
        secrets.remove(*key);
    }
    let credentials = ThreadsCredentials::from_parts(
        token.as_deref(),
        refresh.as_deref(),
        account.as_deref(),
        username.as_deref(),
    )
    .map_err(IntegrationError::Validation)?;
    secrets.insert("token".to_string(), json!(credentials.access_token));
    if let Some(refresh_token) = credentials.refresh_token.as_ref() {
        secrets.insert("refresh_token".to_string(), json!(refresh_token));
    }
    if let Some(account_id) = credentials.account_id.as_ref() {
        configuration.insert("account_id".to_string(), json!(account_id));
    }
    if let Some(username) = credentials.username.as_ref() {
        configuration.insert("username".to_string(), json!(username));
    }
    Ok(())
}

/// Moves the Threads access token into the Vault secret map and keeps only
/// non-secret account selectors in configuration.
pub fn normalize_request_secrets(
    provider_slug: &str,
    secrets: &mut Map<String, Value>,
    configuration: &mut Map<String, Value>,
) -> Result<(), IntegrationError> {
    put_secret_and_clear(provider_slug, secrets, configuration)
}

/// Preserves the stored token when rotating only the account selector or
/// refresh token, then re-normalizes the Vault envelope.
pub fn merge_rotation(
    provider_slug: &str,
    secrets: &mut Value,
    existing: &Value,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("threads") {
        return Ok(());
    }
    let mut object = secrets
        .as_object()
        .cloned()
        .ok_or_else(|| IntegrationError::Validation("secrets must be a JSON object".to_string()))?;
    if !TOKEN_ALIASES.iter().any(|key| object.contains_key(*key)) {
        if let Some(token) = first_text_value(existing, TOKEN_ALIASES) {
            object.insert("token".to_string(), json!(token));
        }
    }
    if !REFRESH_ALIASES.iter().any(|key| object.contains_key(*key)) {
        if let Some(refresh) = first_text_value(existing, REFRESH_ALIASES) {
            object.insert("refresh_token".to_string(), json!(refresh));
        }
    }
    let mut configuration = Map::new();
    put_secret_and_clear(provider_slug, &mut object, &mut configuration)?;
    if let Some(key) = object
        .keys()
        .find(|key| !matches!(key.as_str(), "token" | "refresh_token"))
    {
        return Err(IntegrationError::Validation(format!(
            "threads credential envelope does not accept field {key}"
        )));
    }
    *secrets = Value::Object(object);
    Ok(())
}

pub fn credentials_from_envelope(
    envelope: &Value,
    configuration: &Value,
) -> Result<ThreadsCredentials, IntegrationError> {
    ThreadsCredentials::from_stored(envelope, configuration).map_err(|_| {
        IntegrationError::Validation("Threads access token is invalid".to_string())
    })
}

fn map_verify_error(error: botchannels::ChannelError) -> IntegrationError {
    match error {
        botchannels::ChannelError::AuthenticationFailed(_) => {
            IntegrationError::Validation("Threads access token was rejected".to_string())
        }
        botchannels::ChannelError::ApiError { code, .. } => {
            let status = code.unwrap_or_default();
            if status == "401" || status == "403" {
                IntegrationError::Validation("Threads access token was rejected".to_string())
            } else {
                IntegrationError::ProviderUnavailable
            }
        }
        _ => IntegrationError::ProviderUnavailable,
    }
}

/// Tests stored Threads credentials against `/me` and checks the resolved
/// account matches the configured target selector when present.
pub async fn verify_with_provider(
    provider: &ThreadsProvider,
    credentials: &ThreadsCredentials,
) -> Result<(), IntegrationError> {
    credentials.validate().map_err(IntegrationError::Validation)?;
    let profile = provider
        .fetch_profile(credentials.access_token.trim())
        .await
        .map_err(map_verify_error)?;
    if let Some(expected) = credentials.account_id.as_deref() {
        if expected != profile.id {
            return Err(IntegrationError::Validation(
                "Threads account id does not match the connected account".to_string(),
            ));
        }
    }
    if let Some(expected) = credentials.username.as_deref() {
        if !expected.eq_ignore_ascii_case(&profile.username) {
            return Err(IntegrationError::Validation(
                "Threads username does not match the connected account".to_string(),
            ));
        }
    }
    Ok(())
}

pub async fn verify_connection(
    envelope: &Value,
    configuration: &Value,
) -> Result<(), IntegrationError> {
    let credentials = credentials_from_envelope(envelope, configuration)?;
    let provider = ThreadsProvider::new();
    verify_with_provider(&provider, &credentials).await
}

/// Exchanges a short-lived Threads token for a long-lived one, or refreshes a
/// long-lived token using the documented `th_refresh_token` grant.
pub async fn refresh_long_lived_token(
    http: &reqwest::Client,
    access_token: &str,
) -> Result<(String, Option<i64>), IntegrationError> {
    let token = access_token.trim();
    if token.is_empty() {
        return Err(IntegrationError::Validation(
            "Threads access token is missing".to_string(),
        ));
    }
    let response = http
        .get(REFRESH_URL)
        .query(&[
            ("grant_type", "th_refresh_token"),
            ("access_token", token),
        ])
        .send()
        .await
        .map_err(|error| {
            log::warn!("threads token refresh failed: {error}");
            IntegrationError::ProviderUnavailable
        })?;
    if !response.status().is_success() {
        log::warn!("threads token refresh returned {}", response.status());
        return Err(IntegrationError::ProviderUnavailable);
    }
    let body: Value = response.json().await.map_err(|_| {
        log::warn!("threads token refresh returned malformed JSON");
        IntegrationError::ProviderUnavailable
    })?;
    let next = body
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(IntegrationError::ProviderUnavailable)?;
    let expires_in = body
        .get("expires_in")
        .and_then(Value::as_i64)
        .filter(|value| *value > 0);
    Ok((next.to_string(), expires_in))
}

/// Builds the Threads provider around an injected transport (tests).
pub fn provider_with_transport(transport: Arc<dyn ThreadsTransport>) -> ThreadsProvider {
    ThreadsProvider::with_transport(transport)
}
