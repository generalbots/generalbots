//! Reddit destination adapter for the shared publishing contract (#4588).
//!
//! Text (self), link and native image posts use the documented Reddit OAuth
//! endpoints (`/api/submit`; images first lease `/api/media/asset.json`,
//! upload to the returned S3 target and then submit `kind=image`). Video is
//! rejected explicitly because Reddit has no official public API for native
//! video uploads.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use botchannels::reddit::RedditTransport;

use super::client::{RedditClient, DEFAULT_WWW_ORIGIN};
use super::connection::RedditCredentials;
use super::limits::{MAX_IMAGE_BYTES, PROVIDER_ID};
use super::prepare::{prepare_post, validate_subreddit_rules, RedditKind};
use crate::publishing::{
    AdapterOutcome, PublishAdapter, PublishError, PublishRequest,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedditPublishOutcome {
    pub remote_id: String,
    pub permalink: Option<String>,
    pub url: String,
    pub subreddit: String,
    pub kind: &'static str,
}

impl RedditPublishOutcome {
    fn into_adapter_outcome(self) -> AdapterOutcome {
        AdapterOutcome {
            remote_id: self.remote_id,
            permalink: self.permalink,
            async_job_id: None,
        }
    }
}

pub fn map_client_error(error: String) -> PublishError {
    if let Some(detail) = error.strip_prefix("invalid_request:") {
        return PublishError::InvalidRequest(detail.trim().to_string());
    }
    if let Some(detail) = error.strip_prefix("subreddit_rule:") {
        return PublishError::InvalidRequest(detail.trim().to_string());
    }
    if let Some(detail) = error.strip_prefix("asset_too_large:") {
        if let Ok(limit) = detail.trim().parse::<u64>() {
            return PublishError::AssetTooLarge { limit };
        }
        return PublishError::AssetTooLarge {
            limit: MAX_IMAGE_BYTES,
        };
    }
    if error.starts_with("rate_limited:") {
        let seconds = error
            .trim_start_matches("rate_limited:")
            .trim()
            .parse::<u64>()
            .ok()
            .filter(|value| *value > 0);
        let detail = match seconds {
            Some(seconds) => format!("reddit rate limited; retry after {seconds} seconds"),
            None => "reddit rate limited; retry later".to_string(),
        };
        return PublishError::ProviderFailure(detail);
    }
    if error.starts_with("authentication_failed:") {
        return PublishError::ProviderFailure(
            "reddit credentials were rejected; reconnect Reddit in Integrations".to_string(),
        );
    }
    if error.starts_with("permission_denied:") {
        return PublishError::ProviderFailure(
            "reddit permission denied; check subreddit posting permissions and OAuth scopes"
                .to_string(),
        );
    }
    if let Some(detail) = error.strip_prefix("not_found:") {
        return PublishError::ProviderFailure(detail.trim().to_string());
    }
    if error.starts_with("invalid_response:") {
        return PublishError::ProviderFailure(
            "reddit provider returned an invalid response".to_string(),
        );
    }
    PublishError::ProviderFailure("reddit provider request failed".to_string())
}

/// Shared implementation used by the publishing outbox adapter and the
/// `reddit.posts.create` integration action.
pub async fn publish_reddit_detailed(
    client: &RedditClient,
    credentials: &RedditCredentials,
    request: &PublishRequest,
) -> Result<RedditPublishOutcome, PublishError> {
    credentials.validate().map_err(PublishError::InvalidRequest)?;
    let prepared = prepare_post(client, credentials, request).await?;
    let about = client
        .get_subreddit_about(credentials, &prepared.subreddit)
        .await
        .map_err(map_client_error)?;
    validate_subreddit_rules(&about, prepared.kind)?;
    let submitted = match prepared.kind {
        RedditKind::SelfPost => {
            client
                .submit_post(
                    credentials,
                    &prepared.subreddit,
                    &prepared.title,
                    "self",
                    None,
                    Some(&prepared.body),
                    prepared.nsfw,
                    prepared.spoiler,
                    prepared.flair_id.as_deref(),
                    prepared.flair_text.as_deref(),
                )
                .await
                .map_err(map_client_error)?
        }
        RedditKind::Link => {
            let url = prepared.link.as_deref().ok_or_else(|| {
                PublishError::InvalidRequest("reddit link post requires a URL".to_string())
            })?;
            client
                .submit_post(
                    credentials,
                    &prepared.subreddit,
                    &prepared.title,
                    "link",
                    Some(url),
                    None,
                    prepared.nsfw,
                    prepared.spoiler,
                    prepared.flair_id.as_deref(),
                    prepared.flair_text.as_deref(),
                )
                .await
                .map_err(map_client_error)?
        }
        RedditKind::Image => {
            let image = prepared.image.as_ref().ok_or_else(|| {
                PublishError::InvalidRequest("reddit image post is missing its image".to_string())
            })?;
            let asset = client
                .create_media_asset(credentials, &image.filename, image.bytes.len())
                .await
                .map_err(map_client_error)?;
            client
                .upload_media_asset(
                    credentials,
                    &asset,
                    &image.bytes,
                    image.mime,
                    &image.filename,
                )
                .await
                .map_err(map_client_error)?;
            let image_url = asset.public_url.as_deref().ok_or_else(|| {
                PublishError::ProviderFailure(
                    "reddit media asset response did not include a public image URL".to_string(),
                )
            })?;
            if image_url.len() > 2048 || !image_url.starts_with("https://") {
                return Err(PublishError::ProviderFailure(
                    "reddit media asset response returned an unsafe image URL".to_string(),
                ));
            }
            client
                .submit_post(
                    credentials,
                    &prepared.subreddit,
                    &prepared.title,
                    "image",
                    Some(image_url),
                    None,
                    prepared.nsfw,
                    prepared.spoiler,
                    prepared.flair_id.as_deref(),
                    prepared.flair_text.as_deref(),
                )
                .await
                .map_err(map_client_error)?
        }
    };
    let kind = prepared.kind.as_str();
    let url = if submitted.url.is_empty() {
        submitted.permalink.clone()
    } else {
        submitted.url.clone()
    };
    let permalink = if submitted.permalink.is_empty() {
        Some(format!(
            "{DEFAULT_WWW_ORIGIN}/r/{}/comments/{}/",
            prepared.subreddit, submitted.id
        ))
    } else {
        Some(submitted.permalink.clone())
    };
    Ok(RedditPublishOutcome {
        remote_id: submitted.id,
        permalink,
        url,
        subreddit: prepared.subreddit,
        kind,
    })
}

pub async fn publish_reddit_request(
    client: &RedditClient,
    credentials: &RedditCredentials,
    request: &PublishRequest,
) -> Result<AdapterOutcome, PublishError> {
    publish_reddit_detailed(client, credentials, request)
        .await
        .map(RedditPublishOutcome::into_adapter_outcome)
}

#[derive(Clone)]
pub struct RedditPublishAdapter {
    client: RedditClient,
    credentials: RedditCredentials,
}

impl RedditPublishAdapter {
    pub fn new(transport: Arc<dyn RedditTransport>, credentials: RedditCredentials) -> Self {
        Self {
            client: RedditClient::new(transport),
            credentials,
        }
    }

    pub fn with_client(client: RedditClient, credentials: RedditCredentials) -> Self {
        Self {
            client,
            credentials,
        }
    }
}

impl PublishAdapter for RedditPublishAdapter {
    fn provider(&self) -> &str {
        PROVIDER_ID
    }

    fn publish<'a>(
        &'a self,
        request: &'a PublishRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AdapterOutcome, PublishError>> + Send + 'a>> {
        Box::pin(async move {
            publish_reddit_request(&self.client, &self.credentials, request).await
        })
    }
}
