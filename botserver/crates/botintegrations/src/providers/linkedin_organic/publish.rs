//! LinkedIn organic publishing adapter for the shared publishing contract (#4578).
//!
//! Text/link posts call `POST /rest/posts` with the required
//! `LinkedIn-Version` header. Images use
//! `POST /rest/images?action=initializeUpload` followed by binary upload and a
//! post referencing `urn:li:image:...`; videos use
//! `POST /rest/videos?action=initializeUpload`, part upload, `finalizeUpload`
//! and a post referencing `urn:li:video:...`.

use std::future::Future;
use std::pin::Pin;

use serde_json::{json, Value};

use super::authors::{author_from_selected, select_requested_author, LinkedInAuthor};
use super::client::LinkedInClient;
use super::connection::LinkedInOrganicCredentials;
use super::limits::{
    metadata_u64, parse_mp4_duration_secs, validate_image_size, validate_image_type,
    validate_text, validate_video_duration, validate_video_size, validate_video_type,
    MAX_ALT_TEXT_CHARS, MAX_IMAGE_BYTES, MAX_VIDEO_BYTES,
};
use crate::publishing::{
    AdapterOutcome, MediaKind, PublishAdapter, PublishError, PublishRequest,
};

struct PreparedImage {
    bytes: Vec<u8>,
    mime: &'static str,
}

struct PreparedVideo {
    bytes: Vec<u8>,
    mime: &'static str,
}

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

fn alt_text(request: &PublishRequest) -> Option<String> {
    request
        .metadata
        .get("alt")
        .map(|value| value.chars().take(MAX_ALT_TEXT_CHARS).collect::<String>())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn visibility(request: &PublishRequest) -> Result<&'static str, PublishError> {
    match request
        .metadata
        .get("visibility")
        .map(|value| value.trim().to_ascii_lowercase())
    {
        None => Ok("PUBLIC"),
        Some(value) if value.is_empty() || value == "public" => Ok("PUBLIC"),
        Some(value) if value == "connections" => Ok("CONNECTIONS"),
        Some(_) => Err(PublishError::InvalidRequest(
            "linkedin_organic visibility must be PUBLIC or CONNECTIONS".to_string(),
        )),
    }
}

fn map_client_error(error: String) -> PublishError {
    if let Some(detail) = error.strip_prefix("invalid_request:") {
        return PublishError::InvalidRequest(detail.trim().to_string());
    }
    if let Some(limit) = error.strip_prefix("asset_too_large:") {
        if let Ok(parsed) = limit.trim().parse::<u64>() {
            return PublishError::AssetTooLarge { limit: parsed };
        }
    }
    if error.starts_with("provider_rate_limited:") {
        return PublishError::ProviderFailure(
            "linkedin_organic rate limited; retry later".to_string(),
        );
    }
    if error.starts_with("provider_request_failed:") {
        if error.contains("status 401") || error.contains("status 403") {
            let detail = if error.contains("status 403") {
                "linkedin_organic permission denied for the selected author"
            } else {
                "linkedin_organic credentials were rejected"
            };
            return PublishError::ProviderFailure(detail.to_string());
        }
        if error.contains("status 429") {
            return PublishError::ProviderFailure(
                "linkedin_organic rate limited; retry later".to_string(),
            );
        }
        if error.contains("status 404") {
            return PublishError::ProviderFailure(
                "linkedin_organic author or media was not found".to_string(),
            );
        }
        return PublishError::ProviderFailure("linkedin_organic provider request failed".to_string());
    }
    if error.starts_with("invalid_response:") {
        return PublishError::ProviderFailure(
            "linkedin_organic returned an unexpected response".to_string(),
        );
    }
    PublishError::ProviderFailure("linkedin_organic request failed".to_string())
}

async fn load_asset(
    client: &LinkedInClient,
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
    match client.fetch_asset(url, max_bytes).await {
        Ok(bytes) => {
            if bytes.len() as u64 > max_bytes {
                Err(PublishError::AssetTooLarge { limit: max_bytes })
            } else {
                Ok(bytes)
            }
        }
        Err(error) if error.starts_with("response_too_large") => {
            Err(PublishError::AssetTooLarge { limit: max_bytes })
        }
        Err(error) => Err(map_client_error(error)),
    }
}

