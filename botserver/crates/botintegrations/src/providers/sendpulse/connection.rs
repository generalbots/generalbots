//! SendPulse credential envelope validation and connection lifecycle helpers.
//!
//! SendPulse issues OAuth 2.0 client credentials (`client_id` and
//! `client_secret`) from the account API settings. Both values are kept in the
//! Vault envelope; a pre-issued `access_token`/`token` is also accepted so
//! existing tenant credentials can connect without re-issuing. Non-secret
//! values never carry credential material into configuration.

use serde_json::{json, Map, Value};

use super::client::{
    json_request, origin, resolve_access_token, RestSendPulseTransport, SendPulseTransport,
};
use crate::error::IntegrationError;
use crate::providers::rest_client;

const MAX_CREDENTIAL_LEN: usize = 4096;
const CONFIG_FORBIDDEN_KEYS: &[&str] = &[
    "client_id",
    "client_secret",
    "api_id",
    "api_secret",
    "access_token",
    "token",
    "authorization",
    "password",
    "secret",
];
const CLIENT_ID_ALIASES: &[&str] = &["client_id", "api_id"];
const CLIENT_SECRET_ALIASES: &[&str] = &["client_secret", "api_secret", "secret"];
const TOKEN_ALIASES: &[&str] = &["access_token", "token"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendPulseCredentials {
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub access_token: Option<String>,
}

fn validate_value(raw: &str, field: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(format!("sendpulse {field} is required"));
    }
    if trimmed.len() > MAX_CREDENTIAL_LEN {
        return Err(format!(
            "sendpulse {field} must be at most {MAX_CREDENTIAL_LEN} characters"
        ));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(format!(
            "sendpulse {field} must not contain whitespace or control characters"
        ));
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

impl SendPulseCredentials {
    pub fn from_parts(
        client_id: Option<&str>,
        client_secret: Option<&str>,
        access_token: Option<&str>,
    ) -> Result<Self, String> {
        let client_id = client_id
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|text| validate_value(text, "client_id"))
            .transpose()?;
        let client_secret = client_secret
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|text| validate_value(text, "client_secret"))
            .transpose()?;
        let access_token = access_token
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|text| validate_value(text, "access_token"))
            .transpose()?;
        match (&client_id, &client_secret, &access_token) {
            (Some(_), Some(_), _) => Ok(Self {
                client_id,
                client_secret,
                access_token,
            }),
            (None, None, Some(_)) => Ok(Self {
                client_id: None,
                client_secret: None,
                access_token,
            }),
            (Some(_), None, _) | (None, Some(_), _) => Err(
                "sendpulse client_id and client_secret must be provided together".to_string(),
            ),
            (None, None, None) => Err(
                "sendpulse requires client_id and client_secret or an access_token".to_string(),
            ),
        }
    }

    pub fn from_envelope(envelope: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "sendpulse credential envelope must be an object".to_string())?;
        let client_id = first_text(object, CLIENT_ID_ALIASES);
        let client_secret = first_text(object, CLIENT_SECRET_ALIASES);
        let access_token = first_text(object, TOKEN_ALIASES);
        Self::from_parts(
            client_id.as_deref(),
            client_secret.as_deref(),
            access_token.as_deref(),
        )
    }

    pub fn from_stored(envelope: &Value, configuration: &Value) -> Result<Self, String> {
        if let Some(config) = configuration.as_object() {
            for key in CONFIG_FORBIDDEN_KEYS {
                if first_text(config, &[key]).is_some() {
                    return Err(format!(
                        "sendpulse {key} must be stored in Vault, not configuration"
                    ));
                }
            }
        }
        Self::from_envelope(envelope)
    }
}

/// Moves the SendPulse client credentials into the Vault secret map, validates
/// the pair and strips credential-shaped keys from the connection
/// configuration.
pub fn normalize_request_secrets(
    provider_slug: &str,
    secrets: &mut Map<String, Value>,
    configuration: &mut Map<String, Value>,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("sendpulse") {
        return Ok(());
    }
    let client_id = take_secret(secrets, CLIENT_ID_ALIASES)
        .or_else(|| take_configuration(configuration, CLIENT_ID_ALIASES));
    let client_secret = take_secret(secrets, CLIENT_SECRET_ALIASES)
        .or_else(|| take_configuration(configuration, CLIENT_SECRET_ALIASES));
    let access_token = take_secret(secrets, TOKEN_ALIASES)
        .or_else(|| take_configuration(configuration, TOKEN_ALIASES));
    for key in CONFIG_FORBIDDEN_KEYS {
        configuration.remove(*key);
    }
    for key in [
        "client_id",
        "client_secret",
        "api_id",
        "api_secret",
        "access_token",
        "token",
        "secret",
    ] {
        secrets.remove(key);
    }
    let credentials = SendPulseCredentials::from_parts(
        client_id.as_deref(),
        client_secret.as_deref(),
        access_token.as_deref(),
    )
    .map_err(IntegrationError::Validation)?;
    if let Some(value) = credentials.client_id.as_ref() {
        secrets.insert("client_id".to_string(), json!(value));
    }
    if let Some(value) = credentials.client_secret.as_ref() {
        secrets.insert("client_secret".to_string(), json!(value));
    }
    if let Some(value) = credentials.access_token.as_ref() {
        secrets.insert("access_token".to_string(), json!(value));
    }
    Ok(())
}

/// Preserves the existing client field when rotating only one credential, then
/// applies the same validation as connection creation.
pub fn merge_rotation(
    provider_slug: &str,
    secrets: &mut Value,
    existing: &Value,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("sendpulse") {
        return Ok(());
    }
    let mut merged = existing.as_object().cloned().unwrap_or_default();
    if let Some(object) = secrets.as_object() {
        for (key, value) in object {
            if value.is_null() || value.as_str().is_some_and(|text| text.trim().is_empty()) {
                continue;
            }
            merged.insert(key.clone(), value.clone());
        }
    }
    let mut configuration = Map::new();
    normalize_request_secrets("sendpulse", &mut merged, &mut configuration)?;
    *secrets = Value::Object(merged);
    Ok(())
}

/// Exchanges the Vault-stored client credentials for an access token and
/// verifies that the token can read sender domains. Returns static error
/// sentinels only.
pub async fn verify_connection(credentials: &Value) -> Result<(), String> {
    let credentials = SendPulseCredentials::from_envelope(credentials)?;
    verify_with_transport(&credentials, &RestSendPulseTransport).await
}

pub async fn verify_with_transport(
    credentials: &SendPulseCredentials,
    transport: &dyn SendPulseTransport,
) -> Result<(), String> {
    let token = resolve_access_token(credentials, transport).await?;
    let request = json_request(
        reqwest::Method::GET,
        origin("/smtp/domains"),
        Some(&token),
        None,
    );
    let response = transport.send(request).await?;
    response.require_success("SendPulse connection test")?;
    Ok(())
}

pub(crate) fn missing_credentials_error() -> String {
    rest_client::invalid(
        "credential keys client_id and client_secret or access_token are required".to_string(),
    )
}
