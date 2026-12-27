//! LinkedIn organic connection metadata and Vault envelope rules (#4578).
//!
//! The OAuth 2.0 access token (and optional refresh token) live only in the
//! Vault envelope. Member and organization ids are non-secret target
//! selectors stored in the connection configuration alongside `account_id`
//! and `page_id` aliases so the shared publishing connection view can render
//! the selected target.

use std::sync::Arc;

use serde_json::{json, Map, Value};

use super::authors::{normalize_author_id, parse_kind, AuthorKind};
use super::client::{LinkedInClient, RestLinkedInTransport};
use crate::error::IntegrationError;

pub const PROVIDER_SLUG: &str = "linkedin_organic";
const MAX_TOKEN_LEN: usize = 4096;
const CONFIG_FORBIDDEN_KEYS: &[&str] = &[
    "access_token",
    "oauth_token",
    "token",
    "refresh_token",
    "client_secret",
    "authorization",
    "password",
];
const SECRET_ALIAS_KEYS: &[&str] = &[
    "access_token",
    "oauth_token",
    "token",
    "refresh_token",
    "member_id",
    "organization_id",
    "page_id",
    "account_id",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedInOrganicCredentials {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub member_id: Option<String>,
    pub organization_id: Option<String>,
    pub author_type: Option<String>,
}

fn validate_token(raw: &str, field: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(format!("linkedin_organic {field} is required"));
    }
    if trimmed.len() > MAX_TOKEN_LEN {
        return Err(format!(
            "linkedin_organic {field} must be at most {MAX_TOKEN_LEN} characters"
        ));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(format!(
            "linkedin_organic {field} must not contain whitespace or control characters"
        ));
    }
    Ok(trimmed.to_string())
}

