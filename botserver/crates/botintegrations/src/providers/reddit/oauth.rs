//! Reddit OAuth endpoints, token exchange/refresh and Vault envelope (#4588).
//!
//! Reddit requires confidential-client Basic authentication at the token
//! endpoint plus a descriptive User-Agent on every request. These helpers are
//! shared by the Integrations OAuth wiring and offline token tests.

use std::sync::Arc;

use base64::Engine as _;
use botchannels::reddit::{RedditRequest, RedditTransport};
use chrono::{DateTime, Duration, Utc};
use serde_json::{json, Value};

use super::client::{
    encode_form, first_text, parse_json, status_error, RedditClient, RedditOAuthTokens, JSON_CAP,
};
use super::connection::RedditCredentials;
use super::limits::{resolve_user_agent, DEFAULT_USER_AGENT, REDDIT_SCOPES};

pub const AUTHORIZE_URL: &str = "https://www.reddit.com/api/v1/authorize";
pub const TOKEN_URL: &str = "https://www.reddit.com/api/v1/access_token";

/// Mirrors the `oauth::provider_config` tuple for Reddit so consent and the
/// capability matrix scopes never drift apart.
pub fn provider_config() -> (&'static str, &'static str, &'static str, bool) {
    (AUTHORIZE_URL, TOKEN_URL, "identity read submit mysubreddits", true)
}

pub fn authorize_url(
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    scopes: &[&str],
) -> String {
    let scope = scopes.join(" ");
    format!(
        "{AUTHORIZE_URL}?client_id={}&response_type=code&state={}&redirect_uri={}&duration=permanent&scope={}",
        urlencoding::encode(client_id.trim()),
        urlencoding::encode(state),
        urlencoding::encode(redirect_uri),
        urlencoding::encode(&scope)
    )
}

pub fn authorization_url(client_id: &str, redirect_uri: &str, state: &str) -> String {
    authorize_url(client_id, redirect_uri, state, REDDIT_SCOPES)
}

fn basic_header(client_id: &str, client_secret: &str) -> String {
    let raw = format!("{}:{}", client_id.trim(), client_secret.trim());
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(raw)
    )
}

pub fn basic_client_header(client_id: &str, client_secret: &str) -> String {
    basic_header(client_id, client_secret)
}

impl RedditClient {
    async fn oauth_token_form(
        &self,
        client_id: &str,
        client_secret: &str,
        user_agent: &str,
        form: Vec<(String, String)>,
    ) -> Result<RedditOAuthTokens, String> {
        let user_agent = resolve_user_agent(Some(user_agent))
            .map_err(|detail| format!("invalid_request: {detail}"))?;
        let token_url = format!("{}/api/v1/access_token", self.www_origin);
        let response = self
            .transport
            .send(RedditRequest {
                method: reqwest::Method::POST,
                url: token_url,
                headers: vec![
                    (
                        "authorization",
                        basic_header(client_id.trim(), client_secret.trim()),
                    ),
                    ("content-type", "application/x-www-form-urlencoded".to_string()),
                    ("accept", "application/json".to_string()),
                    ("user-agent", user_agent),
                ],
                body: Some(encode_form(&form)),
                multipart_fields: Vec::new(),
                multipart_file: None,
                response_cap: JSON_CAP,
            })
            .await
            .map_err(|error| {
                if error.starts_with("invalid_response:") || error.starts_with("invalid_request:") {
                    error
                } else {
                    "provider_request_failed: reddit token endpoint failed".to_string()
                }
            })?;
        if let Some(error) = status_error(&response, "Reddit token exchange") {
            return Err(error);
        }
        let body = parse_json(&response, "Reddit token exchange")?;
        let access_token = first_text(&body, &["access_token"]).ok_or_else(|| {
            "invalid_response: reddit token response is missing access_token".to_string()
        })?;
        let refresh_token = first_text(&body, &["refresh_token"]);
        let expires_in = body.get("expires_in").and_then(Value::as_i64);
        let scope = first_text(&body, &["scope"]).unwrap_or_default();
        Ok(RedditOAuthTokens {
            access_token,
            refresh_token,
            expires_in,
            scope,
        })
    }

    pub async fn exchange_code(
        &self,
        client_id: &str,
        client_secret: &str,
        code: &str,
        redirect_uri: &str,
        user_agent: &str,
    ) -> Result<RedditOAuthTokens, String> {
        if client_id.trim().is_empty() || client_id.trim().len() > 128 {
            return Err("invalid_request: reddit client_id is required".to_string());
        }
        if client_secret.trim().is_empty() || client_secret.trim().len() > 256 {
            return Err("invalid_request: reddit client_secret is required".to_string());
        }
        self.oauth_token_form(
            client_id,
            client_secret,
            user_agent,
            vec![
                ("grant_type".to_string(), "authorization_code".to_string()),
                ("code".to_string(), code.trim().to_string()),
                ("redirect_uri".to_string(), redirect_uri.trim().to_string()),
            ],
        )
        .await
    }

    pub async fn refresh_token(
        &self,
        client_id: &str,
        client_secret: &str,
        refresh_token: &str,
        user_agent: &str,
    ) -> Result<RedditOAuthTokens, String> {
        if refresh_token.trim().is_empty() {
            return Err("invalid_request: reddit refresh_token is required".to_string());
        }
        self.oauth_token_form(
            client_id,
            client_secret,
            user_agent,
            vec![
                ("grant_type".to_string(), "refresh_token".to_string()),
                ("refresh_token".to_string(), refresh_token.trim().to_string()),
            ],
        )
        .await
    }
}

pub async fn exchange_code(
    transport: Arc<dyn RedditTransport>,
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
) -> Result<RedditOAuthTokens, String> {
    RedditClient::new(transport)
        .exchange_code(
            client_id,
            client_secret,
            code,
            redirect_uri,
            DEFAULT_USER_AGENT,
        )
        .await
}

pub async fn refresh_tokens(
    transport: Arc<dyn RedditTransport>,
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
    user_agent: Option<&str>,
) -> Result<RedditOAuthTokens, String> {
    RedditClient::new(transport)
        .refresh_token(
            client_id,
            client_secret,
            refresh_token,
            user_agent.unwrap_or(DEFAULT_USER_AGENT),
        )
        .await
}

pub fn expires_at(tokens: &RedditOAuthTokens, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    tokens
        .expires_in
        .filter(|seconds| *seconds > 0)
        .and_then(Duration::try_seconds)
        .map(|duration| now + duration)
}

/// Builds the Vault envelope consumed by publishing and token refresh. Only
/// the tokens are persisted; secrets never enter connection configuration.
pub fn token_envelope(tokens: &RedditOAuthTokens) -> Value {
    let mut envelope = json!({ "token": tokens.access_token });
    if let Some(refresh) = tokens.refresh_token.as_ref() {
        envelope["refresh_token"] = json!(refresh);
    }
    envelope
}

pub fn credentials_from_tokens(
    tokens: &RedditOAuthTokens,
    user_agent: Option<&str>,
    subreddit: Option<&str>,
) -> Result<RedditCredentials, String> {
    RedditCredentials::from_parts(
        &tokens.access_token,
        tokens.refresh_token.as_deref(),
        user_agent,
        subreddit,
    )
}