async fn prepare_image(
    client: &LinkedInClient,
    request: &PublishRequest,
) -> Result<PreparedImage, PublishError> {
    let bytes = load_asset(client, request, MAX_IMAGE_BYTES).await?;
    validate_image_size(bytes.len() as u64).map_err(PublishError::InvalidRequest)?;
    let mime = validate_image_type(&bytes, &request.metadata).map_err(PublishError::InvalidRequest)?;
    Ok(PreparedImage { bytes, mime })
}

async fn prepare_video(
    client: &LinkedInClient,
    request: &PublishRequest,
) -> Result<PreparedVideo, PublishError> {
    if let Some(mime) = request
        .metadata
        .get("mime_type")
        .or_else(|| request.metadata.get("mime"))
    {
        if !mime.trim().eq_ignore_ascii_case("video/mp4") {
            return Err(PublishError::InvalidRequest(
                "linkedin_organic video must use video/mp4".to_string(),
            ));
        }
    }
    let bytes = load_asset(client, request, MAX_VIDEO_BYTES).await?;
    validate_video_size(bytes.len() as u64).map_err(PublishError::InvalidRequest)?;
    let mime = validate_video_type(&bytes, &request.metadata).map_err(PublishError::InvalidRequest)?;
    let duration = metadata_u64(&request.metadata, &["duration_secs", "duration_seconds"])
        .or_else(|| parse_mp4_duration_secs(&bytes));
    if let Some(duration) = duration {
        validate_video_duration(duration).map_err(PublishError::InvalidRequest)?;
    }
    Ok(PreparedVideo {
        bytes,
        mime,
    })
}

async fn resolve_author(
    client: &LinkedInClient,
    credentials: &LinkedInOrganicCredentials,
    request: &PublishRequest,
) -> Result<LinkedInAuthor, PublishError> {
    match select_requested_author(
        request,
        credentials.member_id.as_deref(),
        credentials.organization_id.as_deref(),
        credentials.author_type.as_deref(),
    )
    .map_err(PublishError::InvalidRequest)?
    {
        Some(selected) => Ok(author_from_selected(selected)),
        None => {
            let member = client
                .userinfo(&credentials.access_token)
                .await
                .map_err(map_client_error)?;
            Ok(member)
        }
    }
}

fn post_body(
    author: &LinkedInAuthor,
    commentary: &str,
    visibility: &str,
    media: Option<Value>,
) -> Value {
    let mut body = json!({
        "author": author.urn,
        "commentary": commentary,
        "visibility": visibility,
        "distribution": {
            "feedDistribution": "MAIN_FEED",
            "targetEntities": [],
            "thirdPartyDistributionChannels": []
        },
        "lifecycleState": "PUBLISHED",
        "isReshareDisabledByAuthor": false
    });
    if let Some(media) = media {
        body["content"] = json!({ "media": media });
    }
    body
}

async fn upload_image(
    client: &LinkedInClient,
    token: &str,
    author: &LinkedInAuthor,
    image: &PreparedImage,
) -> Result<String, PublishError> {
    let upload = client
        .initialize_image_upload(token, &author.urn)
        .await
        .map_err(map_client_error)?;
    client
        .upload_part(&upload.upload_url, &image.bytes, image.mime)
        .await
        .map_err(map_client_error)?;
    Ok(upload.image_urn)
}

fn instruction_slice<'a>(
    bytes: &'a [u8],
    first_byte: u64,
    last_byte: u64,
) -> Result<&'a [u8], PublishError> {
    if last_byte < first_byte {
        return Err(PublishError::InvalidRequest(
            "linkedin_organic upload instruction range is invalid".to_string(),
        ));
    }
    let start = usize::try_from(first_byte).map_err(|_| {
        PublishError::InvalidRequest("linkedin_organic upload range exceeds asset size".to_string())
    })?;
    let end_exclusive = usize::try_from(last_byte)
        .ok()
        .and_then(|value| value.checked_add(1))
        .ok_or_else(|| {
            PublishError::InvalidRequest("linkedin_organic upload range exceeds asset size".to_string())
        })?;
    bytes.get(start..end_exclusive).ok_or_else(|| {
        PublishError::InvalidRequest("linkedin_organic upload range exceeds asset size".to_string())
    })
}

