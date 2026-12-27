pub(crate) use crate::error::IntegrationError;
pub(crate) use crate::repository;
pub(crate) use crate::scope::{resolve_scope, ConnectionScope};
pub(crate) use crate::state::IntegrationState;
pub(crate) use axum::extract::{Path, Query, State};
pub(crate) use axum::http::{header, StatusCode};
pub(crate) use axum::response::{IntoResponse, Redirect, Response};
pub(crate) use axum::Json;
pub(crate) use base64::Engine as _;
pub(crate) use botsecurity_auth::auth_api::types::AuthenticatedUser;
pub(crate) use botsecurity_core::response_error::ResponseError;
pub(crate) use diesel::prelude::*;
pub(crate) use hmac::{Hmac, Mac};
pub(crate) use serde::Deserialize;
pub(crate) use serde_json::{json, Value};
pub(crate) use sha2::Sha256;
pub(crate) use std::sync::Arc;
pub(crate) use uuid::Uuid;

const STATE_MAX_AGE_SECS: i64 = 600;

/// Default catalog path when no usable `return_to` was supplied.
pub(crate) const DEFAULT_RETURN_TO: &str = "/integrations";

/// A post-OAuth return target must stay on this origin. Accept a single
/// leading `/` followed by ordinary path text; refuse protocol-relative
/// (`//host`), backslash (`/\host` — browsers normalize it to `//host`) and
/// control characters, so a crafted start link cannot turn the trusted
/// callback into an open redirect (#3628).
pub(crate) fn safe_return_to(value: Option<&str>) -> String {
    let Some(raw) = value else {
        return DEFAULT_RETURN_TO.to_string();
    };
    let candidate = raw.trim();
    let mut chars = candidate.chars();
    let single_leading_slash = chars.next() == Some('/');
    let hostile_second_char = matches!(chars.next(), Some('/') | Some('\\'));
    let has_control = candidate.chars().any(char::is_control);
    if !single_leading_slash || hostile_second_char || has_control {
        return DEFAULT_RETURN_TO.to_string();
    }
    candidate.to_string()
}

pub(crate) struct OAuthProviderConfig {
    pub(crate) authorize_url: &'static str,
    pub(crate) token_url: &'static str,
    pub(crate) scopes: &'static str,
    pub(crate) basic_client_auth: bool,
}

#[derive(Deserialize)]
pub struct StartQuery {
    return_to: Option<String>,
}

#[derive(Deserialize)]
pub struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// Resolves a provider's OAuth client, preferring the tenant/user-configured
/// Vault entry and falling back to the managed public desktop client.
///
/// Managed ids are public, not secrets: they are injected at build/release
/// time (or supplied at runtime) through `botlib::managed_oauth`. Self-hosters
/// that registered their own app keep working because the Vault lookup wins.
pub(crate) async fn load_client_or_managed(
    state: &IntegrationState,
    scope: &ConnectionScope,
    provider: &str,
) -> Result<(Value, String), IntegrationError> {
    match state
        .vault
        .load_oauth_client(scope.org_id, scope.branch_id, scope.bot_id, provider)
        .await
    {
        Ok(client) => Ok(client),
        Err(_) => {
            let client_id =
                botlib::managed_oauth::client_id_for(provider).ok_or(IntegrationError::NotFound)?;
            Ok((
                json!({ "client_id": client_id }),
                format!("managed public client ({provider})"),
            ))
        }
    }
}

mod banking_callback;
mod build_authorize_url;
mod callback;
mod provider_config;
mod sendpulse_connect;
mod threads_callback;

pub use build_authorize_url::*;
pub use callback::*;
pub(crate) use provider_config::*;
