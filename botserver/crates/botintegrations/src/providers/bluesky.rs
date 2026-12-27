//! Bluesky AT Protocol adapter (#950, extended by #4581).
//!
//! One implementation backs both the integration action plane and the shared
//! #4577 publishing contract: handle + app-password session creation, rich
//! text facets/links, image blob upload and the documented video upload +
//! processing-status polling flow. Credentials always come from the Vault
//! envelope and never appear in logs, errors or outcome payloads.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::providers::rest_client;
use crate::providers::{ActionOutcome, LlmSafeAction, LlmSafeParam, ProviderAdapter};
use crate::publishing::PublishError;

pub mod action;
pub mod client;
pub mod connection;
pub mod limits;
pub mod publish;
pub mod video;

#[cfg(test)]
mod tests;

pub use client::{
    AtpRequest, AtpResponse, AtpTransport, BlueskyClient, BlueskySession, CreatedRecord,
    RestAtpTransport, DEFAULT_PDS_ORIGIN, DEFAULT_VIDEO_ORIGIN,
};
pub use video::VideoJob;
pub use connection::BlueskyCredentials;
pub use action::request_from_action_params;
pub use publish::{permalink_for, publish_bluesky_request, BlueskyPublishAdapter};

fn param(name: &str, required: bool) -> LlmSafeParam {
    LlmSafeParam {
        name: name.to_string(),
        kind: "string".to_string(),
        required,
    }
}

pub const BLUESKY_IMPLEMENTED_ACTIONS: &[&str] = &[
    "bluesky.posts.list",
    "bluesky.posts.search",
    "bluesky.posts.create",
];

/// Bluesky AT Protocol adapter.
pub struct BlueskyAdapter;

impl BlueskyAdapter {
    fn default_client() -> BlueskyClient {
        BlueskyClient::new(Arc::new(RestAtpTransport))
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
            rest_client::invalid(format!("text must be at most {limit} characters"))
        }
        other => other.to_string(),
    }
}

impl ProviderAdapter for BlueskyAdapter {
    fn provider(&self) -> &'static str {
        "bluesky"
    }

    fn implemented_actions(&self) -> &'static [&'static str] {
        BLUESKY_IMPLEMENTED_ACTIONS
    }

    fn safe_action_catalog(&self) -> Vec<LlmSafeAction> {
        vec![
            LlmSafeAction {
                name: "bluesky.posts.list".to_string(),
                summary: "Listed the home timeline.".to_string(),
                params: vec![param("limit", false)],
                risk: "low".to_string(),
                requires_approval: false,
            },
            LlmSafeAction {
                name: "bluesky.posts.search".to_string(),
                summary: "Searched Bluesky posts.".to_string(),
                params: vec![param("query", true)],
                risk: "low".to_string(),
                requires_approval: false,
            },
            LlmSafeAction {
                name: "bluesky.posts.create".to_string(),
                summary: "Published a text, link, image or video post to Bluesky.".to_string(),
                params: vec![
                    param("text", false),
                    param("link", false),
                    param("image_url", false),
                    param("video_url", false),
                    param("alt", false),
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
            let credentials = BlueskyCredentials::from_envelope(credentials).map_err(|_| {
                rest_client::invalid(
                    "credential keys identifier and app_password are required".to_string(),
                )
            })?;
            let client = Self::default_client();
            match action_key {
                "bluesky.posts.list" | "posts.list" => {
                    let limit = rest_client::bounded_limit(params, "limit", 25, 100)?;
                    let session = client.create_session(&credentials).await?;
                    let url = format!(
                        "{DEFAULT_PDS_ORIGIN}/xrpc/app.bsky.feed.getTimeline?limit={limit}"
                    );
                    let (body, status) = client
                        .get_authenticated(&session.access_jwt, url, "Bluesky timeline")
                        .await?;
                    Ok(ActionOutcome {
                        summary: format!("bluesky.posts.list completed (status {status})"),
                        data: body,
                        truncated: false,
                    })
                }
                "bluesky.posts.search" | "posts.search" => {
                    let query = rest_client::required_text(params, "query", 500)?;
                    let session = client.create_session(&credentials).await?;
                    let url = format!(
                        "{DEFAULT_PDS_ORIGIN}/xrpc/app.bsky.feed.searchPosts?q={}",
                        urlencoding::encode(&query)
                    );
                    let (body, status) = client
                        .get_authenticated(&session.access_jwt, url, "Bluesky search")
                        .await?;
                    Ok(ActionOutcome {
                        summary: format!("bluesky.posts.search completed (status {status})"),
                        data: body,
                        truncated: false,
                    })
                }
                "bluesky.posts.create" | "posts.create" => {
                    let request =
                        request_from_action_params(params).map_err(publish_error_to_action)?;
                    let outcome = publish_bluesky_request(&client, &credentials, &request)
                        .await
                        .map_err(publish_error_to_action)?;
                    let data = json!({
                        "uri": outcome.remote_id,
                        "permalink": outcome.permalink,
                    });
                    Ok(ActionOutcome {
                        summary: format!("bluesky.posts.create completed: {}", outcome.remote_id),
                        data,
                        truncated: false,
                    })
                }
                _ => Err(crate::providers::ERR_ACTION_NOT_AVAILABLE.to_string()),
            }
        })
    }
}
