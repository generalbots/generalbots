//! Mastodon publishing destination and integration action adapter (#4587).
//!
//! Connects one Mastodon instance per connection using an HTTPS base URL and
//! a Vault-stored access token, verifies the authenticated account, and
//! publishes text/image/video statuses with visibility, spoiler text and
//! asynchronous media processing through the shared #4577 contract.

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
pub mod errors;
pub mod limits;
pub mod media;
pub mod publish;
pub mod transport;

#[cfg(test)]
mod tests;

pub use client::{
    MastodonClient, MastodonRequest, MastodonResponse, MastodonTransport, RestMastodonTransport,
};
pub use connection::{
    credentials_from_envelope, credentials_from_stored, fetch_account, merge_rotation,
    normalize_request_secrets, verify_connection, MastodonAccount, MastodonCredentials,
};
pub use publish::{publish_mastodon_request, upload_mastodon_media, MastodonPublishAdapter};

fn param(name: &str, required: bool) -> LlmSafeParam {
    LlmSafeParam {
        name: name.to_string(),
        kind: "string".to_string(),
        required,
    }
}

pub const MASTODON_IMPLEMENTED_ACTIONS: &[&str] = &[
    "mastodon.posts.list",
    "mastodon.posts.search",
    "mastodon.posts.get",
    "mastodon.posts.create",
    "mastodon.posts.delete",
    "mastodon.media.upload",
    "mastodon.media.get",
];

/// Mastodon instance adapter.
pub struct MastodonAdapter;

impl MastodonAdapter {
    fn client_for(credentials: &MastodonCredentials) -> Result<MastodonClient, String> {
        MastodonClient::new(Arc::new(RestMastodonTransport), &credentials.base_url)
    }
}

fn publish_error_to_action(error: PublishError) -> String {
    match error {
        PublishError::InvalidRequest(detail) => rest_client::invalid(detail),
        PublishError::AssetTooLarge { limit } => {
            rest_client::invalid(format!("asset exceeds the {limit} byte limit"))
        }
        PublishError::MissingAsset => {
            rest_client::invalid("asset_url or asset_bytes is required".to_string())
        }
        PublishError::CaptionTooLong { limit } => {
            rest_client::invalid(format!("text must be at most {limit} characters"))
        }
        other => other.to_string(),
    }
}

