//! Mastodon instance connection metadata and Vault envelope rules (#4587).
//!
//! The instance base URL is validated synchronously with the shared SSRF
//! policy (public HTTPS origin only, no path/query/userinfo or blocked port)
//! and the access token lives only in the Vault envelope. The canonical base
//! URL is kept in non-secret configuration for UI context and also in the
//! envelope so provider actions invoked with the envelope alone still reach
//! the same pinned instance origin.

use std::sync::Arc;

use botsecurity_core::validation::validate_url_ssrf_strict;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::client::{MastodonClient, RestMastodonTransport};
use crate::error::IntegrationError;

const MAX_BASE_URL_LEN: usize = 2048;
const MAX_TOKEN_LEN: usize = 4096;
const CONFIG_FORBIDDEN_KEYS: &[&str] = &[
    "access_token",
    "token",
    "password",
    "authorization",
    "secret",
];
const BASE_URL_ALIASES: &[&str] = &["base_url", "instance_url", "instance"];
const TOKEN_ALIASES: &[&str] = &["access_token", "token", "oauth_token"];
const INVALID_CREDENTIAL_MESSAGE: &str = "Mastodon instance URL or access token is invalid";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MastodonCredentials {
    pub base_url: String,
    pub access_token: String,
}

fn validate_token(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("mastodon access_token is required".to_string());
    }
    if trimmed.len() > MAX_TOKEN_LEN {
        return Err(format!(
            "mastodon access_token must be at most {MAX_TOKEN_LEN} characters"
        ));
    }
    if trimmed.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
        return Err(
            "mastodon access_token must not contain whitespace or control characters".to_string(),
        );
    }
    Ok(trimmed.to_string())
}

/// Validates a Mastodon instance base URL and returns its canonical https
/// origin. Rejects http, local/private/obfuscated hosts, blocked ports,
/// credentials in the URL, query/fragment and non-root paths.
pub fn validate_base_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("mastodon base_url is required".to_string());
    }
    if trimmed.len() > MAX_BASE_URL_LEN {
        return Err(format!(
            "mastodon base_url must be at most {MAX_BASE_URL_LEN} characters"
        ));
    }
    if trimmed.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return Err("mastodon base_url must not contain whitespace or control characters".to_string());
    }
    let parsed = validate_url_ssrf_strict(trimmed).map_err(|error| {
        log::warn!("rejected Mastodon instance URL: {}", error.detail());
        "mastodon base_url must be a public https instance URL".to_string()
    })?;
    if parsed.scheme() != "https" {
        return Err("mastodon base_url must use https".to_string());
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("mastodon base_url must not include a query or fragment".to_string());
    }
    if parsed.path() != "/" && !parsed.path().is_empty() {
        return Err("mastodon base_url must be the instance origin without a path".to_string());
    }
    let mut origin = parsed;
    origin.set_path("");
    origin.set_query(None);
    origin.set_fragment(None);
    Ok(origin.as_str().trim_end_matches('/').to_string())
}

impl MastodonCredentials {
    pub fn validate(&self) -> Result<(), String> {
        Self::from_parts(&self.base_url, &self.access_token).map(|_| ())
    }

    pub fn from_parts(base_url: &str, access_token: &str) -> Result<Self, String> {
        let base_url = validate_base_url(base_url)?;
        let access_token = validate_token(access_token)?;
        Ok(Self {
            base_url,
            access_token,
        })
    }

