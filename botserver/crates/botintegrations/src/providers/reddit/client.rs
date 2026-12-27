//! Reddit REST client core for discovery and reads (#4588).
//!
//! Network I/O goes through `botchannels::reddit::RedditTransport` so offline
//! tests drive the complete OAuth/discovery/submit/upload flow with a fake
//! transport. Responses are size-capped and provider details never reach
//! callers; every request sends the connection's descriptive User-Agent.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use botchannels::reddit::{RedditRequest, RedditResponse, RedditTransport, JSON_RESPONSE_CAP};
use serde_json::Value;

use super::connection::RedditCredentials;
use super::limits::{normalize_subreddit_name, resolve_user_agent};

pub const DEFAULT_API_ORIGIN: &str = "https://oauth.reddit.com";
pub const DEFAULT_WWW_ORIGIN: &str = "https://www.reddit.com";
pub const JSON_CAP: usize = JSON_RESPONSE_CAP;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedditUser {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedditSubreddit {
    pub id: String,
    pub name: String,
    pub title: String,
    pub subreddit_type: String,
    pub subscribers: u64,
    pub public_description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedditSubredditAbout {
    pub name: String,
    pub display_name: String,
    pub title: String,
    pub subreddit_type: String,
    pub submission_type: Option<String>,
    pub allow_images: Option<bool>,
    pub allow_videos: Option<bool>,
    pub over18: bool,
    pub user_is_banned: Option<bool>,
    pub user_is_muted: Option<bool>,
    pub subscribers: u64,
    pub public_description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedditOAuthTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_in: Option<i64>,
    pub scope: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedditSubmitResult {
    pub id: String,
    pub name: String,
    pub url: String,
    pub permalink: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedditMediaAsset {
    pub action_url: String,
    pub fields: Vec<(String, String)>,
    pub public_url: Option<String>,
}

#[derive(Clone)]
pub struct RedditClient {
    pub(super) transport: Arc<dyn RedditTransport>,
    api_origin: String,
    pub(super) www_origin: String,
}

pub(super) fn first_text(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    })
}

pub(super) fn encode_form(pairs: &[(String, String)]) -> Vec<u8> {
    let encoded: Vec<String> = pairs
        .iter()
        .map(|(key, value)| {
            format!(
                "{}={}",
                urlencoding::encode(key),
                urlencoding::encode(value)
            )
        })
        .collect();
    encoded.join("&").into_bytes()
}

pub(super) fn auth_headers(token: &str, user_agent: &str) -> Vec<(&'static str, String)> {
    vec![
        ("authorization", format!("Bearer {token}")),
        ("accept", "application/json".to_string()),
        ("user-agent", user_agent.to_string()),
    ]
}

fn header_number(response: &RedditResponse, name: &str) -> Option<u64> {
    response
        .header(name)
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| value.ceil() as u64)
}

pub(super) fn status_error(response: &RedditResponse, what: &str) -> Option<String> {
    let status = response.status;
    if (200..300).contains(&status) {
        return None;
    }
    log::warn!("{what} failed with status {status}");
    let detail = response.text_lossy().to_ascii_lowercase();
    if status == 429 {
        let seconds = header_number(response, "retry-after")
            .or_else(|| header_number(response, "x-ratelimit-reset"))
            .unwrap_or(0);
        return Some(format!("rate_limited:{seconds}"));
    }
    if detail.contains("ratelimit") || detail.contains("too many requests") {
        return Some("rate_limited:0".to_string());
    }
    match status {
        400 => Some("invalid_request: reddit rejected the request".to_string()),
        401 => Some("authentication_failed: reddit credentials were rejected".to_string()),
        403 => Some("permission_denied: reddit denied permission for this action".to_string()),
        404 => Some("not_found: reddit resource was not found".to_string()),
        500..=599 => Some("provider_request_failed: reddit provider is unavailable".to_string()),
        _ => Some("provider_request_failed: reddit request failed".to_string()),
    }
}

pub(super) fn parse_json(response: &RedditResponse, what: &str) -> Result<Value, String> {
    if response.body.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&response.body).map_err(|error| {
        log::warn!("{what} returned malformed JSON: {error}");
        "invalid_response: reddit returned malformed JSON".to_string()
    })
}

impl RedditClient {
    pub fn new(transport: Arc<dyn RedditTransport>) -> Self {
        Self {
            transport,
            api_origin: DEFAULT_API_ORIGIN.to_string(),
            www_origin: DEFAULT_WWW_ORIGIN.to_string(),
        }
    }

    pub fn with_origins(mut self, api_origin: &str, www_origin: &str) -> Self {
        self.api_origin = api_origin.trim_end_matches('/').to_string();
        self.www_origin = www_origin.trim_end_matches('/').to_string();
        self
    }

