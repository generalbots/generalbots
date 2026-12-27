//! Reddit OAuth publishing connector and integration adapter (#4588).
//!
//! One provider backs Integrations OAuth/Vault connection setup, subreddit
//! discovery and selection, the integration action plane and the shared #4577
//! publishing contract. Text/self, link and native image posts use documented
//! Reddit OAuth endpoints; video uploads are explicitly unsupported because
//! Reddit publishes no official public video-upload API.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use botchannels::reddit::{ReqwestRedditTransport, RedditTransport, DEFAULT_USER_AGENT};
use serde_json::{json, Value};

use crate::providers::{rest_client, ActionOutcome, LlmSafeAction, LlmSafeParam, ProviderAdapter};
use crate::publishing::PublishError;

pub mod action;
pub mod client;
pub mod connection;
pub mod limits;
mod media;
mod prepare;
pub mod oauth;
pub mod publish;
mod submit;

#[cfg(test)]
mod tests;

pub use action::request_from_action_params;
pub use client::{
    RedditClient, RedditMediaAsset, RedditOAuthTokens, RedditSubreddit, RedditSubredditAbout,
    RedditSubmitResult, RedditUser, DEFAULT_API_ORIGIN, DEFAULT_WWW_ORIGIN,
};
pub use connection::{
    credentials_from_envelope, merge_rotation, normalize_request_secrets, selected_configuration,
    verify_connection, verify_with_client, RedditCredentials,
};
pub use limits::{
    ensure_media_supported, image_mime, normalize_subreddit_name, reddit_capability,
    resolve_user_agent, validate_image_size, validate_image_type, validate_link,
    validate_selftext, validate_title, validate_user_agent, DEFAULT_USER_AGENT as REDDIT_DEFAULT_USER_AGENT,
    IMAGE_MIME_TYPES, MAX_BODY_CHARS, MAX_IMAGE_BYTES, MAX_TITLE_CHARS, PROVIDER_ID,
    REDDIT_SCOPES, VIDEO_UNSUPPORTED_MESSAGE,
};
pub use oauth::{
    authorization_url, authorize_url, credentials_from_tokens, exchange_code, expires_at,
    provider_config as oauth_provider_config, refresh_tokens, token_envelope, AUTHORIZE_URL,
    TOKEN_URL,
};
pub use publish::{
    publish_reddit_detailed, publish_reddit_request, RedditPublishAdapter, RedditPublishOutcome,
};

pub const REDDIT_IMPLEMENTED_ACTIONS: &[&str] = &[
    "reddit.posts.list",
    "reddit.posts.search",
    "reddit.posts.create",
];

fn param(name: &str, kind: &str, required: bool) -> LlmSafeParam {
    LlmSafeParam {
        name: name.to_string(),
        kind: kind.to_string(),
        required,
    }
}

fn publish_error_to_action(error: PublishError) -> String {
    match error {
        PublishError::InvalidRequest(detail) => rest_client::invalid(detail),
        PublishError::AssetTooLarge { limit } => {
            rest_client::invalid(format!("asset exceeds the {limit} byte limit"))
        }
        PublishError::MissingAsset => {
            rest_client::invalid("asset_bytes or asset_url is required".to_string())
        }
        PublishError::CaptionTooLong { limit } => {
            rest_client::invalid(format!("title must be at most {limit} characters"))
        }
        PublishError::UnsupportedMedia { .. } => {
            rest_client::invalid(VIDEO_UNSUPPORTED_MESSAGE.to_string())
        }
        other => other.to_string(),
    }
}

fn action_client_error(error: String) -> String {
    if error.starts_with("invalid_request:") || error.starts_with("invalid_response:") {
        return error;
    }
    if error.starts_with("rate_limited:") {
        return "reddit rate limited; retry later".to_string();
    }
    if error.starts_with("authentication_failed:") {
        return "reddit credentials were rejected; reconnect Reddit in Integrations".to_string();
    }
    if error.starts_with("permission_denied:") {
        return "reddit permission denied for this action".to_string();
    }
    if error.starts_with("not_found:") {
        return "reddit resource was not found".to_string();
    }
    "reddit provider request failed".to_string()
}

/// Reddit integration adapter. Credentials arrive from the Vault envelope;
/// the descriptive User-Agent defaults when the connection does not override
/// it.
pub struct RedditAdapter;

