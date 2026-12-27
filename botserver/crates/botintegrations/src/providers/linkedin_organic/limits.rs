//! LinkedIn organic text and media validation (#4578).
//!
//! Every limit is enforced locally before any provider call so overlong
//! commentary, unsupported media, oversized assets and overlong videos fail
//! explicitly instead of being rejected after an upload starts.

use std::collections::BTreeMap;

pub const MAX_TEXT_CHARS: usize = 3_000;
pub const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_VIDEO_BYTES: u64 = 5 * 1024 * 1024 * 1024;
pub const MAX_VIDEO_DURATION_SECS: u64 = 900;
pub const MAX_ALT_TEXT_CHARS: usize = 300;
pub const IMAGE_MIME_TYPES: &[&str] = &["image/png", "image/jpeg", "image/gif"];
pub const VIDEO_MIME_TYPES: &[&str] = &["video/mp4"];

pub fn validate_text(text: &str) -> Result<(), String> {
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(format!(
            "linkedin_organic commentary must be at most {MAX_TEXT_CHARS} characters"
        ));
    }
    if text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err("linkedin_organic commentary must not contain control characters".to_string());
    }
    Ok(())
}

pub fn validate_image_size(size: u64) -> Result<(), String> {
    if size == 0 {
        return Err("linkedin_organic image asset is empty".to_string());
    }
    if size > MAX_IMAGE_BYTES {
        return Err(format!(
            "linkedin_organic image exceeds the {MAX_IMAGE_BYTES} byte limit"
        ));
    }
    Ok(())
}

pub fn validate_video_size(size: u64) -> Result<(), String> {
    if size == 0 {
        return Err("linkedin_organic video asset is empty".to_string());
    }
    if size > MAX_VIDEO_BYTES {
        return Err(format!(
            "linkedin_organic video exceeds the {MAX_VIDEO_BYTES} byte limit"
        ));
    }
    Ok(())
}

pub fn validate_video_duration(duration_secs: u64) -> Result<(), String> {
    if duration_secs > MAX_VIDEO_DURATION_SECS {
        return Err(format!(
            "linkedin_organic video duration exceeds the {MAX_VIDEO_DURATION_SECS} second limit"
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

pub fn video_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 12 && bytes.get(4..8).is_some_and(|chunk| chunk == b"ftyp") {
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

fn normalize_image_mime(value: &str) -> &str {
    match value {
        "image/jpg" | "image/pjpeg" => "image/jpeg",
        other => other,
    }
}

fn validate_declared(
    declared: Option<&str>,
    detected: &str,
    normalize_image: bool,
    label: &str,
) -> Result<(), String> {
    let Some(declared) = declared else {
        return Ok(());
    };
    let declared = declared.trim().to_ascii_lowercase();
    if declared.is_empty() {
        return Ok(());
    }
    let normalized = if normalize_image {
        normalize_image_mime(&declared)
    } else {
        declared.as_str()
    };
    if normalized != detected {
        return Err(format!(
            "linkedin_organic {label} content does not match the declared MIME type"
        ));
    }
    Ok(())
}

pub fn validate_image_type(
    bytes: &[u8],
    metadata: &BTreeMap<String, String>,
) -> Result<&'static str, String> {
    let detected = image_mime(bytes)
        .ok_or_else(|| "linkedin_organic image must be PNG, JPEG or GIF".to_string())?;
    validate_declared(declared_mime(metadata).as_deref(), detected, true, "image")?;
    Ok(detected)
}

pub fn validate_video_type(
    bytes: &[u8],
    metadata: &BTreeMap<String, String>,
) -> Result<&'static str, String> {
    let detected =
        video_mime(bytes).ok_or_else(|| "linkedin_organic video must be an MP4 file".to_string())?;
    validate_declared(declared_mime(metadata).as_deref(), detected, false, "video")?;
    Ok(detected)
}

pub fn metadata_u64(metadata: &BTreeMap<String, String>, keys: &[&str]) -> Option<u64> {
    keys.iter()
        .find_map(|key| metadata.get(*key))
        .and_then(|value| value.trim().parse::<u64>().ok())
}

pub fn safe_attachment_filename(raw: Option<&str>, default_base: &str, extension: &str) -> String {
    let source = raw.map(str::trim).filter(|value| !value.is_empty());
    let base = match source {
        Some(value) => value.rsplit(['/', '\\']).next().unwrap_or(default_base),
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

fn read_be_u32(data: &[u8], offset: usize) -> Option<u32> {
    let slice = data.get(offset..offset.checked_add(4)?)?;
    let mut bytes = [0u8; 4];
    bytes.copy_from_slice(slice);
    Some(u32::from_be_bytes(bytes))
}

fn read_be_u64(data: &[u8], offset: usize) -> Option<u64> {
    let slice = data.get(offset..offset.checked_add(8)?)?;
    let mut bytes = [0u8; 8];
    bytes.copy_from_slice(slice);
    Some(u64::from_be_bytes(bytes))
}

fn find_mp4_child<'a>(data: &'a [u8], target: &[u8; 4]) -> Option<&'a [u8]> {
    let mut offset = 0usize;
    while offset.checked_add(8)? <= data.len() {
        let size32 = read_be_u32(data, offset)? as u64;
        let kind = data.get(offset.checked_add(4)?..offset.checked_add(8)?)?;
        let (header, size) = if size32 == 1 {
            (16usize, read_be_u64(data, offset.checked_add(8)?)?)
        } else {
            (8usize, size32)
        };
        if size < header as u64 {
            return None;
        }
        let end = offset.checked_add(usize::try_from(size).ok()?)?;
        if end > data.len() {
            break;
        }
        if kind == &target[..] {
            return data.get(offset.checked_add(header)?..end);
        }
        offset = end;
    }
    None
}

/// Reads the `mvhd` duration in seconds from an MP4 buffer when present.
pub fn parse_mp4_duration_secs(bytes: &[u8]) -> Option<u64> {
    let moov = find_mp4_child(bytes, b"moov")?;
    let mvhd = find_mp4_child(moov, b"mvhd")?;
    let version = *mvhd.first()?;
    let (timescale, duration) = if version == 1 {
        (u64::from(read_be_u32(mvhd, 20)?), read_be_u64(mvhd, 24)?)
    } else {
        (
            u64::from(read_be_u32(mvhd, 12)?),
            u64::from(read_be_u32(mvhd, 16)?),
        )
    };
    if timescale == 0 {
        return None;
    }
    Some(duration.saturating_add(timescale.saturating_sub(1)) / timescale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_and_video_headers_are_detected() {
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        assert_eq!(image_mime(&png), Some("image/png"));
        let mut mp4 = vec![0u8; 16];
        mp4[4..8].copy_from_slice(b"ftyp");
        assert_eq!(video_mime(&mp4), Some("video/mp4"));
        assert!(validate_text(&"x".repeat(MAX_TEXT_CHARS)).is_ok());
        assert!(validate_text(&"x".repeat(MAX_TEXT_CHARS + 1)).is_err());
        assert!(validate_video_duration(MAX_VIDEO_DURATION_SECS + 1).is_err());
    }
}