    pub(super) fn send<'a>(
        &'a self,
        method: reqwest::Method,
        url: String,
        headers: Vec<(&'static str, String)>,
        body: Option<Vec<u8>>,
        response_cap: usize,
    ) -> Pin<Box<dyn Future<Output = Result<RedditResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            self.transport
                .send(RedditRequest {
                    method,
                    url,
                    headers,
                    body,
                    multipart_fields: Vec::new(),
                    multipart_file: None,
                    response_cap,
                })
                .await
                .map_err(|error| {
                    if error.starts_with("invalid_response:") || error.starts_with("invalid_request:") {
                        error
                    } else {
                        "provider_request_failed: reddit request failed".to_string()
                    }
                })
        })
    }

    pub(super) async fn api_get(
        &self,
        path: &str,
        credentials: &RedditCredentials,
        what: &str,
    ) -> Result<Value, String> {
        let user_agent = resolve_user_agent(Some(&credentials.user_agent))
            .map_err(|detail| format!("invalid_request: {detail}"))?;
        let response = self
            .send(
                reqwest::Method::GET,
                format!("{}{}", self.api_origin, path),
                auth_headers(&credentials.access_token, &user_agent),
                None,
                JSON_CAP,
            )
            .await?;
        if let Some(error) = status_error(&response, what) {
            return Err(error);
        }
        parse_json(&response, what)
    }

    pub(super) async fn api_post_form(
        &self,
        path: &str,
        credentials: &RedditCredentials,
        form: &[(String, String)],
        what: &str,
    ) -> Result<Value, String> {
        let user_agent = resolve_user_agent(Some(&credentials.user_agent))
            .map_err(|detail| format!("invalid_request: {detail}"))?;
        let mut headers = auth_headers(&credentials.access_token, &user_agent);
        headers.push(("content-type", "application/x-www-form-urlencoded".to_string()));
        let response = self
            .send(
                reqwest::Method::POST,
                format!("{}{}", self.api_origin, path),
                headers,
                Some(encode_form(form)),
                JSON_CAP,
            )
            .await?;
        if let Some(error) = status_error(&response, what) {
            return Err(error);
        }
        parse_json(&response, what)
    }

    pub async fn get_json_path(
        &self,
        credentials: &RedditCredentials,
        path: &str,
        what: &str,
    ) -> Result<Value, String> {
        self.api_get(path, credentials, what).await
    }

    pub async fn get_me(&self, credentials: &RedditCredentials) -> Result<RedditUser, String> {
        let body = self.api_get("/api/v1/me", credentials, "Reddit identity").await?;
        let id = first_text(&body, &["id"])
            .ok_or_else(|| "invalid_response: reddit identity is missing id".to_string())?;
        let name = first_text(&body, &["name"])
            .ok_or_else(|| "invalid_response: reddit identity is missing name".to_string())?;
        Ok(RedditUser { id, name })
    }

    pub async fn list_subscribed_subreddits(
        &self,
        credentials: &RedditCredentials,
        limit: usize,
    ) -> Result<Vec<RedditSubreddit>, String> {
        let bounded = limit.clamp(1, 100);
        let body = self
            .api_get(
                &format!("/subreddits/mine/subscriber?limit={bounded}&raw_json=1"),
                credentials,
                "Reddit subreddit discovery",
            )
            .await?;
        let children = body
            .pointer("/data/children")
            .and_then(Value::as_array)
            .ok_or_else(|| "invalid_response: reddit subreddit listing is missing data".to_string())?;
        let mut items = Vec::new();
        for child in children {
            let Some(data) = child.get("data") else {
                continue;
            };
            let Some(display_name) = first_text(data, &["display_name"]) else {
                continue;
            };
            if normalize_subreddit_name(&display_name).is_err() {
                continue;
            }
            let id = first_text(data, &["name"]).unwrap_or_else(|| display_name.clone());
            items.push(RedditSubreddit {
                id,
                name: display_name,
                title: first_text(data, &["title"]).unwrap_or_default(),
                subreddit_type: first_text(data, &["subreddit_type"]).unwrap_or_default(),
                subscribers: data.get("subscribers").and_then(Value::as_u64).unwrap_or(0),
                public_description: first_text(data, &["public_description"]),
            });
        }
        items.sort_by(|left, right| {
            left.name
                .to_ascii_lowercase()
                .cmp(&right.name.to_ascii_lowercase())
                .then_with(|| left.name.cmp(&right.name))
        });
        Ok(items)
    }

    pub async fn get_subreddit_about(
        &self,
        credentials: &RedditCredentials,
        subreddit: &str,
    ) -> Result<RedditSubredditAbout, String> {
        let name = normalize_subreddit_name(subreddit)
            .map_err(|detail| format!("invalid_request: {detail}"))?;
        let body = self
            .api_get(
                &format!("/r/{}/about?raw_json=1", urlencoding::encode(&name)),
                credentials,
                "Reddit subreddit about",
            )
            .await?;
        let data = body
            .get("data")
            .ok_or_else(|| "invalid_response: reddit subreddit about is missing data".to_string())?;
        let display_name = first_text(data, &["display_name"]).unwrap_or(name);
        Ok(RedditSubredditAbout {
            name: first_text(data, &["name"]).unwrap_or_else(|| display_name.to_lowercase()),
            display_name,
            title: first_text(data, &["title"]).unwrap_or_default(),
            subreddit_type: first_text(data, &["subreddit_type"]).unwrap_or_default(),
            submission_type: first_text(data, &["submission_type"]),
            allow_images: data.get("allow_images").and_then(Value::as_bool),
            allow_videos: data.get("allow_videos").and_then(Value::as_bool),
            over18: data.get("over18").and_then(Value::as_bool).unwrap_or(false),
            user_is_banned: data.get("user_is_banned").and_then(Value::as_bool),
            user_is_muted: data.get("user_is_muted").and_then(Value::as_bool),
            subscribers: data.get("subscribers").and_then(Value::as_u64).unwrap_or(0),
            public_description: first_text(data, &["public_description"]),
        })
    }
}
