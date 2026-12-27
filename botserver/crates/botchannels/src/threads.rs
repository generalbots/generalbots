//! Threads channel provider (#4579).
//!
//! Container create, status polling, publish and token refresh live in the
//! shared [`ThreadsClient`] so the channel adapter and Integrations reuse the
//! same request logic against `graph.threads.net`.

mod client;
mod transport;
mod types;

pub use client::ThreadsClient;
pub use types::{
    ThreadsContainerInput, ThreadsContainerStatus, ThreadsPost, ThreadsProfile, ThreadsPublishInput,
    ThreadsUser,
};
pub use transport::{
    ReqwestThreadsTransport, RestThreadsTransport, ThreadsRequest, ThreadsResponse,
    ThreadsTransport, API_BASE, GRAPH_BASE, REFRESH_URL, WEB_BASE,
};

#[cfg(test)]
mod tests;

use std::sync::Arc;

use serde_json::Value;

use crate::{
    ChannelAccount, ChannelCredentials, ChannelError, ChannelProvider, ChannelType, PostContent,
    PostResult,
};

/// Public permalink helper used by the publishing adapter and channel posts.
pub fn permalink_for(username: &str, post_id: &str) -> String {
    ThreadsClient::permalink_for(username, post_id)
}

#[derive(Clone)]
pub struct ThreadsProvider {
    client: ThreadsClient,
}

fn map_client_error(error: String) -> ChannelError {
    if error.starts_with("authentication_failed:") {
        return ChannelError::AuthenticationFailed("Threads credentials were rejected".to_string());
    }
    if error.starts_with("provider_rate_limited:") {
        return ChannelError::RateLimited { retry_after: None };
    }
    if error.starts_with("invalid_asset_url:") {
        return ChannelError::ApiError {
            code: Some("invalid_asset_url".to_string()),
            message: "Threads asset URL is not permitted".to_string(),
        };
    }
    if error.starts_with("asset_too_large:") {
        return ChannelError::ApiError {
            code: Some("asset_too_large".to_string()),
            message: "Threads asset exceeds the byte limit".to_string(),
        };
    }
    if let Some(detail) = error.strip_prefix("container_error:") {
        let detail = detail.trim();
        let message = if detail.is_empty() {
            "Threads media processing failed".to_string()
        } else {
            detail.to_string()
        };
        return ChannelError::ApiError {
            code: Some("container_error".to_string()),
            message,
        };
    }
    if error.starts_with("container_failed:") {
        return ChannelError::ApiError {
            code: Some("container_error".to_string()),
            message: "Threads media processing failed".to_string(),
        };
    }
    if error.starts_with("container_expired:") {
        return ChannelError::ApiError {
            code: Some("container_expired".to_string()),
            message: "Threads container expired before publishing".to_string(),
        };
    }
    if error.starts_with("container_timeout:") {
        return ChannelError::ApiError {
            code: Some("container_timeout".to_string()),
            message: "Threads container did not finish processing in time".to_string(),
        };
    }
    if error.starts_with("container_unknown_status:") {
        return ChannelError::ApiError {
            code: Some("container_unknown_status".to_string()),
            message: "Threads container returned an unknown status".to_string(),
        };
    }
    if error.starts_with("provider_unreachable") || error.starts_with("provider_network") {
        return ChannelError::NetworkError("Threads request failed".to_string());
    }
    if error.starts_with("provider_request_failed:") {
        let code = error
            .rsplit_once("status ")
            .map(|(_, tail)| tail.trim().to_string())
            .filter(|tail| !tail.is_empty());
        return ChannelError::ApiError {
            code,
            message: "Threads provider request failed".to_string(),
        };
    }
    if error.starts_with("invalid_response:") {
        return ChannelError::ApiError {
            code: None,
            message: "Threads returned an unexpected response".to_string(),
        };
    }
    ChannelError::ApiError {
        code: None,
        message: "Threads request failed".to_string(),
    }
}

