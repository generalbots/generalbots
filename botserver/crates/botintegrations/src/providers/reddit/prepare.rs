//! Local validation and preparation of a Reddit publish request (#4588).
//!
//! Every check runs before any network call where possible: media capability,
//! selected subreddit matching, title/body/link bounds and image size/MIME.
//! Subreddit rule checks run against `/r/{subreddit}/about` before submit.

use super::client::{RedditClient, RedditSubredditAbout};
use super::connection::RedditCredentials;
use super::limits::{
    ensure_media_supported, metadata_flag, metadata_value, normalize_subreddit_name,
    safe_image_filename, validate_image_size, validate_image_type, validate_link,
    validate_optional_text, validate_selftext, validate_title, MAX_IMAGE_BYTES, MAX_TITLE_CHARS,
    PROVIDER_ID,
};
use crate::publishing::{MediaKind, PublishError, PublishRequest};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RedditKind {
    SelfPost,
    Link,
    Image,
}

impl RedditKind {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            RedditKind::SelfPost => "self",
            RedditKind::Link => "link",
            RedditKind::Image => "image",
        }
    }
}

pub(super) struct PreparedImage {
    pub(super) bytes: Vec<u8>,
    pub(super) mime: &'static str,
    pub(super) filename: String,
}

pub(super) struct PreparedPost {
    pub(super) subreddit: String,
    pub(super) title: String,
    pub(super) kind: RedditKind,
    pub(super) body: String,
    pub(super) link: Option<String>,
    pub(super) image: Option<PreparedImage>,
    pub(super) nsfw: bool,
    pub(super) spoiler: bool,
    pub(super) flair_id: Option<String>,
    pub(super) flair_text: Option<String>,
}

fn select_subreddit(
    credentials: &RedditCredentials,
    request: &PublishRequest,
) -> Result<String, PublishError> {
    let channel = request
        .target_channel
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(normalize_subreddit_name)
        .transpose()
        .map_err(PublishError::InvalidRequest)?;
    let account = request
        .target_account
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(normalize_subreddit_name)
        .transpose()
        .map_err(PublishError::InvalidRequest)?;
    if let (Some(left), Some(right)) = (channel.as_deref(), account.as_deref()) {
        if !left.eq_ignore_ascii_case(right) {
            return Err(PublishError::InvalidRequest(
                "target_channel and target_account name different Reddit subreddits".to_string(),
            ));
        }
    }
    let metadata_name = metadata_value(&request.metadata, &["subreddit", "target_subreddit"])
        .map(normalize_subreddit_name)
        .transpose()
        .map_err(PublishError::InvalidRequest)?;
    let requested = channel.or(account).or(metadata_name);
    if let (Some(configured), Some(requested)) =
        (credentials.subreddit.as_deref(), requested.as_deref())
    {
        if !configured.eq_ignore_ascii_case(requested) {
            return Err(PublishError::InvalidRequest(
                "target_channel does not match the selected Reddit subreddit".to_string(),
            ));
        }
    }
    credentials
        .subreddit
        .clone()
        .or(requested)
        .ok_or_else(|| {
            PublishError::InvalidRequest(
                "select a Reddit subreddit in Integrations or pass target_channel".to_string(),
            )
        })
}

fn select_title(request: &PublishRequest) -> Result<String, PublishError> {
    let raw = metadata_value(&request.metadata, &["title"])
        .or_else(|| {
            request
                .caption
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
        })
        .ok_or_else(|| PublishError::InvalidRequest("reddit post title is required".to_string()))?;
    if raw.chars().count() > MAX_TITLE_CHARS {
        return Err(PublishError::CaptionTooLong {
            limit: MAX_TITLE_CHARS,
        });
    }
    validate_title(raw).map_err(PublishError::InvalidRequest)
}

