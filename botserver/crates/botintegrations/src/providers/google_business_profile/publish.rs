//! Google Business Profile destination adapter for the shared publishing
//! contract (#4583).
//!
//! Local posts are created through `mybusiness.googleapis.com/v4` with text,
//! an optional call-to-action and one photo source URL. Video is rejected
//! explicitly because this adapter never converts or drops an unsupported
//! media kind.

use std::future::Future;
use std::pin::Pin;

use serde_json::{json, Value};

use super::client::{GoogleBusinessProfileClient, GbpLocalPost};
use super::connection::GoogleBusinessProfileCredentials;
use super::limits::{
    clean_id, validate_cta_type, validate_cta_url, validate_image_bytes, validate_photo_url,
    validate_summary, MAX_IMAGE_BYTES, PROVIDER_ID,
};
use crate::publishing::{
    AdapterOutcome, MediaKind, PublishAdapter, PublishError, PublishRequest,
};

fn metadata_value<'a>(request: &'a PublishRequest, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|key| request.metadata.get(*key))
        .map(String::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

pub(super) fn map_client_error(error: String) -> PublishError {
    if let Some(detail) = error.strip_prefix("invalid_request:") {
        return PublishError::InvalidRequest(detail.trim().to_string());
    }
    if error.starts_with("quota_exceeded:") {
        return PublishError::ProviderFailure(
            "google_business_profile quota exceeded; retry later".to_string(),
        );
    }
    if error.starts_with("authentication_failed:") {
        return PublishError::ProviderFailure(
            "google_business_profile credentials were rejected; reconnect in Integrations"
                .to_string(),
        );
    }
    if error.starts_with("permission_denied:") {
        return PublishError::ProviderFailure(
            "google_business_profile permission denied for the selected location".to_string(),
        );
    }
    if error.starts_with("not_found:") {
        return PublishError::ProviderFailure(
            "google_business_profile location or local post was not found".to_string(),
        );
    }
    PublishError::ProviderFailure("google_business_profile provider request failed".to_string())
}

fn resolve_target(
    credentials: &GoogleBusinessProfileCredentials,
    request: &PublishRequest,
) -> Result<(String, String), PublishError> {
    let requested_account = request
        .target_account
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let requested_location = request
        .target_channel
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let (Some(configured), Some(requested)) =
        (credentials.account_id.as_deref(), requested_account)
    {
        let configured_id = clean_id(configured, "accounts/", "account_id")
            .map_err(PublishError::InvalidRequest)?;
        let requested_id = clean_id(requested, "accounts/", "target_account")
            .map_err(PublishError::InvalidRequest)?;
        if configured_id != requested_id {
            return Err(PublishError::InvalidRequest(
                "target_account does not match the selected Google Business Profile account"
                    .to_string(),
            ));
        }
    }
    if let (Some(configured), Some(requested)) =
        (credentials.location_id.as_deref(), requested_location)
    {
        let configured_id = clean_id(configured, "locations/", "location_id")
            .map_err(PublishError::InvalidRequest)?;
        let requested_id = clean_id(requested, "locations/", "target_channel")
            .map_err(PublishError::InvalidRequest)?;
        if configured_id != requested_id {
            return Err(PublishError::InvalidRequest(
                "target_channel does not match the selected Google Business Profile location"
                    .to_string(),
            ));
        }
    }
    let account_id = credentials
        .account_id
        .as_deref()
        .or(requested_account)
        .ok_or_else(|| {
            PublishError::InvalidRequest(
                "select a Google Business Profile account and location in Integrations"
                    .to_string(),
            )
        })?;
    let location_id = credentials
        .location_id
        .as_deref()
        .or(requested_location)
        .ok_or_else(|| {
            PublishError::InvalidRequest(
                "select a Google Business Profile account and location in Integrations"
                    .to_string(),
            )
        })?;
    let account_id = clean_id(account_id, "accounts/", "account_id")
        .map_err(PublishError::InvalidRequest)?;
    let location_id = clean_id(location_id, "locations/", "location_id")
        .map_err(PublishError::InvalidRequest)?;
    Ok((account_id, location_id))
}

fn call_to_action(request: &PublishRequest) -> Result<Option<Value>, PublishError> {
    let cta_type = metadata_value(request, &["call_to_action_type", "cta_type"]);
    let cta_url = metadata_value(request, &["call_to_action_url", "cta_url"])
        .or_else(|| {
            request
                .link
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
        });
    if cta_type.is_none() && cta_url.is_none() {
        return Ok(None);
    }
    let url = cta_url.ok_or_else(|| {
        PublishError::InvalidRequest(
            "google_business_profile call_to_action_type requires call_to_action_url".to_string(),
        )
    })?;
    let url = validate_cta_url(url).map_err(PublishError::InvalidRequest)?;
    let action_type = match cta_type {
        Some(raw) => validate_cta_type(raw).map_err(PublishError::InvalidRequest)?,
        None => "LEARN_MORE".to_string(),
    };
    Ok(Some(json!({
        "actionType": action_type,
        "url": url,
    })))
}

fn photo_media(request: &PublishRequest) -> Result<Option<Value>, PublishError> {
    if let Some(bytes) = request.asset_bytes.as_ref() {
        if !bytes.is_empty() {
            if bytes.len() as u64 > MAX_IMAGE_BYTES {
                return Err(PublishError::AssetTooLarge {
                    limit: MAX_IMAGE_BYTES,
                });
            }
            validate_image_bytes(bytes, &request.metadata).map_err(PublishError::InvalidRequest)?;
        }
    }
    let Some(raw_url) = request
        .asset_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        if request.asset_bytes.is_some() {
            return Err(PublishError::InvalidRequest(
                "google_business_profile local post photos require a public https asset_url"
                    .to_string(),
            ));
        }
        return Ok(None);
    };
    let source_url = validate_photo_url(raw_url).map_err(PublishError::InvalidRequest)?;
    Ok(Some(json!({
        "mediaFormat": "PHOTO",
        "sourceUrl": source_url,
    })))
}

