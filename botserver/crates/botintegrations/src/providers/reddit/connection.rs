//! Reddit connection metadata and Vault envelope rules (#4588).
//!
//! The OAuth access/refresh tokens, client secret and optional user agent are
//! stored only in the Vault envelope. The selected subreddit, OAuth client id
//! and non-secret target selectors live in the connection configuration; no
//! credential is ever written to `configuration` or returned to callers.

use std::sync::Arc;

use botchannels::reddit::ReqwestRedditTransport;
use serde_json::{json, Map, Value};

use super::client::RedditClient;
use super::limits::{
    normalize_subreddit_name, resolve_user_agent, DEFAULT_USER_AGENT,
};
use crate::error::IntegrationError;

const MAX_TOKEN_LEN: usize = 4096;
const CONFIG_FORBIDDEN_KEYS: &[&str] = &[
    "token",
    "access_token",
    "refresh_token",
    "authorization",
    "password",
    "secret",
    "client_secret",
];
const CLIENT_SECRET_KEYS: &[&str] = &[
    "client_secret",
    "consumer_secret",
];
const TOKEN_KEYS: &[&str] = &["token", "access_token"];
const REFRESH_KEYS: &[&str] = &["refresh_token"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedditCredentials {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub user_agent: String,
    pub subreddit: Option<String>,
}

fn validate_token(raw: &str, field: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(format!("reddit {field} is required"));
    }
    if trimmed.len() > MAX_TOKEN_LEN {
        return Err(format!(
            "reddit {field} must be at most {MAX_TOKEN_LEN} characters"
        ));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(format!(
            "reddit {field} must not contain whitespace or control characters"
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

fn first_text_value(value: &Value, keys: &[&str]) -> Option<String> {
    value.as_object().and_then(|object| first_text(object, keys))
}

fn config_text(configuration: &Value, keys: &[&str]) -> Option<String> {
    configuration
        .as_object()
        .and_then(|object| first_text(object, keys))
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

impl RedditCredentials {
    pub fn validate(&self) -> Result<(), String> {
        Self::from_parts(
            &self.access_token,
            self.refresh_token.as_deref(),
            Some(&self.user_agent),
            self.subreddit.as_deref(),
        )
        .map(|_| ())
    }

    pub fn from_parts(
        access_token: &str,
        refresh_token: Option<&str>,
        user_agent: Option<&str>,
        subreddit: Option<&str>,
    ) -> Result<Self, String> {
        let access_token = validate_token(access_token, "access_token")?;
        let refresh_token = match refresh_token.map(str::trim).filter(|text| !text.is_empty()) {
            Some(value) => Some(validate_token(value, "refresh_token")?),
            None => None,
        };
        let user_agent = resolve_user_agent(user_agent)?;
        let subreddit = match subreddit.map(str::trim).filter(|text| !text.is_empty()) {
            Some(value) => Some(normalize_subreddit_name(value)?),
            None => None,
        };
        Ok(Self {
            access_token,
            refresh_token,
            user_agent,
            subreddit,
        })
    }

    pub fn from_envelope(envelope: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "reddit credential envelope must be an object".to_string())?;
        let token = first_text(object, TOKEN_KEYS)
            .ok_or_else(|| "reddit access token is required".to_string())?;
        let refresh = first_text(object, REFRESH_KEYS);
        let user_agent = first_text(object, &["user_agent"]).or_else(|| Some(DEFAULT_USER_AGENT.to_string()));
        let subreddit = first_text(object, &["subreddit", "target_subreddit"]);
        Self::from_parts(
            &token,
            refresh.as_deref(),
            user_agent.as_deref(),
            subreddit.as_deref(),
        )
    }

    pub fn from_stored(envelope: &Value, configuration: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "reddit credential envelope must be an object".to_string())?;
        if let Some(config) = configuration.as_object() {
            for key in CONFIG_FORBIDDEN_KEYS {
                if first_text(config, &[key]).is_some() {
                    return Err(format!("reddit {key} must be stored in Vault, not configuration"));
                }
            }
        }
        let token = first_text(object, TOKEN_KEYS)
            .ok_or_else(|| "reddit access token is required".to_string())?;
        let refresh = first_text(object, REFRESH_KEYS);
        let user_agent = first_text(object, &["user_agent"])
            .or_else(|| config_text(configuration, &["user_agent"]))
            .or_else(|| Some(DEFAULT_USER_AGENT.to_string()));
        let subreddit = config_text(configuration, &["subreddit", "target_subreddit"])
            .or_else(|| first_text(object, &["subreddit", "target_subreddit"]));
        Self::from_parts(
            &token,
            refresh.as_deref(),
            user_agent.as_deref(),
            subreddit.as_deref(),
        )
    }
}

/// Moves Reddit OAuth tokens and client secrets into the Vault secret map and
/// removes them from non-secret configuration. Subreddit and user agent stay in
/// configuration; a missing token is rejected before Vault is touched.
pub fn normalize_request_secrets(
    provider_slug: &str,
    secrets: &mut Map<String, Value>,
    configuration: &mut Map<String, Value>,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("reddit") {
        return Ok(());
    }
    let token = take_secret(secrets, TOKEN_KEYS)
        .or_else(|| take_configuration(configuration, TOKEN_KEYS));
    let refresh = take_secret(secrets, REFRESH_KEYS)
        .or_else(|| take_configuration(configuration, REFRESH_KEYS));
    let client_secret = take_secret(secrets, CLIENT_SECRET_KEYS)
        .or_else(|| take_configuration(configuration, CLIENT_SECRET_KEYS));
    let client_id = take_secret(secrets, &["client_id"])
        .or_else(|| take_configuration(configuration, &["client_id"]));
    let user_agent = take_secret(secrets, &["user_agent"])
        .or_else(|| take_configuration(configuration, &["user_agent"]));
    let subreddit = take_secret(secrets, &["subreddit", "target_subreddit"])
        .or_else(|| take_configuration(configuration, &["subreddit", "target_subreddit"]));
    for key in CONFIG_FORBIDDEN_KEYS {
        configuration.remove(*key);
    }
    for key in CLIENT_SECRET_KEYS.iter().chain(REFRESH_KEYS.iter()) {
        secrets.remove(*key);
    }
    let token = token.ok_or_else(|| {
        IntegrationError::Validation(
            "reddit access token is required; connect Reddit through OAuth or paste a token"
                .to_string(),
        )
    })?;
    let credentials = RedditCredentials::from_parts(
        &token,
        refresh.as_deref(),
        user_agent.as_deref(),
        subreddit.as_deref(),
    )
    .map_err(IntegrationError::Validation)?;
    secrets.insert("token".to_string(), json!(credentials.access_token));
    if let Some(value) = credentials.refresh_token.as_ref() {
        secrets.insert("refresh_token".to_string(), json!(value));
    }
    if let Some(value) = client_secret.as_ref() {
        secrets.insert("client_secret".to_string(), json!(value));
    }
    if let Some(value) = client_id.as_ref() {
        secrets.insert("client_id".to_string(), json!(value));
    }
    if let Some(value) = credentials.subreddit.as_ref() {
        configuration.insert("subreddit".to_string(), json!(value));
    }
    if credentials.user_agent != DEFAULT_USER_AGENT {
        configuration.insert("user_agent".to_string(), json!(credentials.user_agent));
    } else {
        configuration.remove("user_agent");
    }
    secrets.remove("access_token");
    secrets.remove("user_agent");
    secrets.remove("subreddit");
    Ok(())
}

/// Preserves the stored Reddit token/subreddit when rotating only one field.
pub fn merge_rotation(
    provider_slug: &str,
    secrets: &mut Value,
    existing: &Value,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case("reddit") {
        return Ok(());
    }
    let mut object = secrets
        .as_object()
        .cloned()
        .ok_or_else(|| IntegrationError::Validation("secrets must be a JSON object".to_string()))?;
    if !TOKEN_KEYS.iter().any(|key| object.contains_key(*key)) {
        if let Some(token) = first_text_value(existing, TOKEN_KEYS) {
            object.insert("token".to_string(), json!(token));
        }
    }
    if !REFRESH_KEYS.iter().any(|key| object.contains_key(*key)) {
        if let Some(refresh) = first_text_value(existing, REFRESH_KEYS) {
            object.insert("refresh_token".to_string(), json!(refresh));
        }
    }
    if !object.contains_key("user_agent") {
        if let Some(user_agent) = first_text_value(existing, &["user_agent"]) {
            object.insert("user_agent".to_string(), json!(user_agent));
        }
    }
    if !object.contains_key("subreddit") {
        if let Some(subreddit) = first_text_value(existing, &["subreddit", "target_subreddit"]) {
            object.insert("subreddit".to_string(), json!(subreddit));
        }
    }
    let mut configuration = Map::new();
    normalize_request_secrets(provider_slug, &mut object, &mut configuration)?;
    *secrets = Value::Object(object);
    Ok(())
}

pub fn credentials_from_envelope(
    envelope: &Value,
    configuration: &Value,
) -> Result<RedditCredentials, IntegrationError> {
    RedditCredentials::from_stored(envelope, configuration).map_err(|_| {
        IntegrationError::Validation(
            "Reddit OAuth token or selected subreddit is invalid".to_string(),
        )
    })
}

fn map_verify_error(error: String) -> IntegrationError {
    if error.starts_with("invalid_request:") {
        return IntegrationError::Validation(error.trim_start_matches("invalid_request:").trim().to_string());
    }
    if error.starts_with("authentication_failed:") || error.starts_with("permission_denied:") {
        return IntegrationError::Validation(
            "Reddit rejected the stored OAuth token; reconnect Reddit in Integrations".to_string(),
        );
    }
    if error.starts_with("not_found:") {
        return IntegrationError::Validation(
            "Reddit subreddit was not found; select another subreddit".to_string(),
        );
    }
    IntegrationError::ProviderUnavailable
}

pub async fn verify_with_client(
    client: &RedditClient,
    credentials: &RedditCredentials,
) -> Result<(), IntegrationError> {
    credentials.validate().map_err(IntegrationError::Validation)?;
    client
        .get_me(credentials)
        .await
        .map_err(map_verify_error)?;
    if let Some(subreddit) = credentials.subreddit.as_deref() {
        let about = client
            .get_subreddit_about(credentials, subreddit)
            .await
            .map_err(map_verify_error)?;
        if about.user_is_banned.unwrap_or(false) {
            return Err(IntegrationError::Validation(format!(
                "Reddit account is banned from r/{subreddit}"
            )));
        }
    }
    Ok(())
}

pub async fn verify_connection(
    envelope: &Value,
    configuration: &Value,
) -> Result<(), IntegrationError> {
    let credentials = credentials_from_envelope(envelope, configuration)?;
    let client = RedditClient::new(Arc::new(ReqwestRedditTransport::new()));
    verify_with_client(&client, &credentials).await
}

pub fn selected_configuration(configuration: &Value) -> Value {
    json!({
        "subreddit": config_text(configuration, &["subreddit", "target_subreddit"]),
        "user_agent": config_text(configuration, &["user_agent"]),
    })
}