async fn load_image(
    client: &RedditClient,
    credentials: &RedditCredentials,
    request: &PublishRequest,
) -> Result<PreparedImage, PublishError> {
    let bytes = if let Some(bytes) = request.asset_bytes.as_ref() {
        if bytes.is_empty() {
            return Err(PublishError::MissingAsset);
        }
        if bytes.len() as u64 > MAX_IMAGE_BYTES {
            return Err(PublishError::AssetTooLarge {
                limit: MAX_IMAGE_BYTES,
            });
        }
        bytes.clone()
    } else {
        let url = request
            .asset_url
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or(PublishError::MissingAsset)?;
        let fetched = client
            .fetch_asset(url, Some(&credentials.user_agent), MAX_IMAGE_BYTES)
            .await
            .map_err(super::publish::map_client_error)?;
        if fetched.len() as u64 > MAX_IMAGE_BYTES {
            return Err(PublishError::AssetTooLarge {
                limit: MAX_IMAGE_BYTES,
            });
        }
        fetched
    };
    validate_image_size(bytes.len() as u64).map_err(PublishError::InvalidRequest)?;
    let mime =
        validate_image_type(&bytes, &request.metadata).map_err(PublishError::InvalidRequest)?;
    let filename = safe_image_filename(metadata_value(&request.metadata, &["filename"]), mime);
    Ok(PreparedImage {
        bytes,
        mime,
        filename,
    })
}

pub(super) async fn prepare_post(
    client: &RedditClient,
    credentials: &RedditCredentials,
    request: &PublishRequest,
) -> Result<PreparedPost, PublishError> {
    ensure_media_supported(request.media_kind).map_err(|_| PublishError::UnsupportedMedia {
        destination: PROVIDER_ID.to_string(),
        media_kind: request.media_kind,
    })?;
    let subreddit = select_subreddit(credentials, request)?;
    let title = select_title(request)?;
    let link = match request.media_kind {
        MediaKind::Link => {
            let raw = request
                .link
                .as_deref()
                .or_else(|| metadata_value(&request.metadata, &["url", "link"]))
                .ok_or_else(|| {
                    PublishError::InvalidRequest("reddit link post requires a URL".to_string())
                })?;
            Some(validate_link(raw).map_err(PublishError::InvalidRequest)?)
        }
        _ => None,
    };
    let body = match request.media_kind {
        MediaKind::Text => metadata_value(&request.metadata, &["body", "selftext", "text"])
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    };
    let body = validate_selftext(&body).map_err(PublishError::InvalidRequest)?;
    let image = if request.media_kind == MediaKind::Image {
        Some(load_image(client, credentials, request).await?)
    } else {
        None
    };
    let flair_id = validate_optional_text(
        metadata_value(&request.metadata, &["flair_id"]),
        "flair_id",
        100,
    )
    .map_err(PublishError::InvalidRequest)?;
    let flair_text = validate_optional_text(
        metadata_value(&request.metadata, &["flair_text"]),
        "flair_text",
        100,
    )
    .map_err(PublishError::InvalidRequest)?;
    Ok(PreparedPost {
        subreddit,
        title,
        kind: match request.media_kind {
            MediaKind::Text => RedditKind::SelfPost,
            MediaKind::Link => RedditKind::Link,
            MediaKind::Image => RedditKind::Image,
            MediaKind::Video => RedditKind::Link,
        },
        body,
        link,
        image,
        nsfw: metadata_flag(&request.metadata, &["nsfw"]),
        spoiler: metadata_flag(&request.metadata, &["spoiler"]),
        flair_id,
        flair_text,
    })
}

pub(super) fn validate_subreddit_rules(
    about: &RedditSubredditAbout,
    kind: RedditKind,
) -> Result<(), PublishError> {
    let name = &about.display_name;
    if about.user_is_banned.unwrap_or(false) {
        return Err(PublishError::InvalidRequest(format!(
            "reddit account is banned from r/{name}"
        )));
    }
    if let Some(submission_type) = about.submission_type.as_deref() {
        let lowered = submission_type.to_ascii_lowercase();
        if lowered == "self" && kind != RedditKind::SelfPost {
            return Err(PublishError::InvalidRequest(format!(
                "r/{name} only allows text posts"
            )));
        }
        if lowered == "link" && kind == RedditKind::SelfPost {
            return Err(PublishError::InvalidRequest(format!(
                "r/{name} only allows link or media posts"
            )));
        }
    }
    if kind == RedditKind::Image && about.allow_images == Some(false) {
        return Err(PublishError::InvalidRequest(format!(
            "r/{name} does not allow image posts"
        )));
    }
    Ok(())
}
