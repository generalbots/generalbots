//! Telegram media, text and MIME validation for the publishing adapter (#4582).
//!
//! All checks run locally before any network call so oversized assets and
//! unsupported media fail explicitly instead of being uploaded to Telegram.

use std::collections::BTreeMap;

use botchannels::telegram::{
    TELEGRAM_MAX_CAPTION_CHARS, TELEGRAM_MAX_IMAGE_BYTES, TELEGRAM_MAX_TEXT_CHARS,
    TELEGRAM_MAX_VIDEO_BYTES,
};

/// `sendMessage` text ceiling (characters).
pub const MAX_TEXT_CHARS: usize = TELEGRAM_MAX_TEXT_CHARS;
/// `sendPhoto` and `sendVideo` caption ceiling (characters).
pub const MAX_CAPTION_CHARS: usize = TELEGRAM_MAX_CAPTION_CHARS;
/// Telegram photo upload ceiling (10 MiB).
pub const MAX_IMAGE_BYTES: u64 = TELEGRAM_MAX_IMAGE_BYTES;
/// Telegram video upload ceiling (50 MiB).
pub const MAX_VIDEO_BYTES: u64 = TELEGRAM_MAX_VIDEO_BYTES;
/// Image types accepted by `sendPhoto`.
pub const IMAGE_MIME_TYPES: &[&str] = &["image/jpeg", "image/png"];
/// Video types accepted by `sendVideo` (Telegram clients play MP4).
pub const VIDEO_MIME_TYPES: &[&str] = &["video/mp4"];

fn clean_text(text: &str, max_chars: usize, label: &str) -> Result<(), String> {
    let count = text.chars().count();
    if count > max_chars {
        return Err(format!("{label} must be at most {max_chars} characters"));
    }
    if text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err(format!("{label} must not contain control characters"));
    }
    Ok(())
}

pub fn validate_text(text: &str) -> Result<(), String> {
    clean_text(text, MAX_TEXT_CHARS, "telegram message text")
}

pub fn validate_caption(caption: &str) -> Result<(), String> {
    clean_text(caption, MAX_CAPTION_CHARS, "telegram media caption")
}

pub fn validate_image_size(size: u64) -> Result<(), String> {
    if size == 0 {
        return Err("telegram image asset is empty".to_string());
    }
    if size > MAX_IMAGE_BYTES {
        return Err(format!(
            "telegram image exceeds the {MAX_IMAGE_BYTES} byte limit"
        ));
    }
    Ok(())
}

pub fn validate_video_size(size: u64) -> Result<(), String> {
    if size == 0 {
        return Err("telegram video asset is empty".to_string());
    }
    if size > MAX_VIDEO_BYTES {
        return Err(format!(
            "telegram video exceeds the {MAX_VIDEO_BYTES} byte limit"
        ));
    }
    Ok(())
}

pub fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    None
}

pub fn video_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 8 && bytes.get(4..8).is_some_and(|chunk| chunk == &b"ftyp"[..]) {
        return Some("video/mp4");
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

fn normalize_declared(declared: &str) -> &str {
    match declared {
        "image/jpg" => "image/jpeg",
        other => other,
    }
}

fn check_declared(declared: Option<&str>, detected: &str, label: &str) -> Result<(), String> {
    let Some(declared) = declared else {
        return Ok(());
    };
    let declared = declared.trim().to_ascii_lowercase();
    if declared.is_empty() {
        return Ok(());
    }
    let normalized = if label == "image" {
        normalize_declared(&declared)
    } else {
        declared.as_str()
    };
    if normalized != detected {
        return Err(format!(
            "telegram {label} content does not match the declared MIME type"
        ));
    }
    Ok(())
}

pub fn validate_image_type(
    bytes: &[u8],
    metadata: &BTreeMap<String, String>,
) -> Result<&'static str, String> {
    let detected = image_mime(bytes)
        .ok_or_else(|| "telegram image must be PNG or JPEG".to_string())?;
    check_declared(declared_mime(metadata).as_deref(), detected, "image")?;
    Ok(detected)
}

pub fn validate_video_type(
    bytes: &[u8],
    metadata: &BTreeMap<String, String>,
) -> Result<&'static str, String> {
    let detected =
        video_mime(bytes).ok_or_else(|| "telegram video must be MP4".to_string())?;
    check_declared(declared_mime(metadata).as_deref(), detected, "video")?;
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