async fn upload_video(
    client: &LinkedInClient,
    token: &str,
    author: &LinkedInAuthor,
    video: &PreparedVideo,
) -> Result<String, PublishError> {
    let upload = client
        .initialize_video_upload(token, &author.urn, video.bytes.len() as u64)
        .await
        .map_err(map_client_error)?;
    let mut part_ids = Vec::new();
    for instruction in &upload.instructions {
        let chunk = instruction_slice(&video.bytes, instruction.first_byte, instruction.last_byte)?;
        let part_id = client
            .upload_part(&instruction.upload_url, chunk, video.mime)
            .await
            .map_err(map_client_error)?;
        if let Some(part_id) = part_id {
            part_ids.push(part_id);
        }
    }
    if part_ids.is_empty() {
        return Err(PublishError::ProviderFailure(
            "linkedin_organic video upload returned no part ids".to_string(),
        ));
    }
    let upload_token = upload.upload_token.as_deref().ok_or_else(|| {
        PublishError::ProviderFailure(
            "linkedin_organic video upload returned no upload token".to_string(),
        )
    })?;
    client
        .finalize_video_upload(token, &upload.video_urn, upload_token, &part_ids)
        .await
        .map_err(map_client_error)?;
    Ok(upload.video_urn)
}

pub fn permalink_for(post_urn: &str) -> Option<String> {
    let trimmed = post_urn.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    Some(format!("https://www.linkedin.com/feed/update/{trimmed}"))
}

/// Shared implementation used by the publishing outbox adapter and the
/// `posts.create` integration action.
pub async fn publish_linkedin_request(
    client: &LinkedInClient,
    credentials: &LinkedInOrganicCredentials,
    request: &PublishRequest,
) -> Result<AdapterOutcome, PublishError> {
    credentials.validate().map_err(PublishError::InvalidRequest)?;
    let text = compose_text(request);
    if matches!(request.media_kind, MediaKind::Text | MediaKind::Link) && text.trim().is_empty()
    {
        return Err(PublishError::InvalidRequest(
            "text publish requires a caption".to_string(),
        ));
    }
    validate_text(&text).map_err(PublishError::InvalidRequest)?;
    let visibility = visibility(request)?;
    let author = resolve_author(client, credentials, request).await?;
    let prepared_image = if request.media_kind == MediaKind::Image {
        Some(prepare_image(client, request).await?)
    } else {
        None
    };
    let prepared_video = if request.media_kind == MediaKind::Video {
        Some(prepare_video(client, request).await?)
    } else {
        None
    };
    let media = if let Some(image) = prepared_image.as_ref() {
        let image_urn = upload_image(client, &credentials.access_token, &author, image).await?;
        let mut media = json!({ "id": image_urn });
        if let Some(alt) = alt_text(request) {
            media["altText"] = json!(alt);
        }
        Some(media)
    } else if let Some(video) = prepared_video.as_ref() {
        let video_urn = upload_video(client, &credentials.access_token, &author, video).await?;
        Some(json!({ "id": video_urn }))
    } else {
        None
    };
    let body = post_body(&author, &text, visibility, media);
    let post_urn = client
        .create_post(&credentials.access_token, &body)
        .await
        .map_err(map_client_error)?;
    Ok(AdapterOutcome {
        permalink: permalink_for(&post_urn),
        remote_id: post_urn,
        async_job_id: None,
    })
}

#[derive(Clone)]
pub struct LinkedInOrganicPublishAdapter {
    client: LinkedInClient,
    credentials: LinkedInOrganicCredentials,
}

impl LinkedInOrganicPublishAdapter {
    pub fn new(transport: std::sync::Arc<dyn super::client::LinkedInTransport>, credentials: LinkedInOrganicCredentials) -> Self {
        Self {
            client: LinkedInClient::new(transport),
            credentials,
        }
    }

    pub fn with_client(client: LinkedInClient, credentials: LinkedInOrganicCredentials) -> Self {
        Self {
            client,
            credentials,
        }
    }
}

impl PublishAdapter for LinkedInOrganicPublishAdapter {
    fn provider(&self) -> &str {
        "linkedin_organic"
    }

    fn publish<'a>(
        &'a self,
        request: &'a PublishRequest,
    ) -> Pin<Box<dyn Future<Output = Result<AdapterOutcome, PublishError>> + Send + 'a>> {
        Box::pin(async move {
            publish_linkedin_request(&self.client, &self.credentials, request).await
        })
    }
}