/// Builds the Local Posts API body from a validated shared publish request.
pub fn build_local_post_payload(request: &PublishRequest) -> Result<Value, PublishError> {
    if request.media_kind == MediaKind::Video {
        return Err(PublishError::UnsupportedMedia {
            destination: PROVIDER_ID.to_string(),
            media_kind: MediaKind::Video,
        });
    }
    let summary = request.caption.as_deref().unwrap_or("").trim();
    validate_summary(summary).map_err(PublishError::InvalidRequest)?;
    if request.media_kind == MediaKind::Link && request.link.is_none() {
        return Err(PublishError::MissingAsset);
    }
    let mut payload = json!({
        "topicType": "STANDARD",
        "summary": summary,
    });
    if let Some(code) = metadata_value(request, &["language_code", "languageCode"]) {
        if code.len() > 35 || code.chars().any(char::is_control) {
            return Err(PublishError::InvalidRequest(
                "google_business_profile language_code must be at most 35 characters without control characters"
                    .to_string(),
            ));
        }
        payload["languageCode"] = json!(code);
    }
    if let Some(cta) = call_to_action(request)? {
        payload["callToAction"] = cta;
    }
    if request.media_kind == MediaKind::Image {
        let media = photo_media(request)?.ok_or(PublishError::MissingAsset)?;
        payload["media"] = json!([media]);
    } else if let Some(media) = photo_media(request)? {
        payload["media"] = json!([media]);
    }
    Ok(payload)
}

fn outcome_from_post(post: GbpLocalPost) -> AdapterOutcome {
    let remote_id = if post.post_id.trim().is_empty() {
        post.name
    } else {
        post.post_id
    };
    AdapterOutcome {
        remote_id,
        permalink: post.search_url,
        async_job_id: None,
    }
}

pub async fn publish_google_business_profile_request(
    client: &GoogleBusinessProfileClient,
    credentials: &GoogleBusinessProfileCredentials,
    request: &PublishRequest,
) -> Result<AdapterOutcome, PublishError> {
    if request.media_kind == MediaKind::Video {
        return Err(PublishError::UnsupportedMedia {
            destination: PROVIDER_ID.to_string(),
            media_kind: MediaKind::Video,
        });
    }
    let (account_id, location_id) = resolve_target(credentials, request)?;
    let payload = build_local_post_payload(request)?;
    let post = client
        .create_local_post(
            &credentials.access_token,
            &account_id,
            &location_id,
            &payload,
        )
        .await
        .map_err(map_client_error)?;
    if post
        .state
        .as_deref()
        .is_some_and(|state| state.eq_ignore_ascii_case("REJECTED"))
    {
        return Err(PublishError::ProviderFailure(
            "google_business_profile rejected the local post".to_string(),
        ));
    }
    Ok(outcome_from_post(post))
}

pub struct GoogleBusinessProfilePublishAdapter {
    client: GoogleBusinessProfileClient,
    credentials: GoogleBusinessProfileCredentials,
}

impl GoogleBusinessProfilePublishAdapter {
    pub fn new(
        client: GoogleBusinessProfileClient,
        credentials: GoogleBusinessProfileCredentials,
    ) -> Self {
        Self {
            client,
            credentials,
        }
    }
}

impl PublishAdapter for GoogleBusinessProfilePublishAdapter {
    fn provider(&self) -> &str {
        PROVIDER_ID
    }

    fn publish<'a>(
        &'a self,
        request: &'a PublishRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AdapterOutcome, PublishError>> + Send + 'a>> {
        Box::pin(async move {
            publish_google_business_profile_request(&self.client, &self.credentials, request).await
        })
    }
}