fn clean_optional(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn normalize_member(raw: Option<&str>) -> Result<Option<String>, String> {
    match clean_optional(raw) {
        Some(value) => normalize_author_id(&value, AuthorKind::Member).map(Some),
        None => Ok(None),
    }
}

fn normalize_organization(raw: Option<&str>) -> Result<Option<String>, String> {
    match clean_optional(raw) {
        Some(value) => normalize_author_id(&value, AuthorKind::Organization).map(Some),
        None => Ok(None),
    }
}

fn normalize_author_type(raw: Option<&str>) -> Result<Option<String>, String> {
    match clean_optional(raw) {
        Some(value) => parse_kind(&value)
            .map(|kind| Some(kind.as_str().to_string()))
            .ok_or_else(|| "linkedin_organic author_type must be member or organization".to_string()),
        None => Ok(None),
    }
}

impl LinkedInOrganicCredentials {
    pub fn from_parts(
        access_token: &str,
        refresh_token: Option<&str>,
        member_id: Option<&str>,
        organization_id: Option<&str>,
        author_type: Option<&str>,
    ) -> Result<Self, String> {
        let access_token = validate_token(access_token, "access_token")?;
        let refresh_token = match clean_optional(refresh_token) {
            Some(value) => Some(validate_token(&value, "refresh_token")?),
            None => None,
        };
        let member_id = normalize_member(member_id)?;
        let organization_id = normalize_organization(organization_id)?;
        let author_type = normalize_author_type(author_type)?;
        if author_type.as_deref() == Some("member") && member_id.is_none() {
            return Err("linkedin_organic member author requires a member_id".to_string());
        }
        if author_type.as_deref() == Some("organization") && organization_id.is_none() {
            return Err(
                "linkedin_organic organization author requires an organization_id".to_string(),
            );
        }
        Ok(Self {
            access_token,
            refresh_token,
            member_id,
            organization_id,
            author_type,
        })
    }

    pub fn validate(&self) -> Result<(), String> {
        Self::from_parts(
            &self.access_token,
            self.refresh_token.as_deref(),
            self.member_id.as_deref(),
            self.organization_id.as_deref(),
            self.author_type.as_deref(),
        )
        .map(|_| ())
    }

    pub fn from_envelope(envelope: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "linkedin_organic credential envelope must be an object".to_string())?;
        let access_token = first_text(object, &["access_token", "oauth_token", "token"])
            .ok_or_else(|| "linkedin_organic access_token is required".to_string())?;
        let refresh_token = first_text(object, &["refresh_token"]);
        let member_id = first_text(object, &["member_id", "account_id"]);
        let organization_id = first_text(object, &["organization_id", "page_id"]);
        let author_type = first_text(object, &["author_type"]);
        Self::from_parts(
            &access_token,
            refresh_token.as_deref(),
            member_id.as_deref(),
            organization_id.as_deref(),
            author_type.as_deref(),
        )
    }

    /// Loads credentials for an existing connection: rejects tokens mistakenly
    /// stored in the non-secret configuration column and reads only the
    /// documented target selectors from configuration.
    pub fn from_stored(envelope: &Value, configuration: &Value) -> Result<Self, String> {
        let object = envelope
            .as_object()
            .ok_or_else(|| "linkedin_organic credential envelope must be an object".to_string())?;
        let config = configuration.as_object();
        if let Some(config) = config {
            for key in ["access_token", "oauth_token", "token", "refresh_token"] {
                if first_text(config, &[key]).is_some() {
                    return Err(format!(
                        "linkedin_organic {key} must be stored in Vault, not configuration"
                    ));
                }
            }
        }
        let read_config = |keys: &[&str]| -> Option<String> {
            config.and_then(|object| first_text(object, keys))
        };
        let access_token = first_text(object, &["access_token", "oauth_token", "token"])
            .ok_or_else(|| "linkedin_organic access_token is required".to_string())?;
        let refresh_token =
            first_text(object, &["refresh_token"]).or_else(|| read_config(&["refresh_token"]));
        let member_id = first_text(object, &["member_id"])
            .or_else(|| read_config(&["member_id", "account_id"]));
        let organization_id = first_text(object, &["organization_id"])
            .or_else(|| read_config(&["organization_id", "page_id"]));
        let author_type =
            first_text(object, &["author_type"]).or_else(|| read_config(&["author_type"]));
        Self::from_parts(
            &access_token,
            refresh_token.as_deref(),
            member_id.as_deref(),
            organization_id.as_deref(),
            author_type.as_deref(),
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

/// Moves OAuth tokens into the Vault secret map and canonicalizes member/page
/// selectors in the non-secret configuration for `linkedin_organic`.
pub fn normalize_request_secrets(
    provider_slug: &str,
    secrets: &mut Map<String, Value>,
    configuration: &mut Map<String, Value>,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case(PROVIDER_SLUG) {
        return Ok(());
    }
    let access_token = take_secret(secrets, &["access_token", "oauth_token", "token"])
        .or_else(|| take_configuration(configuration, &["access_token", "oauth_token", "token"]));
    let refresh_token = take_secret(secrets, &["refresh_token"])
        .or_else(|| take_configuration(configuration, &["refresh_token"]));
    let member_id = take_secret(secrets, &["member_id", "account_id"])
        .or_else(|| take_configuration(configuration, &["member_id", "account_id"]));
    let organization_id = take_secret(secrets, &["organization_id", "page_id"])
        .or_else(|| take_configuration(configuration, &["organization_id", "page_id"]));
    let author_type = take_configuration(configuration, &["author_type"]);
    for key in CONFIG_FORBIDDEN_KEYS {
        configuration.remove(*key);
    }
    for key in [
        "member_id",
        "organization_id",
        "page_id",
        "account_id",
        "author_type",
    ] {
        configuration.remove(key);
    }
    for key in SECRET_ALIAS_KEYS {
        secrets.remove(*key);
    }
    let credentials = LinkedInOrganicCredentials::from_parts(
        access_token.as_deref().unwrap_or(""),
        refresh_token.as_deref(),
        member_id.as_deref(),
        organization_id.as_deref(),
        author_type.as_deref(),
    )
    .map_err(IntegrationError::Validation)?;
    secrets.insert("access_token".to_string(), json!(credentials.access_token));
    if let Some(token) = credentials.refresh_token.as_ref() {
        secrets.insert("refresh_token".to_string(), json!(token));
    }
    if let Some(member_id) = credentials.member_id.as_ref() {
        configuration.insert("member_id".to_string(), json!(member_id));
        configuration.insert("account_id".to_string(), json!(member_id));
    }
    if let Some(organization_id) = credentials.organization_id.as_ref() {
        configuration.insert("organization_id".to_string(), json!(organization_id));
        configuration.insert("page_id".to_string(), json!(organization_id));
    }
    if let Some(author_type) = credentials.author_type.as_ref() {
        configuration.insert("author_type".to_string(), json!(author_type));
    } else if credentials.organization_id.is_some() && credentials.member_id.is_none() {
        configuration.insert("author_type".to_string(), json!("organization"));
    } else if credentials.member_id.is_some() {
        configuration.insert("author_type".to_string(), json!("member"));
    }
    Ok(())
}

/// Rotates a LinkedIn Organic credential; a new access token is required, while
/// an omitted refresh token is preserved from the existing envelope.
pub fn merge_rotation(
    provider_slug: &str,
    secrets: &mut Value,
    existing: &Value,
) -> Result<(), IntegrationError> {
    if !provider_slug.eq_ignore_ascii_case(PROVIDER_SLUG) {
        return Ok(());
    }
    let mut object = secrets
        .as_object()
        .cloned()
        .ok_or_else(|| IntegrationError::Validation("secrets must be a JSON object".to_string()))?;
    let existing_object = existing.as_object();
    if !object.contains_key("access_token")
        && !object.contains_key("oauth_token")
        && !object.contains_key("token")
    {
        if let Some(token) = existing_object.and_then(|value| {
            first_text(value, &["access_token", "oauth_token", "token"])
        }) {
            object.insert("access_token".to_string(), json!(token));
        }
    }
    if !object.contains_key("refresh_token") {
        if let Some(token) =
            existing_object.and_then(|value| first_text(value, &["refresh_token"]))
        {
            object.insert("refresh_token".to_string(), json!(token));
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
) -> Result<LinkedInOrganicCredentials, IntegrationError> {
    LinkedInOrganicCredentials::from_stored(envelope, configuration).map_err(|_| {
        IntegrationError::Validation("LinkedIn Organic stored access token is invalid".to_string())
    })
}

pub fn auth_mode_for_envelope(envelope: &Value) -> Option<&'static str> {
    let object = envelope.as_object()?;
    first_text(object, &["access_token", "oauth_token", "token"])
        .map(|_| "oauth2")
}

pub fn map_verify_error(error: String) -> IntegrationError {
    if error.starts_with("provider_request_failed:") || error.starts_with("invalid_response:") {
        IntegrationError::Validation(
            "LinkedIn rejected the stored OAuth access token".to_string(),
        )
    } else {
        IntegrationError::ProviderUnavailable
    }
}

pub async fn verify_with_client(
    client: &LinkedInClient,
    credentials: &LinkedInOrganicCredentials,
) -> Result<(), IntegrationError> {
    credentials.validate().map_err(IntegrationError::Validation)?;
    client
        .userinfo(&credentials.access_token)
        .await
        .map(|_| ())
        .map_err(map_verify_error)
}

pub async fn verify_connection(
    envelope: &Value,
    configuration: &Value,
) -> Result<(), IntegrationError> {
    let credentials = credentials_from_envelope(envelope, configuration)?;
    let client = LinkedInClient::new(Arc::new(RestLinkedInTransport));
    verify_with_client(&client, &credentials).await
}
