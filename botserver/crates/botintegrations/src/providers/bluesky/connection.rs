//! Bluesky connection metadata and Vault envelope rules (#4581).
//!
//! The AT Protocol identifier (handle) and app password are both stored in
//! the Vault envelope. They never live in the connection `configuration`
//! column, bot config, audit metadata or logs.

use std::sync::Arc;

use serde_json::{json, Map, Value};

use super::client::{BlueskyClient, RestAtpTransport};
use crate::error::IntegrationError;

const MAX_IDENTIFIER_LEN: usize = 253;
const MAX_APP_PASSWORD_LEN: usize = 512;
const CONFIG_FORBIDDEN_KEYS: &[&str] = &[
    "identifier",
    "handle",
    "username",
    "app_password",
    "password",
    "token",
];

#[derive(Clone)]
pub struct BlueskyCredentials {
    pub identifier: String,
    pub app_password: String,
}

impl BlueskyCredentials {
    pub fn validate(&self) -> Result<(), String> {
        Self::from_parts(&self.identifier, &self.app_password).map(|_| ())
    }

    pub fn from_parts(identifier: &str, app_password: &str) -> Result<Self, String> {
        let identifier = identifier.trim();
        let app_password = app_password.trim();
        validate_identifier(identifier)?;
        if app_password.is_empty() {
            return Err("bluesky app_password is required".to_string());
        }
        if app_password.len() > MAX_APP_PASSWORD_LEN {
            return Err(format!(
                "bluesky app_password must be at most {MAX_APP_PASSWORD_LEN} characters"
            ));
        }
        if app_password.chars().any(char::is_control) {
            return Err("bluesky app_password must not contain control characters".to_string());
        }
        Ok(Self {
            identifier: identifier.to_string(),
            app_password: app_password.to_string(),
        })
    }

    pub fn from_envelope(envelope: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "bluesky credential envelope must be an object".to_string())?;
        let identifier = first_text(object, &["identifier", "handle"])
            .ok_or_else(|| "bluesky identifier is required".to_string())?;
        let app_password = first_text(object, &["app_password", "password"])
            .ok_or_else(|| "bluesky app_password is required".to_string())?;
        Self::from_parts(&identifier, &app_password)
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

pub fn validate_identifier(identifier: &str) -> Result<(), String> {
    let trimmed = identifier.trim();
    if trimmed.is_empty() {
        return Err("bluesky identifier (handle) is required".to_string());
    }
    if trimmed.len() > MAX_IDENTIFIER_LEN {
        return Err(format!(
            "bluesky identifier must be at most {MAX_IDENTIFIER_LEN} characters"
        ));
    }
    let invalid = trimmed.chars().any(|ch| {
        ch.is_whitespace()
            || ch.is_control()
            || matches!(ch, '/' | '\\' | '?' | '#' | '"' | '\'' | '<' | '>' | '`')
    });
    if invalid {
        return Err("bluesky identifier must be a handle or DID without spaces".to_string());
    }
    if !trimmed.starts_with("did:") && !trimmed.contains('.') {
        return Err("bluesky identifier must be a handle with a domain or a DID".to_string());
    }
    Ok(())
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

/// Moves identifier and app password into the Vault secret map for Bluesky
/// connections and removes them from non-secret configuration.
pub fn normalize_request_secrets(
    provider_slug: &str,
    secrets: &mut Map<String, Value>,
    configuration: &mut Map<String, Value>,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("bluesky") {
        return Ok(());
    }
    let identifier = take_secret(secrets, &["identifier", "handle"])
        .or_else(|| take_configuration(configuration, &["identifier", "handle", "username"]));
    let app_password = take_secret(secrets, &["app_password", "password"])
        .or_else(|| take_configuration(configuration, &["app_password", "password"]));
    for key in CONFIG_FORBIDDEN_KEYS {
        configuration.remove(*key);
    }
    let credentials = BlueskyCredentials::from_parts(
        identifier.as_deref().unwrap_or(""),
        app_password.as_deref().unwrap_or(""),
    )
    .map_err(IntegrationError::Validation)?;
    secrets.insert("identifier".to_string(), json!(credentials.identifier));
    secrets.insert("app_password".to_string(), json!(credentials.app_password));
    secrets.remove("handle");
    secrets.remove("password");
    secrets.remove("token");
    Ok(())
}

/// Preserves the stored identifier when rotating only the app password.
pub fn merge_rotation(
    provider_slug: &str,
    secrets: &mut Value,
    existing: &Value,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("bluesky") {
        return Ok(());
    }
    let mut object = secrets
        .as_object()
        .cloned()
        .ok_or_else(|| IntegrationError::Validation("secrets must be a JSON object".to_string()))?;
    if !object.contains_key("identifier") && !object.contains_key("handle") {
        if let Some(identifier) = first_text_value(existing, &["identifier", "handle"]) {
            object.insert("identifier".to_string(), json!(identifier));
        }
    }
    if !object.contains_key("app_password") && !object.contains_key("password") {
        if let Some(password) = first_text_value(existing, &["app_password", "password"]) {
            object.insert("app_password".to_string(), json!(password));
        }
    }
    let mut configuration = Map::new();
    normalize_request_secrets(provider_slug, &mut object, &mut configuration)?;
    *secrets = Value::Object(object);
    Ok(())
}

pub fn credentials_from_envelope(envelope: &Value) -> Result<BlueskyCredentials, IntegrationError> {
    BlueskyCredentials::from_envelope(envelope)
        .map_err(|_| IntegrationError::Validation("Bluesky identifier or app password is invalid".to_string()))
}

/// Tests AT Protocol session creation for the stored envelope. Errors are
/// static so handles, app passwords and provider bodies never leak.
pub async fn verify_session(envelope: &Value) -> Result<(), IntegrationError> {
    let credentials = credentials_from_envelope(envelope)?;
    let client = BlueskyClient::new(Arc::new(RestAtpTransport));
    client.create_session(&credentials).await.map(|_| ()).map_err(|error| {
        if error.starts_with("invalid_request:") {
            IntegrationError::Validation(
                "Bluesky identifier or app password is invalid".to_string(),
            )
        } else {
            IntegrationError::ProviderUnavailable
        }
    })
}
