//! Maps Mastodon client errors to static, credential-free publishing errors (#4587).

use crate::publishing::PublishError;

pub(super) fn map_client_error(error: String) -> PublishError {
    if let Some(detail) = error.strip_prefix("invalid_request:") {
        return PublishError::InvalidRequest(detail.trim().to_string());
    }
    if let Some(limit) = error.strip_prefix("asset_too_large:") {
        if let Ok(parsed) = limit.trim().parse::<u64>() {
            return PublishError::AssetTooLarge { limit: parsed };
        }
    }
    if error.starts_with("media_processing_pending:")
        || error.starts_with("media_processing_failed:")
    {
        return PublishError::ProviderFailure(error.trim().to_string());
    }
    if error.contains("status 401") || error.contains("status 403") {
        return PublishError::ProviderFailure(
            "mastodon credentials were rejected or lack write scope".to_string(),
        );
    }
    if error.contains("status 429") {
        return PublishError::ProviderFailure(
            "mastodon rate limited the request; retry later".to_string(),
        );
    }
    if error.contains("status 413") {
        return PublishError::ProviderFailure(
            "mastodon rejected the media as too large".to_string(),
        );
    }
    if error.contains("status 422") {
        return PublishError::ProviderFailure(
            "mastodon rejected the status or media; check character and media limits".to_string(),
        );
    }
    if error.contains("status 404") {
        return PublishError::ProviderFailure("mastodon resource was not found".to_string());
    }
    if error.contains("provider_unreachable") {
        return PublishError::ProviderFailure(
            "mastodon instance could not be reached".to_string(),
        );
    }
    if error.starts_with("invalid_response:") {
        return PublishError::ProviderFailure(error.trim().to_string());
    }
    PublishError::ProviderFailure("mastodon provider request failed".to_string())
}