impl ProviderAdapter for MastodonAdapter {
    fn provider(&self) -> &'static str {
        "mastodon"
    }

    fn implemented_actions(&self) -> &'static [&'static str] {
        MASTODON_IMPLEMENTED_ACTIONS
    }

    fn safe_action_catalog(&self) -> Vec<LlmSafeAction> {
        vec![
            LlmSafeAction {
                name: "mastodon.posts.list".to_string(),
                summary: "Listed the Mastodon home timeline.".to_string(),
                params: vec![param("limit", false)],
                risk: "low".to_string(),
                requires_approval: false,
            },
            LlmSafeAction {
                name: "mastodon.posts.search".to_string(),
                summary: "Searched Mastodon content.".to_string(),
                params: vec![param("query", true)],
                risk: "low".to_string(),
                requires_approval: false,
            },
            LlmSafeAction {
                name: "mastodon.posts.get".to_string(),
                summary: "Read one Mastodon status.".to_string(),
                params: vec![param("resource_id", true)],
                risk: "low".to_string(),
                requires_approval: false,
            },
            LlmSafeAction {
                name: "mastodon.posts.create".to_string(),
                summary: "Published a text, link, image or video status to Mastodon."
                    .to_string(),
                params: vec![
                    param("text", false),
                    param("link", false),
                    param("image_url", false),
                    param("video_url", false),
                    param("alt", false),
                    param("visibility", false),
                    param("spoiler_text", false),
                    param("sensitive", false),
                    param("language", false),
                ],
                risk: "high".to_string(),
                requires_approval: true,
            },
            LlmSafeAction {
                name: "mastodon.posts.delete".to_string(),
                summary: "Deleted a Mastodon status.".to_string(),
                params: vec![param("resource_id", true)],
                risk: "high".to_string(),
                requires_approval: true,
            },
            LlmSafeAction {
                name: "mastodon.media.upload".to_string(),
                summary: "Uploaded an image or video attachment to Mastodon.".to_string(),
                params: vec![
                    param("image_url", false),
                    param("video_url", false),
                    param("asset_url", false),
                    param("alt", false),
                    param("filename", false),
                ],
                risk: "medium".to_string(),
                requires_approval: true,
            },
            LlmSafeAction {
                name: "mastodon.media.get".to_string(),
                summary: "Read a Mastodon media attachment processing state.".to_string(),
                params: vec![param("resource_id", true)],
                risk: "low".to_string(),
                requires_approval: false,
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
            let credentials = credentials_from_envelope(credentials)
                .map_err(|_| {
                    rest_client::invalid(
                        "credential keys base_url and access_token are required".to_string(),
                    )
                })?;
            let client = Self::client_for(&credentials).map_err(|_| {
                rest_client::invalid(
                    "mastodon base_url must be a public https instance URL".to_string(),
                )
            })?;
            match action_key {
                "mastodon.posts.list" | "posts.list" => {
                    let limit = rest_client::bounded_limit(params, "limit", 20, 40)?;
                    let (body, status) = client
                        .list_timeline(&credentials.access_token, limit)
                        .await
                        .map_err(publish_error_to_action)?;
                    Ok(ActionOutcome {
                        summary: format!("mastodon.posts.list completed (status {status})"),
                        data: body,
                        truncated: false,
                    })
                }
                "mastodon.posts.search" | "posts.search" => {
                    let query = rest_client::required_text(params, "query", 500)?;
                    let (body, status) = client
                        .search(&credentials.access_token, &query, 20)
                        .await
                        .map_err(publish_error_to_action)?;
                    Ok(ActionOutcome {
                        summary: format!("mastodon.posts.search completed (status {status})"),
                        data: body,
                        truncated: false,
                    })
                }
                "mastodon.posts.get" | "posts.get" => {
                    let resource_id =
                        rest_client::required_text(params, "resource_id", 64)?;
                    let (body, status) = client
                        .get_status(&credentials.access_token, &resource_id)
                        .await
                        .map_err(publish_error_to_action)?;
                    Ok(ActionOutcome {
                        summary: format!("mastodon.posts.get completed (status {status})"),
                        data: body,
                        truncated: false,
                    })
                }
                "mastodon.posts.create" | "posts.create" => {
                    let request = action::request_from_action_params(params)
                        .map_err(publish_error_to_action)?;
                    let outcome =
                        publish_mastodon_request(&client, &credentials, &request)
                            .await
                            .map_err(publish_error_to_action)?;
                    let data = json!({
                        "id": outcome.remote_id,
                        "permalink": outcome.permalink,
                    });
                    Ok(ActionOutcome {
                        summary: format!(
                            "mastodon.posts.create completed: {}",
                            outcome.remote_id
                        ),
                        data,
                        truncated: false,
                    })
                }
                "mastodon.posts.delete" | "posts.delete" => {
                    let resource_id =
                        rest_client::required_text(params, "resource_id", 64)?;
                    let body = client
                        .delete_status(&credentials.access_token, &resource_id)
                        .await
                        .map_err(publish_error_to_action)?;
                    Ok(ActionOutcome {
                        summary: format!("mastodon.posts.delete completed: {resource_id}"),
                        data: body,
                        truncated: false,
                    })
                }
                "mastodon.media.upload" | "media.upload" => {
                    let request = action::media_request_from_action_params(params)
                        .map_err(publish_error_to_action)?;
                    let media_id =
                        upload_mastodon_media(&client, &credentials, &request)
                            .await
                            .map_err(publish_error_to_action)?;
                    Ok(ActionOutcome {
                        summary: format!("mastodon.media.upload completed: {media_id}"),
                        data: json!({ "media_id": media_id, "ready": true }),
                        truncated: false,
                    })
                }
                "mastodon.media.get" | "media.get" => {
                    let resource_id =
                        rest_client::required_text(params, "resource_id", 64)?;
                    let (body, status) = client
                        .get_media(&credentials.access_token, &resource_id)
                        .await
                        .map_err(publish_error_to_action)?;
                    Ok(ActionOutcome {
                        summary: format!("mastodon.media.get completed (status {status})"),
                        data: body,
                        truncated: false,
                    })
                }
                _ => Err(crate::providers::ERR_ACTION_NOT_AVAILABLE.to_string()),
            }
        })
    }
}