fn metadata_alt(content: &PostContent) -> Option<String> {
    content
        .metadata
        .get("alt_text")
        .or_else(|| content.metadata.get("alt"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

impl ThreadsProvider {
    pub fn new() -> Self {
        Self {
            client: ThreadsClient::new(Arc::new(ReqwestThreadsTransport)),
        }
    }

    /// Builds a provider around an injected transport (used by offline tests).
    pub fn with_transport(transport: Arc<dyn ThreadsTransport>) -> Self {
        Self {
            client: ThreadsClient::new(transport),
        }
    }

    pub fn with_client(client: ThreadsClient) -> Self {
        Self { client }
    }

    pub fn with_poll_policy(mut self, max_attempts: u32, interval_ms: u64) -> Self {
        self.client = self.client.with_poll_policy(max_attempts, interval_ms);
        self
    }

    pub fn client(&self) -> &ThreadsClient {
        &self.client
    }

    pub async fn fetch_profile(&self, access_token: &str) -> Result<ThreadsUser, ChannelError> {
        self.client
            .get_user_profile(access_token)
            .await
            .map_err(map_client_error)
    }

    pub async fn fetch_asset(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>, ChannelError> {
        self.client
            .fetch_asset(url, max_bytes)
            .await
            .map_err(map_client_error)
    }

    pub async fn create_container(
        &self,
        access_token: &str,
        user_id: &str,
        text: &str,
        media_type: &str,
        image_url: Option<&str>,
        video_url: Option<&str>,
    ) -> Result<String, ChannelError> {
        self.client
            .create_container(ThreadsContainerInput {
                access_token,
                user_id,
                media_type,
                text: Some(text),
                image_url,
                video_url,
                alt_text: None,
            })
            .await
            .map_err(map_client_error)
    }

    pub async fn wait_for_container(
        &self,
        access_token: &str,
        container_id: &str,
    ) -> Result<(), ChannelError> {
        self.client
            .wait_for_container_ready(access_token, container_id)
            .await
            .map(|_| ())
            .map_err(map_client_error)
    }

    pub async fn publish_container(
        &self,
        access_token: &str,
        user_id: &str,
        container_id: &str,
    ) -> Result<String, ChannelError> {
        self.client
            .publish_container(access_token, user_id, container_id)
            .await
            .map_err(map_client_error)
    }
}

impl Default for ThreadsProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl ChannelProvider for ThreadsProvider {
    fn channel_type(&self) -> ChannelType {
        ChannelType::Threads
    }

    fn max_text_length(&self) -> usize {
        500
    }

    fn supports_images(&self) -> bool {
        true
    }

    fn supports_video(&self) -> bool {
        true
    }

    fn supports_links(&self) -> bool {
        true
    }

    async fn post(
        &self,
        account: &ChannelAccount,
        content: &PostContent,
    ) -> Result<PostResult, ChannelError> {
        let access_token = match &account.credentials {
            ChannelCredentials::OAuth { access_token, .. } => access_token.clone(),
            _ => {
                return Err(ChannelError::AuthenticationFailed(
                    "Invalid credentials type for Threads".to_string(),
                ))
            }
        };

        let user = self.fetch_profile(&access_token).await?;
        let text = content.text.as_deref().unwrap_or("");
        let actual_length = text.chars().count();
        if actual_length > self.max_text_length() {
            return Err(ChannelError::ContentTooLong {
                max_length: self.max_text_length(),
                actual_length,
            });
        }

        let (media_type, image_url, video_url) = if content.video_url.is_some() {
            ("VIDEO", None, content.video_url.as_deref())
        } else if let Some(image) = content.image_urls.first() {
            ("IMAGE", Some(image.as_str()), None)
        } else {
            ("TEXT", None, None)
        };
        let alt = metadata_alt(content);
        let post = self
            .client
            .publish_flow(ThreadsPublishInput {
                access_token: &access_token,
                user_id: &user.id,
                username: &user.username,
                media_type,
                text: Some(text).filter(|value| !value.is_empty()),
                image_url,
                video_url,
                alt_text: alt.as_deref(),
            })
            .await
            .map_err(map_client_error)?;

        Ok(PostResult::success(
            ChannelType::Threads,
            post.post_id,
            Some(post.permalink),
        ))
    }

    async fn validate_credentials(
        &self,
        credentials: &ChannelCredentials,
    ) -> Result<bool, ChannelError> {
        let access_token = match credentials {
            ChannelCredentials::OAuth { access_token, .. } => access_token,
            _ => return Ok(false),
        };

        match self.client.get_user_profile(access_token).await {
            Ok(_) => Ok(true),
            Err(error) if error.starts_with("authentication_failed:") => Ok(false),
            Err(error) => Err(map_client_error(error)),
        }
    }

    async fn refresh_token(&self, account: &mut ChannelAccount) -> Result<(), ChannelError> {
        let access_token = match &account.credentials {
            ChannelCredentials::OAuth { access_token, .. } => access_token.clone(),
            _ => {
                return Err(ChannelError::AuthenticationFailed(
                    "Invalid credentials".to_string(),
                ))
            }
        };

        let (refreshed, expires_in) = self
            .client
            .refresh_access_token(&access_token)
            .await
            .map_err(map_client_error)?;
        let expires_at = expires_in
            .and_then(chrono::Duration::try_seconds)
            .map(|duration| chrono::Utc::now() + duration);

        account.credentials = ChannelCredentials::OAuth {
            access_token: refreshed,
            refresh_token: None,
            expires_at,
            scope: None,
        };

        Ok(())
    }
}
