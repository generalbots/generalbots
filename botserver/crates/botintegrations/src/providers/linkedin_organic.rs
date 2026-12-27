//! LinkedIn Organic member/page publishing adapter (#4578).
//!
//! This is separate from the ads-only `linkedin_ads` provider: it publishes
//! organic text, image and video posts to LinkedIn members
//! (`urn:li:person:...`) or organizations (`urn:li:organization:...`) using
//! the versioned `/rest/posts` and `initializeUpload` APIs. OAuth tokens live
//! only in the Vault envelope; member/page ids are non-secret selectors.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::providers::{rest_client, ActionOutcome, LlmSafeAction, LlmSafeParam, ProviderAdapter};
use crate::publishing::PublishError;

pub mod action;
pub mod authors;
pub mod client;
pub mod connection;
pub mod limits;
pub mod publish;
pub mod transport;

#[cfg(test)]
mod tests;

pub use action::request_from_action_params;
pub use authors::{
    parse_kind, AuthorKind, LinkedInAuthor, PERSON_URN_PREFIX, ORGANIZATION_URN_PREFIX,
};
pub use client::{
    ImageUpload, LinkedInClient, LinkedInRequest, LinkedInResponse, LinkedInTransport,
    RestLinkedInTransport, VideoUpload, VideoUploadInstruction, DEFAULT_ORIGIN, LINKEDIN_VERSION,
    RESTLI_PROTOCOL_VERSION,
};
pub use connection::{
    auth_mode_for_envelope, credentials_from_envelope, merge_rotation, normalize_request_secrets,
    verify_connection, verify_with_client, LinkedInOrganicCredentials, PROVIDER_SLUG,
};
pub use publish::{permalink_for, publish_linkedin_request, LinkedInOrganicPublishAdapter};

pub const LINKEDIN_ORGANIC_IMPLEMENTED_ACTIONS: &[&str] = &[
    "linkedin_organic.authors.list",
    "linkedin_organic.posts.create",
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
            rest_client::invalid(format!("commentary must be at most {limit} characters"))
        }
        PublishError::UnsupportedMedia { media_kind, .. } => {
            rest_client::invalid(format!("linkedin_organic does not support {media_kind:?} media"))
        }
        other => other.to_string(),
    }
}

fn client_error_to_action(error: String) -> String {
    if error.starts_with("invalid_request:") {
        return error;
    }
    if error.starts_with("provider_rate_limited:") {
        return "linkedin_organic rate limited; retry later".to_string();
    }
    if error.starts_with("invalid_response:")
        || error.starts_with("provider_request_failed:")
        || error.starts_with("provider_unreachable")
        || error.starts_with("response_too_large")
    {
        return "linkedin_organic provider request failed".to_string();
    }
    "linkedin_organic provider request failed".to_string()
}

pub struct LinkedInOrganicAdapter;

impl LinkedInOrganicAdapter {
    fn default_client() -> LinkedInClient {
        LinkedInClient::new(Arc::new(RestLinkedInTransport))
    }
}

impl ProviderAdapter for LinkedInOrganicAdapter {
    fn provider(&self) -> &'static str {
        "linkedin_organic"
    }

    fn implemented_actions(&self) -> &'static [&'static str] {
        LINKEDIN_ORGANIC_IMPLEMENTED_ACTIONS
    }

    fn safe_action_catalog(&self) -> Vec<LlmSafeAction> {
        vec![
            LlmSafeAction {
                name: "linkedin_organic.authors.list".to_string(),
                summary: "Listed LinkedIn member and organization authors the connection can publish as."
                    .to_string(),
                params: vec![param("limit", "integer", false)],
                risk: "low".to_string(),
                requires_approval: false,
            },
            LlmSafeAction {
                name: "linkedin_organic.posts.create".to_string(),
                summary: "Published a text, image or video post to LinkedIn as a member or organization."
                    .to_string(),
                params: vec![
                    param("text", "string", false),
                    param("link", "string", false),
                    param("image_url", "string", false),
                    param("video_url", "string", false),
                    param("author", "string", false),
                    param("member_id", "string", false),
                    param("organization_id", "string", false),
                    param("alt", "string", false),
                    param("visibility", "string", false),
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
            let credentials = LinkedInOrganicCredentials::from_envelope(credentials).map_err(|_| {
                rest_client::invalid("linkedin_organic access_token is required".to_string())
            })?;
            let client = Self::default_client();
            match action_key {
                "linkedin_organic.authors.list" | "authors.list" => {
                    let limit = rest_client::bounded_limit(params, "limit", 25, 100)?;
                    let mut authors = client
                        .list_authors(&credentials.access_token)
                        .await
                        .map_err(client_error_to_action)?;
                    let truncated = authors.len() > limit;
                    if truncated {
                        authors.truncate(limit);
                    }
                    let count = authors.len();
                    let data = json!({ "authors": authors, "count": count });
                    Ok(ActionOutcome {
                        summary: format!("linkedin_organic.authors.list completed: {count} author(s)"),
                        data,
                        truncated,
                    })
                }
                "linkedin_organic.posts.create" | "posts.create" => {
                    let request =
                        request_from_action_params(params).map_err(publish_error_to_action)?;
                    let outcome = publish_linkedin_request(&client, &credentials, &request)
                        .await
                        .map_err(publish_error_to_action)?;
                    let data = json!({
                        "id": outcome.remote_id,
                        "permalink": outcome.permalink,
                    });
                    Ok(ActionOutcome {
                        summary: format!(
                            "linkedin_organic.posts.create completed: {}",
                            outcome.remote_id
                        ),
                        data,
                        truncated: false,
                    })
                }
                _ => Err(crate::providers::ERR_ACTION_NOT_AVAILABLE.to_string()),
            }
        })
    }
}