impl RedditAdapter {
    fn client() -> RedditClient {
        RedditClient::new(Arc::new(ReqwestRedditTransport::new()))
    }
}

impl ProviderAdapter for RedditAdapter {
    fn provider(&self) -> &'static str {
        PROVIDER_ID
    }

    fn implemented_actions(&self) -> &'static [&'static str] {
        REDDIT_IMPLEMENTED_ACTIONS
    }

    fn safe_action_catalog(&self) -> Vec<LlmSafeAction> {
        vec![
            LlmSafeAction {
                name: "reddit.posts.list".to_string(),
                summary: "Listed newest Reddit posts.".to_string(),
                params: vec![param("limit", "integer", false)],
                risk: "low".to_string(),
                requires_approval: false,
            },
            LlmSafeAction {
                name: "reddit.posts.search".to_string(),
                summary: "Searched Reddit posts.".to_string(),
                params: vec![param("query", "string", true), param("limit", "integer", false)],
                risk: "low".to_string(),
                requires_approval: false,
            },
            LlmSafeAction {
                name: "reddit.posts.create".to_string(),
                summary: "Published a text, link or image post to a subreddit.".to_string(),
                params: vec![
                    param("subreddit", "string", true),
                    param("title", "string", true),
                    param("kind", "string", false),
                    param("content", "string", false),
                    param("url", "string", false),
                    param("image_url", "string", false),
                    param("video_url", "string", false),
                    param("nsfw", "boolean", false),
                    param("spoiler", "boolean", false),
                    param("flair_id", "string", false),
                    param("flair_text", "string", false),
                ],
                risk: "high".to_string(),
                requires_approval: true,
            },
        ]
    }

    fn invoke<'a>(
        &'a self,
        action_key: &'a str,
        credentials: &'a Value,
        params: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<ActionOutcome, String>> + Send + 'a>> {
        Box::pin(async move {
            let credentials = RedditCredentials::from_envelope(credentials).map_err(|_| {
                rest_client::invalid(
                    "credential keys token and subreddit are required".to_string(),
                )
            })?;
            let client = Self::client();
            let action = action_key.strip_prefix("reddit.").unwrap_or(action_key);
            match action {
                "posts.list" => {
                    let limit = rest_client::bounded_limit(params, "limit", 25, 100)?;
                    let body = client
                        .get_json_path(
                            &credentials,
                            &format!("/r/all/new?limit={limit}&raw_json=1"),
                            "Reddit posts list",
                        )
                        .await
                        .map_err(action_client_error)?;
                    Ok(ActionOutcome {
                        summary: "reddit.posts.list completed".to_string(),
                        data: body,
                        truncated: false,
                    })
                }
                "posts.search" => {
                    let query = rest_client::required_text(params, "query", 512)?;
                    let limit = rest_client::bounded_limit(params, "limit", 25, 100)?;
                    let body = client
                        .get_json_path(
                            &credentials,
                            &format!(
                                "/search?q={}&limit={}&raw_json=1",
                                urlencoding::encode(&query),
                                limit
                            ),
                            "Reddit posts search",
                        )
                        .await
                        .map_err(action_client_error)?;
                    Ok(ActionOutcome {
                        summary: "reddit.posts.search completed".to_string(),
                        data: body,
                        truncated: false,
                    })
                }
                "posts.create" => {
                    let request =
                        request_from_action_params(params).map_err(publish_error_to_action)?;
                    let outcome = publish_reddit_detailed(&client, &credentials, &request)
                        .await
                        .map_err(publish_error_to_action)?;
                    let data = json!({
                        "id": outcome.remote_id,
                        "remote_id": outcome.remote_id,
                        "permalink": outcome.permalink,
                        "url": outcome.url,
                        "subreddit": outcome.subreddit,
                        "media_kind": outcome.kind,
                    });
                    Ok(ActionOutcome {
                        summary: format!("reddit.posts.create completed: {}", outcome.remote_id),
                        data,
                        truncated: false,
                    })
                }
                _ => Err(crate::providers::ERR_ACTION_NOT_AVAILABLE.to_string()),
            }
        })
    }
}

pub fn oauth_transport() -> Arc<dyn RedditTransport> {
    Arc::new(ReqwestRedditTransport::new())
}

pub fn default_user_agent() -> &'static str {
    DEFAULT_USER_AGENT
}