    pub fn from_envelope(envelope: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "mastodon credential envelope must be an object".to_string())?;
        let base_url = first_text(object, BASE_URL_ALIASES)
            .ok_or_else(|| "mastodon base_url is required".to_string())?;
        let access_token = first_text(object, TOKEN_ALIASES)
            .ok_or_else(|| "mastodon access_token is required".to_string())?;
        Self::from_parts(&base_url, &access_token)
    }

    pub fn from_stored(envelope: &Value, configuration: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "mastodon credential envelope must be an object".to_string())?;
        if let Some(config) = configuration.as_object() {
            for key in CONFIG_FORBIDDEN_KEYS {
                if first_text(config, &[key]).is_some() {
                    return Err(format!(
                        "mastodon {key} must be stored in Vault, not configuration"
                    ));
                }
            }
        }
        let config = configuration.as_object();
        let envelope_base = first_text(object, BASE_URL_ALIASES);
        let config_base = config.and_then(|value| first_text(value, BASE_URL_ALIASES));
        if let (Some(envelope_base), Some(config_base)) = (&envelope_base, &config_base) {
            let envelope_origin = validate_base_url(envelope_base)?;
            let config_origin = validate_base_url(config_base)?;
            if envelope_origin != config_origin {
                return Err(
                    "mastodon base_url in configuration does not match the Vault connection"
                        .to_string(),
                );
            }
        }
        let base_url = envelope_base
            .or(config_base)
            .ok_or_else(|| "mastodon base_url is required".to_string())?;
        let access_token = first_text(object, TOKEN_ALIASES)
            .ok_or_else(|| "mastodon access_token is required".to_string())?;
        Self::from_parts(&base_url, &access_token)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MastodonAccount {
    pub id: String,
    pub username: String,
    pub acct: String,
    pub display_name: String,
    pub url: Option<String>,
    pub instance: String,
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

/// Moves the access token into the Vault secret map, validates the instance
/// base URL and stores the canonical base URL in configuration and envelope.
pub fn normalize_request_secrets(
    provider_slug: &str,
    secrets: &mut Map<String, Value>,
    configuration: &mut Map<String, Value>,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("mastodon") {
        return Ok(());
    }
    let base_url = take_secret(secrets, BASE_URL_ALIASES)
        .or_else(|| take_configuration(configuration, BASE_URL_ALIASES));
    let access_token = take_secret(secrets, TOKEN_ALIASES)
        .or_else(|| take_configuration(configuration, TOKEN_ALIASES));
    for key in CONFIG_FORBIDDEN_KEYS {
        configuration.remove(*key);
    }
    for key in BASE_URL_ALIASES {
        configuration.remove(*key);
        secrets.remove(*key);
    }
    secrets.remove("token");
    secrets.remove("oauth_token");
    secrets.remove("password");
    secrets.remove("authorization");
    secrets.remove("secret");
    let credentials = MastodonCredentials::from_parts(
        base_url.as_deref().unwrap_or(""),
        access_token.as_deref().unwrap_or(""),
    )
    .map_err(IntegrationError::Validation)?;
    secrets.insert("base_url".to_string(), json!(credentials.base_url));
    secrets.insert("access_token".to_string(), json!(credentials.access_token));
    configuration.insert("base_url".to_string(), json!(credentials.base_url));
    Ok(())
}

/// Preserves the stored instance origin or token when rotating the other
/// credential, then applies the same validation as connection creation.
pub fn merge_rotation(
    provider_slug: &str,
    secrets: &mut Value,
    existing: &Value,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("mastodon") {
        return Ok(());
    }
    let mut object = secrets
        .as_object()
        .cloned()
        .ok_or_else(|| IntegrationError::Validation("secrets must be a JSON object".to_string()))?;
    if !BASE_URL_ALIASES
        .iter()
        .any(|key| object.contains_key(*key))
    {
        if let Some(base_url) = first_text_value(existing, BASE_URL_ALIASES) {
            object.insert("base_url".to_string(), json!(base_url));
        }
    }
    if !TOKEN_ALIASES.iter().any(|key| object.contains_key(*key)) {
        if let Some(token) = first_text_value(existing, TOKEN_ALIASES) {
            object.insert("access_token".to_string(), json!(token));
        }
    }
    let mut configuration = Map::new();
    normalize_request_secrets(provider_slug, &mut object, &mut configuration)?;
    *secrets = Value::Object(object);
    Ok(())
}

pub fn credentials_from_stored(
    envelope: &Value,
    configuration: &Value,
) -> Result<MastodonCredentials, IntegrationError> {
    MastodonCredentials::from_stored(envelope, configuration)
        .map_err(|_| IntegrationError::Validation(INVALID_CREDENTIAL_MESSAGE.to_string()))
}

pub fn credentials_from_envelope(
    envelope: &Value,
) -> Result<MastodonCredentials, IntegrationError> {
    MastodonCredentials::from_envelope(envelope)
        .map_err(|_| IntegrationError::Validation(INVALID_CREDENTIAL_MESSAGE.to_string()))
}

fn map_verify_error(error: String) -> IntegrationError {
    if error.starts_with("invalid_request:")
        || error.contains("status 401")
        || error.contains("status 403")
    {
        IntegrationError::Validation(INVALID_CREDENTIAL_MESSAGE.to_string())
    } else {
        IntegrationError::ProviderUnavailable
    }
}

pub async fn verify_with_client(
    client: &MastodonClient,
    credentials: &MastodonCredentials,
) -> Result<MastodonAccount, IntegrationError> {
    credentials
        .validate()
        .map_err(|_| IntegrationError::Validation(INVALID_CREDENTIAL_MESSAGE.to_string()))?;
    client
        .verify_credentials(&credentials.access_token)
        .await
        .map_err(|error| {
            log::warn!("Mastodon credential verification failed: {error}");
            map_verify_error(error)
        })
}

pub async fn fetch_account(
    envelope: &Value,
    configuration: &Value,
) -> Result<MastodonAccount, IntegrationError> {
    let credentials = credentials_from_stored(envelope, configuration)?;
    let client = MastodonClient::new(
        Arc::new(RestMastodonTransport),
        &credentials.base_url,
    )
    .map_err(|_| IntegrationError::Validation(INVALID_CREDENTIAL_MESSAGE.to_string()))?;
    verify_with_client(&client, &credentials).await
}

pub async fn verify_connection(
    envelope: &Value,
    configuration: &Value,
) -> Result<(), IntegrationError> {
    fetch_account(envelope, configuration).await.map(|_| ())
}
