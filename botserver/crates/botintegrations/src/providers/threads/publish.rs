//! Threads destination adapter for the shared publishing contract (#4579).
//!
//! Reuses `botchannels::threads::ThreadsProvider` for profile resolution,
//! container creation, async media status polling, publishing and asset
//! downloads. Text, image and video limits and unsupported combinations are
//! validated locally before any provider request.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use botchannels::threads::{
    permalink_for, ThreadsProvider, ThreadsTransport, ThreadsUser,
};
use botchannels::ChannelError;

use super::connection::ThreadsCredentials;
use super::limits::{
    validate_image, validate_image_size, validate_text, validate_video, validate_video_size,
    MAX_IMAGE_BYTES, MAX_TEXT_CHARS, MAX_VIDEO_BYTES,
};
use crate::publishing::{
    AdapterOutcome, MediaKind, PublishAdapter, PublishError, PublishRequest,
};

fn compose_text(request: &PublishRequest) -> String {
    let mut text = request.caption.as_deref().unwrap_or("").trim().to_string();
    let link = request
        .link
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(link) = link {
        if !text.contains(link) {
            if text.is_empty() {
                text = link.to_string();
            } else {
                text.push('\n');
                text.push_str(link);
            }
        }
    }
    text
}

fn map_channel_error(error: ChannelError) -> PublishError {
    match error {
        ChannelError::AuthenticationFailed(_) => {
            PublishError::ProviderFailure("threads credentials were rejected".to_string())
        }
        ChannelError::RateLimited { .. } => {
            PublishError::ProviderFailure("threads rate limited; retry later".to_string())
        }
        ChannelError::ContentTooLong { .. } => PublishError::CaptionTooLong {
            limit: MAX_TEXT_CHARS,
        },
        ChannelError::UnsupportedMediaType(_) => {
            PublishError::InvalidRequest("threads media type is not supported".to_string())
        }
        ChannelError::ApiError { code, message } => {
            let status = code.unwrap_or_default();
            match status.as_str() {
                "401" | "403" => PublishError::ProviderFailure(
                    "threads credentials were rejected".to_string(),
                ),
                "429" => PublishError::ProviderFailure(
                    "threads rate limited; retry later".to_string(),
                ),
                "404" => PublishError::ProviderFailure(
                    "threads account or container was not found".to_string(),
                ),
                "400" => PublishError::InvalidRequest(
                    "threads rejected the publishing request".to_string(),
                ),
                "invalid_asset_url" => PublishError::InvalidRequest(message),
                "container_error" => {
                    let detail = if message.trim().is_empty() {
                        "Threads container processing failed".to_string()
                    } else {
                        format!("threads container processing failed: {message}")
                    };
                    PublishError::ProviderFailure(detail)
                }
                "container_expired" => PublishError::ProviderFailure(
                    "threads container expired before publishing".to_string(),
                ),
                "container_timeout" => PublishError::ProviderFailure(
                    "threads container did not finish processing in time".to_string(),
                ),
                "container_unknown_status" => PublishError::ProviderFailure(
                    "threads container returned an unknown status".to_string(),
                ),
                "" => PublishError::ProviderFailure(
                    "threads provider request failed".to_string(),
                ),
                other => PublishError::ProviderFailure(format!(
                    "threads provider request failed with status {other}"
                )),
            }
        }
        ChannelError::NetworkError(_) => {
            PublishError::ProviderFailure("threads network request failed".to_string())
        }
        _ => PublishError::ProviderFailure("threads provider request failed".to_string()),
    }
}

async fn load_asset(
    provider: &ThreadsProvider,
    request: &PublishRequest,
    max_bytes: u64,
) -> Result<Vec<u8>, PublishError> {
    if let Some(bytes) = request.asset_bytes.as_ref() {
        if !bytes.is_empty() {
            if bytes.len() as u64 > max_bytes {
                return Err(PublishError::AssetTooLarge { limit: max_bytes });
            }
            return Ok(bytes.clone());
        }
    }
    let Some(url) = request
        .asset_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Err(PublishError::MissingAsset);
    };
    match provider.fetch_asset(url, max_bytes).await {
        Ok(bytes) => {
            if bytes.len() as u64 > max_bytes {
                Err(PublishError::AssetTooLarge { limit: max_bytes })
            } else {
                Ok(bytes)
            }
        }
        Err(ChannelError::ApiError { code, .. })
            if code.as_deref() == Some("asset_too_large") =>
        {
            Err(PublishError::AssetTooLarge { limit: max_bytes })
        }
        Err(ChannelError::ApiError { code, message })
            if code.as_deref() == Some("invalid_asset_url") =>
        {
            Err(PublishError::InvalidRequest(message))
        }
        Err(error) => Err(map_channel_error(error)),
    }
}

fn required_asset_url(
    request: &PublishRequest,
    label: &str,
) -> Result<String, PublishError> {
    let has_bytes = request
        .asset_bytes
        .as_ref()
        .is_some_and(|bytes| !bytes.is_empty());
    let Some(url) = request
        .asset_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        if has_bytes {
            return Err(PublishError::InvalidRequest(format!(
                "threads {label} publish requires a public asset_url; direct asset_bytes uploads are not supported"
            )));
        }
        return Err(PublishError::MissingAsset);
    };
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(PublishError::InvalidRequest(format!(
            "threads {label} asset_url must be absolute http(s)"
        )));
    }
    if url.chars().any(char::is_control) {
        return Err(PublishError::InvalidRequest(format!(
            "threads {label} asset_url must not contain control characters"
        )));
    }
    Ok(url.to_string())
}

