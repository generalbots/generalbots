//! Mastodon text, status option and media validation for publishing (#4587).
//!
//! All checks run locally before any network call so oversized assets,
//! unsupported media types, overlong statuses and invalid visibility values
//! fail explicitly instead of being uploaded and rejected asynchronously.

use std::collections::BTreeMap;

/// Mastodon default status character ceiling.
pub const MAX_TEXT_CHARS: usize = 500;
/// Spoiler text ceiling enforced before publishing.
pub const MAX_SPOILER_CHARS: usize = 500;
/// Media description (alt text) ceiling kept within metadata value bounds.
pub const MAX_ALT_CHARS: usize = 512;
/// Mastodon default image attachment ceiling (16 MiB).
pub const MAX_IMAGE_BYTES: u64 = 16 * 1024 * 1024;
/// Mastodon default video attachment ceiling (16 MiB).
pub const MAX_VIDEO_BYTES: u64 = 16 * 1024 * 1024;
/// Image types Mastodon renders natively.
pub const IMAGE_MIME_TYPES: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
];
/// Video types accepted by the media upload API.
pub const VIDEO_MIME_TYPES: &[&str] = &["video/mp4", "video/webm", "video/quicktime"];
const ALLOWED_VISIBILITIES: &[&str] = &["public", "unlisted", "private", "direct"];

pub fn validate_text(text: &str) -> Result<(), String> {
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(format!(
            "mastodon status text must be at most {MAX_TEXT_CHARS} characters"
        ));
    }
    if text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err("mastodon status text must not contain control characters".to_string());
    }
    Ok(())
}

pub fn validate_spoiler_text(text: &str) -> Result<(), String> {
    if text.chars().count() > MAX_SPOILER_CHARS {
        return Err(format!(
            "mastodon spoiler text must be at most {MAX_SPOILER_CHARS} characters"
        ));
    }
    if text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err("mastodon spoiler text must not contain control characters".to_string());
    }
    Ok(())
}

pub fn validate_visibility(raw: Option<&str>) -> Result<String, String> {
    let Some(value) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok("public".to_string());
    };
    let lowered = value.to_ascii_lowercase();
    if !ALLOWED_VISIBILITIES.contains(&lowered.as_str()) {
        return Err(
            "mastodon visibility must be public, unlisted, private or direct".to_string(),
        );
    }
    Ok(lowered)
}

pub fn validate_language(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(value) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if value.len() > 16
        || !value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return Err("mastodon language must be a short ISO language code".to_string());
    }
    Ok(Some(value.to_ascii_lowercase()))
}

pub fn validate_alt_text(text: &str) -> Result<(), String> {
    if text.chars().count() > MAX_ALT_CHARS {
        return Err(format!(
            "mastodon media description must be at most {MAX_ALT_CHARS} characters"
        ));
    }
    if text.chars().any(char::is_control) {
        return Err("mastodon media description must not contain control characters".to_string());
    }
    Ok(())
}

pub fn metadata_flag(metadata: &BTreeMap<String, String>, keys: &[&str]) -> bool {
    keys.iter()
        .find_map(|key| metadata.get(*key))
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "true" | "1" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

pub fn validate_image_size(size: u64) -> Result<(), String> {
    if size == 0 {
        return Err("mastodon image asset is empty".to_string());
    }
    if size > MAX_IMAGE_BYTES {
        return Err(format!(
            "mastodon image exceeds the {MAX_IMAGE_BYTES} byte limit"
        ));
    }
    Ok(())
}

pub fn validate_video_size(size: u64) -> Result<(), String> {
    if size == 0 {
        return Err("mastodon video asset is empty".to_string());
    }
    if size > MAX_VIDEO_BYTES {
        return Err(format!(
            "mastodon video exceeds the {MAX_VIDEO_BYTES} byte limit"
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
    if bytes.starts_with(b"RIFF")
        && bytes
            .get(8..12)
            .is_some_and(|chunk| chunk == &b"WEBP"[..])
    {
        return Some("image/webp");
    }
    None
}

pub fn video_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 12
        && bytes
            .get(4..8)
            .is_some_and(|chunk| chunk == &b"ftyp"[..])
    {
        if bytes.get(8..12).is_some_and(|brand| brand == &b"qt  "[..]) {
            return Some("video/quicktime");
        }
        return Some("video/mp4");
    }
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some("video/webm");
    }
    None
}

fn declared_mime(metadata: &BTreeMap<String, String>) -> Option<String> {
    metadata
        .get("mime_type")
        .or_else(|| metadata.get("mime"))
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
}

fn normalize_image_mime(value: &str) -> &str {
    match value {
        "image/jpg" => "image/jpeg",
        other => other,
    }
}

fn validate_declared(declared: Option<&str>, detected: &str, label: &str) -> Result<(), String> {
    let Some(declared) = declared else {
        return Ok(());
    };
    let normalized = if label == "image" {
        normalize_image_mime(declared)
    } else {
        declared
    };
    if normalized != detected {
        return Err(format!(
            "mastodon {label} content does not match the declared MIME type"
        ));
    }
    Ok(())
}

pub fn validate_image_type(
    bytes: &[u8],
    metadata: &BTreeMap<String, String>,
) -> Result<&'static str, String> {
    let detected = image_mime(bytes)
        .ok_or_else(|| "mastodon image must be PNG, JPEG, GIF or WebP".to_string())?;
    validate_declared(declared_mime(metadata).as_deref(), detected, "image")?;
    Ok(detected)
}

pub fn validate_video_type(
    bytes: &[u8],
    metadata: &BTreeMap<String, String>,
) -> Result<&'static str, String> {
    let detected = video_mime(bytes)
        .ok_or_else(|| "mastodon video must be MP4, WebM or QuickTime".to_string())?;
    validate_declared(declared_mime(metadata).as_deref(), detected, "video")?;
    Ok(detected)
}

pub fn validate_resource_id(raw: &str, field: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return Err(format!("mastodon {field} must be a short alphanumeric id"));
    }
    Ok(trimmed.to_string())
}

pub fn safe_filename(raw: Option<&str>, default_base: &str, extension: &str) -> String {
    let source = raw.map(str::trim).filter(|value| !value.is_empty());
    let base = match source {
        Some(value) => value
            .rsplit(|ch| ch == '/' || ch == '\\')
            .next()
            .unwrap_or(default_base),
        None => default_base,
    };
    let cleaned: String = base
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
        .take(120)
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return format!("{default_base}.{extension}");
    }
    if cleaned.contains('.') {
        cleaned
    } else {
        format!("{cleaned}.{extension}")
    }
}
