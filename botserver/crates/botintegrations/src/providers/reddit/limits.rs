//! Reddit capability, text, subreddit and image validation (#4588).
//!
//! All checks run locally before any network call so unsupported media,
//! invalid subreddit/title values, oversize images and invalid user agents
//! fail explicitly instead of being uploaded and rejected asynchronously by
//! Reddit.

use std::collections::BTreeMap;

use crate::publishing::{MediaKind, ProviderCapability, ProviderId};

pub const PROVIDER_ID: &str = "reddit";
pub const DEFAULT_USER_AGENT: &str =
    "generalbots-reddit-publisher/1.0 (+https://general-bots.org)";
/// OAuth scopes for identity verification, subreddit discovery, reads and
/// text/link/image submissions.
pub const REDDIT_SCOPES: &[&str] = &["identity", "read", "submit", "mysubreddits"];
/// Reddit post title ceiling.
pub const MAX_TITLE_CHARS: usize = 300;
/// Self-post body ceiling.
pub const MAX_BODY_CHARS: usize = 40_000;
/// Reddit native image upload ceiling (20 MiB).
pub const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
/// Maximum accepted link URL length.
pub const MAX_URL_LEN: usize = 2_048;
/// Maximum subreddit name length.
pub const MAX_SUBREDDIT_LEN: usize = 21;
/// Minimum subreddit name length.
pub const MIN_SUBREDDIT_LEN: usize = 3;
/// Reddit native media hosting renders PNG, JPEG and GIF images.
pub const IMAGE_MIME_TYPES: &[&str] = &["image/png", "image/jpeg", "image/gif"];
/// Explicit user-facing rejection for video uploads; Reddit has no documented
/// public API for native video uploads (the internal media service is not an
/// official API path).
pub const VIDEO_UNSUPPORTED_MESSAGE: &str =
    "reddit video publishing is not supported by the official Reddit API; publish a link post or upload the video in Reddit";

pub fn reddit_capability() -> ProviderCapability {
    ProviderCapability {
        provider_id: ProviderId::builtin(PROVIDER_ID),
        display_name: "Reddit".to_string(),
        supports_text: true,
        supports_image: true,
        supports_video: false,
        supports_link: true,
        max_bytes: MAX_IMAGE_BYTES,
        max_caption_chars: MAX_TITLE_CHARS,
        max_text_chars: 0,
        async_publish: false,
        auth_kind: "oauth2".to_string(),
        scopes: REDDIT_SCOPES.iter().map(|scope| (*scope).to_string()).collect(),
        token_refresh: true,
        requires_connection: true,
        account_selection: vec!["subreddit".to_string()],
        max_image_bytes: MAX_IMAGE_BYTES,
        max_video_bytes: 0,
        max_video_duration_secs: 0,
        min_image_aspect_ratio_milli: 0,
        max_image_aspect_ratio_milli: 0,
        image_mime_types: IMAGE_MIME_TYPES.iter().map(|mime| (*mime).to_string()).collect(),
        video_mime_types: Vec::new(),
        max_attachments: 1,
    }
}

/// Explicit media capability check independent of the shared matrix.
pub fn ensure_media_supported(kind: MediaKind) -> Result<(), String> {
    match kind {
        MediaKind::Text | MediaKind::Link | MediaKind::Image => Ok(()),
        MediaKind::Video => Err(VIDEO_UNSUPPORTED_MESSAGE.to_string()),
    }
}

pub fn validate_user_agent(raw: &str) -> Result<String, String> {
    botchannels::reddit::validate_user_agent(raw)
}

pub fn resolve_user_agent(raw: Option<&str>) -> Result<String, String> {
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => validate_user_agent(value),
        None => validate_user_agent(DEFAULT_USER_AGENT),
    }
}

pub fn normalize_subreddit_name(raw: &str) -> Result<String, String> {
    botchannels::reddit::normalize_subreddit_name(raw)
        .map_err(|error| format!("invalid reddit publish: {error}"))
}

