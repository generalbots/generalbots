//! Discord media, text and MIME validation for the publishing adapter (#4589).
//!
//! All checks run locally before any network call so oversized assets and
//! unsupported media fail explicitly instead of being uploaded to Discord.

use std::collections::BTreeMap;

/// Discord message content ceiling (characters).
pub const MAX_TEXT_CHARS: usize = 2_000;
/// Standard Discord server attachment ceiling (10 MiB).
pub const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
/// Standard Discord server attachment ceiling (10 MiB).
pub const MAX_VIDEO_BYTES: u64 = 10 * 1024 * 1024;
/// Discord renderable image types accepted by this adapter.
pub const IMAGE_MIME_TYPES: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
];
/// Discord renderable video types accepted by this adapter.
pub const VIDEO_MIME_TYPES: &[&str] = &["video/mp4", "video/webm"];

pub fn validate_text(text: &str) -> Result<(), String> {
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(format!(
            "discord message text must be at most {MAX_TEXT_CHARS} characters"
        ));
    }
    if text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err("discord message text must not contain control characters".to_string());
    }
    Ok(())
}

pub fn validate_image_size(size: u64) -> Result<(), String> {
    if size == 0 {
        return Err("discord image asset is empty".to_string());
    }
    if size > MAX_IMAGE_BYTES {
        return Err(format!(
            "discord image exceeds the {MAX_IMAGE_BYTES} byte limit"
        ));
    }
    Ok(())
}

pub fn validate_video_size(size: u64) -> Result<(), String> {
    if size == 0 {
        return Err("discord video asset is empty".to_string());
    }
    if size > MAX_VIDEO_BYTES {
        return Err(format!(
            "discord video exceeds the {MAX_VIDEO_BYTES} byte limit"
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
    let declared = declared.trim().to_ascii_lowercase();
    if declared.is_empty() {
        return Ok(());
    }
    if label == "image" {
        let normalized = normalize_image_mime(&declared);
        if normalized != detected {
            return Err("discord image content does not match the declared MIME type".to_string());
        }
    } else if declared != detected {
        return Err("discord video content does not match the declared MIME type".to_string());
    }
    Ok(())
}

pub fn validate_image_type(
    bytes: &[u8],
    metadata: &BTreeMap<String, String>,
) -> Result<&'static str, String> {
    let detected = image_mime(bytes)
        .ok_or_else(|| "discord image must be PNG, JPEG, GIF or WebP".to_string())?;
    validate_declared(declared_mime(metadata).as_deref(), detected, "image")?;
    Ok(detected)
}

pub fn validate_video_type(
    bytes: &[u8],
    metadata: &BTreeMap<String, String>,
) -> Result<&'static str, String> {
    let detected =
        video_mime(bytes).ok_or_else(|| "discord video must be MP4 or WebM".to_string())?;
    validate_declared(declared_mime(metadata).as_deref(), detected, "video")?;
    Ok(detected)
}

pub fn safe_attachment_filename(raw: Option<&str>, default_base: &str, extension: &str) -> String {
    let source = raw.map(str::trim).filter(|value| !value.is_empty());
    let base = match source {
        Some(value) => value.rsplit(|ch| ch == '/' || ch == '\\').next().unwrap_or(default_base),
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
