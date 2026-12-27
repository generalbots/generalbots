//! Google Business Profile connection metadata and Vault envelope rules (#4583).
//!
//! The OAuth access/refresh tokens stay only in the Vault envelope. The
//! selected account and location are non-secret target selectors stored in
//! the connection configuration and never cross tenant scopes.

use std::sync::Arc;

use serde_json::{json, Map, Value};

use super::client::{GoogleBusinessProfileClient, RestGbpTransport};
use super::limits::clean_id;
use crate::error::IntegrationError;

const MAX_TOKEN_LEN: usize = 4096;
const CONFIG_FORBIDDEN_KEYS: &[&str] = &[
    "token",
    "access_token",
    "refresh_token",
    "authorization",
    "password",
    "secret",
];

#[derive(Clone, PartialEq, Eq)]
pub struct GoogleBusinessProfileCredentials {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub account_id: Option<String>,
    pub location_id: Option<String>,
}

fn validate_token(raw: &str, field: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(format!("google_business_profile {field} is required"));
    }
    if trimmed.len() > MAX_TOKEN_LEN {
        return Err(format!(
            "google_business_profile {field} must be at most {MAX_TOKEN_LEN} characters"
        ));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(format!(
            "google_business_profile {field} must not contain whitespace or control characters"
        ));
    }
    Ok(trimmed.to_string())
}

fn clean_optional(raw: Option<&str>, prefix: &str, field: &str) -> Result<Option<String>, String> {
    let Some(value) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    clean_id(value, prefix, field).map(Some)
}

impl GoogleBusinessProfileCredentials {
    pub fn validate(&self) -> Result<(), String> {
        Self::from_parts(
            &self.access_token,
            self.refresh_token.as_deref(),
            self.account_id.as_deref(),
            self.location_id.as_deref(),
        )
        .map(|_| ())
    }

    pub fn from_parts(
        access_token: &str,
        refresh_token: Option<&str>,
        account_id: Option<&str>,
        location_id: Option<&str>,
    ) -> Result<Self, String> {
        let access_token = validate_token(access_token, "access_token")?;
        let refresh_token = match refresh_token.map(str::trim).filter(|text| !text.is_empty()) {
            Some(value) => Some(validate_token(value, "refresh_token")?),
            None => None,
        };
        let account_id = clean_optional(account_id, "accounts/", "account_id")?;
        let location_id = clean_optional(location_id, "locations/", "location_id")?;
        Ok(Self {
            access_token,
            refresh_token,
            account_id,
            location_id,
        })
    }

