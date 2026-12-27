//! Brevo credential envelope validation and connection lifecycle helpers.
//!
//! Brevo issues a single dashboard API key created under Settings > SMTP &
//! API > API keys. The key is kept in the Vault envelope and sent in the
//! `api-key` header only; credential-shaped fields are rejected from the
//! non-secret connection configuration.

use serde_json::{json, Map, Value};

use super::client::{json_request, origin, BrevoTransport, RestBrevoTransport};
use crate::error::IntegrationError;
use crate::providers::rest_client;

const MAX_CREDENTIAL_LEN: usize = 4096;
const API_KEY_ALIASES: &[&str] = &["api_key", "brevo_api_key", "api-key", "token"];
const CONFIG_FORBIDDEN_KEYS: &[&str] = &[
    "api_key",
    "brevo_api_key",
    "api-key",
    "token",
    "secret",
    "password",
    "authorization",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrevoCredentials {
    pub api_key: String,
}

fn validate_api_key(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("brevo api_key is required".to_string());
    }
    if trimmed.len() > MAX_CREDENTIAL_LEN {
        return Err(format!(
            "brevo api_key must be at most {MAX_CREDENTIAL_LEN} characters"
        ));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err("brevo api_key must not contain whitespace or control characters".to_string());
    }
    Ok(trimmed.to_string())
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

impl BrevoCredentials {
    pub fn from_parts(api_key: &str) -> Result<Self, String> {
        Ok(Self {
            api_key: validate_api_key(api_key)?,
        })
    }

    pub fn from_envelope(envelope: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "brevo credential envelope must be an object".to_string())?;
        let api_key = first_text(object, API_KEY_ALIASES)
            .ok_or_else(|| "brevo credential key api_key is required".to_string())?;
        Self::from_parts(&api_key)
    }

    pub fn from_stored(envelope: &Value, configuration: &Value) -> Result<Self, String> {
        if let Some(config) = configuration.as_object() {
            for key in CONFIG_FORBIDDEN_KEYS {
                if first_text(config, &[key]).is_some() {
                    return Err(format!(
                        "brevo {key} must be stored in Vault, not configuration"
                    ));
                }
            }
        }
        Self::from_envelope(envelope)
    }
}

/// Moves the Brevo API key into the Vault secret map, validates it and strips
/// credential-shaped keys from the connection configuration.
pub fn normalize_request_secrets(
    provider_slug: &str,
    secrets: &mut Map<String, Value>,
    configuration: &mut Map<String, Value>,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("brevo") {
        return Ok(());
    }
    let api_key = take_secret(secrets, API_KEY_ALIASES)
        .or_else(|| take_configuration(configuration, API_KEY_ALIASES));
    for key in CONFIG_FORBIDDEN_KEYS {
        configuration.remove(*key);
    }
    for key in API_KEY_ALIASES {
        secrets.remove(*key);
    }
    let Some(api_key) = api_key else {
        return Err(IntegrationError::Validation(
            "brevo credential key api_key is required".to_string(),
        ));
    };
    let credentials =
        BrevoCredentials::from_parts(&api_key).map_err(IntegrationError::Validation)?;
    secrets.insert("api_key".to_string(), json!(credentials.api_key));
    Ok(())
}

/// Preserves the existing key when rotating only one credential, then applies
/// the same validation as connection creation.
pub fn merge_rotation(
    provider_slug: &str,
    secrets: &mut Value,
    existing: &Value,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("brevo") {
        return Ok(());
    }
    let mut merged = existing.as_object().cloned().unwrap_or_default();
    if let Some(object) = secrets.as_object() {
        for (key, value) in object {
            if value.is_null() {
                continue;
            }
            if let Some(text) = value.as_str() {
                if text.trim().is_empty() {
                    continue;
                }
            }
            merged.insert(key.clone(), value.clone());
        }
    }
    let mut configuration = Map::new();
    normalize_request_secrets("brevo", &mut merged, &mut configuration)?;
    *secrets = Value::Object(merged);
    Ok(())
}

/// Proves the stored API key against the official account endpoint. Returns
/// static error sentinels only.
pub async fn verify_connection(credentials: &Value) -> Result<(), IntegrationError> {
    let credentials = BrevoCredentials::from_envelope(credentials).map_err(|_| {
        IntegrationError::Validation("Brevo API key is missing or invalid".to_string())
    })?;
    verify_with_transport(&credentials, &RestBrevoTransport)
        .await
        .map_err(map_verify_error)
}

fn map_verify_error(error: String) -> IntegrationError {
    if error.starts_with("invalid_request:") || error.starts_with("invalid_response:") {
        return IntegrationError::Validation(error);
    }
    if error.contains("status 401") || error.contains("status 403") {
        return IntegrationError::Validation(
            "Brevo rejected the stored API key; reconnect Brevo in Integrations".to_string(),
        );
    }
    if error.contains("status 429") {
        return IntegrationError::Validation(
            "Brevo rate limited the connection test; retry later".to_string(),
        );
    }
    IntegrationError::ProviderUnavailable
}

pub async fn verify_with_transport(
    credentials: &BrevoCredentials,
    transport: &dyn BrevoTransport,
) -> Result<(), String> {
    let request = json_request(
        reqwest::Method::GET,
        origin("/account"),
        Some(&credentials.api_key),
        None,
    );
    let response = transport.send(request).await?;
    response.require_success("Brevo connection test")
}

pub(crate) fn missing_credentials_error() -> String {
    rest_client::invalid("credential key api_key is required".to_string())
}