pub fn validate_title(raw: &str) -> Result<String, String> {
    let title = raw.trim();
    if title.is_empty() {
        return Err("reddit post title is required".to_string());
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(format!(
            "reddit post title must be at most {MAX_TITLE_CHARS} characters"
        ));
    }
    if title.chars().any(|ch| ch.is_control()) {
        return Err("reddit post title must not contain control characters".to_string());
    }
    Ok(title.to_string())
}

pub fn validate_selftext(raw: &str) -> Result<String, String> {
    if raw.chars().count() > MAX_BODY_CHARS {
        return Err(format!(
            "reddit self post text must be at most {MAX_BODY_CHARS} characters"
        ));
    }
    if raw
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err("reddit self post text must not contain control characters".to_string());
    }
    Ok(raw.to_string())
}

pub fn validate_link(raw: &str) -> Result<String, String> {
    let link = raw.trim();
    if link.is_empty() {
        return Err("reddit link post requires a URL".to_string());
    }
    if link.len() > MAX_URL_LEN {
        return Err(format!(
            "reddit link URL must be at most {MAX_URL_LEN} characters"
        ));
    }
    let parsed = reqwest::Url::parse(link)
        .map_err(|_| "reddit link URL must be an absolute http(s) URL".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("reddit link URL must be an absolute http(s) URL".to_string());
    }
    if link.chars().any(|ch| ch.is_control()) {
        return Err("reddit link URL must not contain control characters".to_string());
    }
    Ok(link.to_string())
}

pub fn validate_optional_text(
    raw: Option<&str>,
    field: &str,
    max_chars: usize,
) -> Result<Option<String>, String> {
    let Some(value) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    if value.chars().count() > max_chars {
        return Err(format!(
            "reddit {field} must be at most {max_chars} characters"
        ));
    }
    if value.chars().any(char::is_control) {
        return Err(format!(
            "reddit {field} must not contain control characters"
        ));
    }
    Ok(Some(value.to_string()))
}

pub fn metadata_value<'a>(
    metadata: &'a BTreeMap<String, String>,
    keys: &[&str],
) -> Option<&'a str> {
    keys.iter()
        .find_map(|key| metadata.get(*key))
        .map(String::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

pub fn metadata_flag(metadata: &BTreeMap<String, String>, keys: &[&str]) -> bool {
    metadata_value(metadata, keys)
        .map(|value| {
            matches!(
                value.to_ascii_lowercase().as_str(),
                "true" | "1" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

pub fn validate_image_size(size: u64) -> Result<(), String> {
    if size == 0 {
        return Err("reddit image asset is empty".to_string());
    }
    if size > MAX_IMAGE_BYTES {
        return Err(format!(
            "reddit image exceeds the {MAX_IMAGE_BYTES} byte limit"
        ));
    }
    Ok(())
}

pub fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    None
}

fn declared_mime(metadata: &BTreeMap<String, String>) -> Option<String> {
    metadata_value(metadata, &["mime_type", "mime"])
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
}

pub fn validate_image_type(
    bytes: &[u8],
    metadata: &BTreeMap<String, String>,
) -> Result<&'static str, String> {
    let detected = image_mime(bytes)
        .ok_or_else(|| "reddit image must be PNG, JPEG or GIF".to_string())?;
    if let Some(declared) = declared_mime(metadata) {
        let normalized = if declared == "image/jpg" {
            "image/jpeg".to_string()
        } else {
            declared
        };
        if normalized.as_str() != detected {
            return Err("reddit image content does not match the declared MIME type".to_string());
        }
    }
    Ok(detected)
}

pub fn safe_image_filename(raw: Option<&str>, mime: &str) -> String {
    let extension = match mime {
        "image/png" => "png",
        "image/gif" => "gif",
        "image/jpeg" => "jpg",
        _ => "bin",
    };
    let base = raw
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|value| value.rsplit(|ch| ch == '/' || ch == '\\').next())
        .unwrap_or("image");
    let cleaned: String = base
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
        .take(120)
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return format!("image.{extension}");
    }
    if cleaned.contains('.') {
        cleaned
    } else {
        format!("{cleaned}.{extension}")
    }
}