    pub fn from_envelope(envelope: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "google_business_profile credential envelope must be an object".to_string())?;
        let token = first_text(object, &["token", "access_token"])
            .ok_or_else(|| "google_business_profile access token is required".to_string())?;
        let refresh = first_text(object, &["refresh_token"]);
        let account = first_text(object, &["account_id"]);
        let location = first_text(object, &["location_id"]);
        Self::from_parts(
            &token,
            refresh.as_deref(),
            account.as_deref(),
            location.as_deref(),
        )
    }

    pub fn from_stored(envelope: &Value, configuration: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "google_business_profile credential envelope must be an object".to_string())?;
        if let Some(config) = configuration.as_object() {
            for key in ["token", "access_token", "refresh_token", "authorization", "password"] {
                if first_text(config, &[key]).is_some() {
                    return Err(format!(
                        "google_business_profile {key} must be stored in Vault, not configuration"
                    ));
                }
            }
        }
        let config = configuration.as_object();
        let read_config = |keys: &[&str]| -> Option<String> {
            config.and_then(|object| first_text(object, keys))
        };
        let token = first_text(object, &["token", "access_token"])
            .ok_or_else(|| "google_business_profile access token is required".to_string())?;
        let refresh = first_text(object, &["refresh_token"]);
        let account = first_text(object, &["account_id"])
            .or_else(|| read_config(&["account_id"]));
        let location = first_text(object, &["location_id"])
            .or_else(|| read_config(&["location_id"]));
        Self::from_parts(
            &token,
            refresh.as_deref(),
            account.as_deref(),
            location.as_deref(),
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

fn normalize_into(
    secrets: &mut Map<String, Value>,
    configuration: &mut Map<String, Value>,
) -> Result<(), IntegrationError> {
    let token = take_secret(secrets, &["token", "access_token"])
        .or_else(|| take_configuration(configuration, &["token", "access_token"]));
    let refresh = take_secret(secrets, &["refresh_token"])
        .or_else(|| take_configuration(configuration, &["refresh_token"]));
    let account = take_secret(secrets, &["account_id"])
        .or_else(|| take_configuration(configuration, &["account_id"]));
    let location = take_secret(secrets, &["location_id"])
        .or_else(|| take_configuration(configuration, &["location_id"]));
    for key in CONFIG_FORBIDDEN_KEYS {
        configuration.remove(*key);
    }
    for key in ["token", "access_token", "refresh_token", "account_id", "location_id"] {
        secrets.remove(key);
    }
    let credentials = GoogleBusinessProfileCredentials::from_parts(
        token.as_deref().unwrap_or(""),
        refresh.as_deref(),
        account.as_deref(),
        location.as_deref(),
    )
    .map_err(IntegrationError::Validation)?;
    secrets.insert("token".to_string(), json!(credentials.access_token));
    if let Some(refresh_token) = credentials.refresh_token.as_ref() {
        secrets.insert("refresh_token".to_string(), json!(refresh_token));
    }
    if let Some(account_id) = credentials.account_id.as_ref() {
        configuration.insert("account_id".to_string(), json!(account_id));
    }
    if let Some(location_id) = credentials.location_id.as_ref() {
        configuration.insert("location_id".to_string(), json!(location_id));
    }
    Ok(())
}

/// Moves OAuth tokens into the Vault secret map for Google Business Profile
/// connections and keeps only the non-secret account/location selectors in
/// configuration.
pub fn normalize_request_secrets(
    provider_slug: &str,
    secrets: &mut Map<String, Value>,
    configuration: &mut Map<String, Value>,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("google_business_profile") {
        return Ok(());
    }
    normalize_into(secrets, configuration)
}

/// Preserves the stored refresh token when rotating only the access token.
pub fn merge_rotation(
    provider_slug: &str,
    secrets: &mut Value,
    existing: &Value,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("google_business_profile") {
        return Ok(());
    }
    let mut object = secrets
        .as_object()
        .cloned()
        .ok_or_else(|| IntegrationError::Validation("secrets must be a JSON object".to_string()))?;
    if !object.contains_key("refresh_token") {
        if let Some(refresh) = first_text_value(existing, &["refresh_token"]) {
            object.insert("refresh_token".to_string(), json!(refresh));
        }
    }
    if !object.contains_key("token") && !object.contains_key("access_token") {
        if let Some(token) = first_text_value(existing, &["token", "access_token"]) {
            object.insert("token".to_string(), json!(token));
        }
    }
    let mut configuration = Map::new();
    normalize_into(&mut object, &mut configuration)?;
    *secrets = Value::Object(object);
    Ok(())
}

pub fn credentials_from_envelope(
    envelope: &Value,
    configuration: &Value,
) -> Result<GoogleBusinessProfileCredentials, IntegrationError> {
    GoogleBusinessProfileCredentials::from_stored(envelope, configuration).map_err(|_| {
        IntegrationError::Validation(
            "Google Business Profile stored credentials or location are invalid".to_string(),
        )
    })
}

fn map_verify_error(error: &str) -> IntegrationError {
    if error.starts_with("authentication_failed:")
        || error.starts_with("permission_denied:")
        || error.starts_with("invalid_request:")
    {
        IntegrationError::Validation(
            "Google Business Profile token was rejected or lacks the business.manage scope"
                .to_string(),
        )
    } else {
        IntegrationError::ProviderUnavailable
    }
}

pub async fn verify_with_client(
    client: &GoogleBusinessProfileClient,
    credentials: &GoogleBusinessProfileCredentials,
) -> Result<(), IntegrationError> {
    credentials.validate().map_err(IntegrationError::Validation)?;
    client
        .list_accounts(&credentials.access_token)
        .await
        .map_err(|error| map_verify_error(&error))?;
    if let Some(account_id) = credentials.account_id.as_deref() {
        let locations = client
            .list_locations(&credentials.access_token, account_id)
            .await
            .map_err(|error| map_verify_error(&error))?;
        if let Some(location_id) = credentials.location_id.as_deref() {
            if !locations.iter().any(|location| location.location_id == location_id) {
                return Err(IntegrationError::Validation(
                    "Google Business Profile location does not belong to the selected account"
                        .to_string(),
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
    let client = GoogleBusinessProfileClient::new(Arc::new(RestGbpTransport));
    verify_with_client(&client, &credentials).await
}

pub fn selected_configuration(configuration: &Value) -> Value {
    let config = configuration.as_object();
    let read = |key: &str| {
        config
            .and_then(|object| object.get(key))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    json!({
        "account_id": read("account_id"),
        "location_id": read("location_id"),
        "location_title": read("location_title"),
    })
}