async fn validate_image_asset(
    provider: &ThreadsProvider,
    request: &PublishRequest,
) -> Result<(), PublishError> {
    let bytes = load_asset(provider, request, MAX_IMAGE_BYTES).await?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(PublishError::AssetTooLarge {
            limit: MAX_IMAGE_BYTES,
        });
    }
    validate_image_size(bytes.len() as u64).map_err(PublishError::InvalidRequest)?;
    validate_image(&bytes, &request.metadata).map_err(PublishError::InvalidRequest)?;
    Ok(())
}

async fn validate_video_asset(
    provider: &ThreadsProvider,
    request: &PublishRequest,
) -> Result<(), PublishError> {
    let bytes = load_asset(provider, request, MAX_VIDEO_BYTES).await?;
    if bytes.len() as u64 > MAX_VIDEO_BYTES {
        return Err(PublishError::AssetTooLarge {
            limit: MAX_VIDEO_BYTES,
        });
    }
    validate_video_size(bytes.len() as u64).map_err(PublishError::InvalidRequest)?;
    validate_video(&bytes, &request.metadata).map_err(PublishError::InvalidRequest)?;
    Ok(())
}

async fn resolve_profile(
    provider: &ThreadsProvider,
    credentials: &ThreadsCredentials,
    request: &PublishRequest,
) -> Result<ThreadsUser, PublishError> {
    let request_target = request
        .target_account
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let (Some(configured), Some(target)) =
        (credentials.account_id.as_deref(), request_target)
    {
        if configured != target {
            return Err(PublishError::InvalidRequest(
                "target_account does not match the connected Threads account".to_string(),
            ));
        }
    }
    let profile = provider
        .fetch_profile(credentials.access_token.trim())
        .await
        .map_err(map_channel_error)?;
    if let Some(target) = request_target.or(credentials.account_id.as_deref()) {
        if target != profile.id && !target.eq_ignore_ascii_case(&profile.username) {
            return Err(PublishError::InvalidRequest(
                "target_account does not match the connected Threads account".to_string(),
            ));
        }
    }
    if let Some(expected) = credentials.username.as_deref() {
        if !expected.eq_ignore_ascii_case(&profile.username) {
            return Err(PublishError::InvalidRequest(
                "Threads username does not match the connected account".to_string(),
            ));
        }
    }
    Ok(profile)
}

/// Shared implementation used by the publishing outbox adapter and tests.
pub async fn publish_threads_request(
    provider: &ThreadsProvider,
    credentials: &ThreadsCredentials,
    request: &PublishRequest,
) -> Result<AdapterOutcome, PublishError> {
    credentials
        .validate()
        .map_err(PublishError::InvalidRequest)?;
    let text = compose_text(request);
    if matches!(request.media_kind, MediaKind::Text | MediaKind::Link)
        && text.trim().is_empty()
    {
        return Err(PublishError::InvalidRequest(
            "text publish requires a caption".to_string(),
        ));
    }
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(PublishError::CaptionTooLong {
            limit: MAX_TEXT_CHARS,
        });
    }
    validate_text(&text).map_err(PublishError::InvalidRequest)?;
    let (media_type, image_url, video_url): (&str, Option<String>, Option<String>) = match request.media_kind {
        MediaKind::Image => {
            let url = required_asset_url(request, "image")?;
            validate_image_asset(provider, request).await?;
            ("IMAGE", Some(url), None)
        }
        MediaKind::Video => {
            let url = required_asset_url(request, "video")?;
            validate_video_asset(provider, request).await?;
            ("VIDEO", Some(url), None)
        }
        MediaKind::Text | MediaKind::Link => ("TEXT", None, None),
    };
    let profile = resolve_profile(provider, credentials, request).await?;
    let access_token = credentials.access_token.trim();
    let container_id = provider
        .create_container(
            access_token,
            &profile.id,
            &text,
            media_type,
            image_url.as_deref(),
            video_url.as_deref(),
        )
        .await
        .map_err(map_channel_error)?;
    if media_type != "TEXT" {
        provider
            .wait_for_container(access_token, &container_id)
            .await
            .map_err(map_channel_error)?;
    }
    let remote_id = provider
        .publish_container(access_token, &profile.id, &container_id)
        .await
        .map_err(map_channel_error)?;
    let permalink = Some(permalink_for(&profile.username, &remote_id));
    Ok(AdapterOutcome {
        remote_id,
        permalink,
        async_job_id: None,
    })
}

#[derive(Clone)]
pub struct ThreadsPublishAdapter {
    provider: ThreadsProvider,
    credentials: ThreadsCredentials,
}

impl ThreadsPublishAdapter {
    pub fn new(
        transport: Arc<dyn ThreadsTransport>,
        credentials: ThreadsCredentials,
    ) -> Self {
        Self {
            provider: ThreadsProvider::with_transport(transport),
            credentials,
        }
    }

    pub fn with_provider(provider: ThreadsProvider, credentials: ThreadsCredentials) -> Self {
        Self {
            provider,
            credentials,
        }
    }
}

impl PublishAdapter for ThreadsPublishAdapter {
    fn provider(&self) -> &str {
        "threads"
    }

    fn publish<'a>(
        &'a self,
        request: &'a PublishRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AdapterOutcome, PublishError>> + Send + 'a>> {
        Box::pin(async move {
            publish_threads_request(&self.provider, &self.credentials, request).await
        })
    }
}
