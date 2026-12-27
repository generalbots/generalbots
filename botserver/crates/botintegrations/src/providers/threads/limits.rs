//! Threads media, text, size and aspect-ratio validation (#4579).
//!
//! All checks run locally before any provider request so unsupported
//! combinations (GIF/WebP, WebM, oversize media, bad dimensions/aspect ratio,
//! overlong video) fail explicitly instead of being rejected asynchronously.

use std::collections::BTreeMap;

/// Threads text post ceiling in characters.
pub const MAX_TEXT_CHARS: usize = 500;
/// Threads image ceiling (8 MiB).
pub const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;
/// Threads video ceiling (1 GiB).
pub const MAX_VIDEO_BYTES: u64 = 1024 * 1024 * 1024;
/// Threads video duration ceiling (5 minutes).
pub const MAX_VIDEO_DURATION_SECS: u64 = 300;
/// Accepted Threads image MIME types.
pub const IMAGE_MIME_TYPES: &[&str] = &["image/jpeg", "image/png"];
/// Accepted Threads video MIME types.
pub const VIDEO_MIME_TYPES: &[&str] = &["video/mp4", "video/quicktime"];
/// Image dimension and aspect bounds derived from the Threads media specs.
pub const MIN_IMAGE_WIDTH: u32 = 320;
pub const MIN_IMAGE_HEIGHT: u32 = 320;
pub const MAX_IMAGE_WIDTH: u32 = 1440;
pub const MAX_IMAGE_HEIGHT: u32 = 1800;
/// Aspect ratio bounds (width / height) in thousandths.
pub const MIN_ASPECT_RATIO_MILLI: u32 = 177;
pub const MAX_ASPECT_RATIO_MILLI: u32 = 4500;
const MIN_VIDEO_SIDE: u32 = 500;
const MAX_VIDEO_SIDE: u32 = 1920;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageDimensions {
    pub width: u32,
    pub height: u32,
}

pub fn metadata_u64(metadata: &BTreeMap<String, String>, keys: &[&str]) -> Option<u64> {
    keys.iter()
        .find_map(|key| metadata.get(*key))
        .and_then(|value| value.trim().parse::<u64>().ok())
}

pub fn validate_text(text: &str) -> Result<(), String> {
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(format!(
            "threads text must be at most {MAX_TEXT_CHARS} characters"
        ));
    }
    if text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err("threads text must not contain control characters".to_string());
    }
    Ok(())
}

pub fn validate_image_size(size: u64) -> Result<(), String> {
    if size == 0 {
        return Err("threads image asset is empty".to_string());
    }
    if size > MAX_IMAGE_BYTES {
        return Err(format!(
            "threads image exceeds the {MAX_IMAGE_BYTES} byte limit"
        ));
    }
    Ok(())
}

pub fn validate_video_size(size: u64) -> Result<(), String> {
    if size == 0 {
        return Err("threads video asset is empty".to_string());
    }
    if size > MAX_VIDEO_BYTES {
        return Err(format!(
            "threads video exceeds the {MAX_VIDEO_BYTES} byte limit"
        ));
    }
    Ok(())
}

fn read_be_u16(data: &[u8], offset: usize) -> Option<u16> {
    let slice = data.get(offset..offset.checked_add(2)?)?;
    let mut bytes = [0u8; 2];
    bytes.copy_from_slice(slice);
    Some(u16::from_be_bytes(bytes))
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

fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    None
}

fn jpeg_dimensions(bytes: &[u8]) -> Option<ImageDimensions> {
    let mut index = 2usize;
    while index.checked_add(4)? <= bytes.len() {
        if bytes.get(index) != Some(&0xFF) {
            index = index.checked_add(1)?;
            continue;
        }
        let mut marker = *bytes.get(index.checked_add(1)?)?;
        while marker == 0xFF {
            index = index.checked_add(1)?;
            marker = *bytes.get(index.checked_add(1)?)?;
        }
        if marker == 0xD8 || marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            index = index.checked_add(2)?;
            continue;
        }
        if marker == 0xD9 || marker == 0xDA {
            return None;
        }
        let length = read_be_u16(bytes, index.checked_add(2)?)? as usize;
        if length < 2 {
            return None;
        }
        let is_sof = matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        );
        if is_sof {
            let height = read_be_u16(bytes, index.checked_add(5)?)? as u32;
            let width = read_be_u16(bytes, index.checked_add(7)?)? as u32;
            return Some(ImageDimensions { width, height });
        }
        index = index.checked_add(2)?.checked_add(length)?;
    }
    None
}

/// Reads dimensions from PNG/JPEG headers without decoding pixels.
pub fn parse_image_dimensions(bytes: &[u8]) -> Option<ImageDimensions> {
    match image_mime(bytes)? {
        "image/png" => {
            if bytes
                .get(12..16)
                .is_some_and(|chunk| chunk == &b"IHDR"[..])
            {
                return Some(ImageDimensions {
                    width: read_be_u32(bytes, 16)?,
                    height: read_be_u32(bytes, 20)?,
                });
            }
            None
        }
        "image/jpeg" => jpeg_dimensions(bytes),
        _ => None,
    }
}

pub fn validate_aspect_ratio(width: u32, height: u32, label: &str) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err(format!("{label} dimensions must be greater than zero"));
    }
    let scaled_width = u64::from(width).saturating_mul(1_000);
    let min = u64::from(height).saturating_mul(u64::from(MIN_ASPECT_RATIO_MILLI));
    let max = u64::from(height).saturating_mul(u64::from(MAX_ASPECT_RATIO_MILLI));
    if scaled_width < min || scaled_width > max {
        return Err(format!(
            "{label} aspect ratio must be between 0.177 and 4.5"
        ));
    }
    Ok(())
}

pub fn validate_image_dimensions(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err("threads image dimensions must be greater than zero".to_string());
    }
    if width < MIN_IMAGE_WIDTH || height < MIN_IMAGE_HEIGHT {
        return Err(format!(
            "threads image dimensions must be at least {MIN_IMAGE_WIDTH}x{MIN_IMAGE_HEIGHT}"
        ));
    }
    if width > MAX_IMAGE_WIDTH || height > MAX_IMAGE_HEIGHT {
        return Err(format!(
            "threads image dimensions must be at most {MAX_IMAGE_WIDTH}x{MAX_IMAGE_HEIGHT}"
        ));
    }
    Ok(())
}

fn declared_mime(metadata: &BTreeMap<String, String>) -> Option<String> {
    metadata
        .get("mime_type")
        .or_else(|| metadata.get("mime"))
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
}

fn normalize_declared_image_mime(value: &str) -> &str {
    match value {
        "image/jpg" => "image/jpeg",
        other => other,
    }
}

fn normalize_declared_video_mime(value: &str) -> &str {
    match value {
        "video/mov" | "video/x-quicktime" | "video/quicktime" => "video/quicktime",
        other => other,
    }
}

pub fn validate_image(
    bytes: &[u8],
    metadata: &BTreeMap<String, String>,
) -> Result<&'static str, String> {
    let detected = image_mime(bytes)
        .ok_or_else(|| "threads image must be JPEG or PNG".to_string())?;
    if let Some(declared) = declared_mime(metadata) {
        if normalize_declared_image_mime(&declared) != detected {
            return Err(
                "threads image content does not match the declared MIME type".to_string(),
            );
        }
    }
    let (width, height) = match parse_image_dimensions(bytes) {
        Some(dims) => (dims.width, dims.height),
        None => {
            let width = metadata_u64(metadata, &["width"])
                .and_then(|value| u32::try_from(value).ok())
                .unwrap_or(0);
            let height = metadata_u64(metadata, &["height"])
                .and_then(|value| u32::try_from(value).ok())
                .unwrap_or(0);
            (width, height)
        }
    };
    if width == 0 || height == 0 {
        return Err("threads image dimensions could not be determined".to_string());
    }
    validate_image_dimensions(width, height)?;
    validate_aspect_ratio(width, height, "threads image")?;
    Ok(detected)
}

fn video_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 12 {
        return None;
    }
    if !bytes
        .get(4..8)
        .is_some_and(|chunk| chunk == &b"ftyp"[..])
    {
        return None;
    }
    let brand = bytes.get(8..12)?;
    if brand == &b"qt  "[..] {
        Some("video/quicktime")
    } else {
        Some("video/mp4")
    }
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

/// Reads the `mvhd` duration in seconds from an MP4/MOV buffer when present.
pub fn parse_mp4_duration_secs(bytes: &[u8]) -> Option<u64> {
    let moov = find_mp4_child(bytes, b"moov")?;
    let mvhd = find_mp4_child(moov, b"mvhd")?;
    let version = *mvhd.first()?;
    let (timescale, duration) = if version == 1 {
        (
            u64::from(read_be_u32(mvhd, 20)?),
            read_be_u64(mvhd, 24)?,
        )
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

pub fn validate_video(
    bytes: &[u8],
    metadata: &BTreeMap<String, String>,
) -> Result<&'static str, String> {
    let detected = video_mime(bytes)
        .ok_or_else(|| "threads video must be MP4 or MOV".to_string())?;
    if let Some(declared) = declared_mime(metadata) {
        if normalize_declared_video_mime(&declared) != detected {
            return Err(
                "threads video content does not match the declared MIME type".to_string(),
            );
        }
    }
    let duration = metadata_u64(metadata, &["duration_secs", "duration_seconds"])
        .or_else(|| parse_mp4_duration_secs(bytes))
        .ok_or_else(|| "threads video duration could not be determined".to_string())?;
    if duration > MAX_VIDEO_DURATION_SECS {
        return Err(format!(
            "threads video duration exceeds the {MAX_VIDEO_DURATION_SECS} second limit"
        ));
    }
    let width = metadata_u64(metadata, &["width"])
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0);
    let height = metadata_u64(metadata, &["height"])
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0);
    if let (Some(width), Some(height)) = (width, height) {
        if width < MIN_VIDEO_SIDE || height < MIN_VIDEO_SIDE {
            return Err(format!(
                "threads video dimensions must be at least {MIN_VIDEO_SIDE}x{MIN_VIDEO_SIDE}"
            ));
        }
        if width > MAX_VIDEO_SIDE || height > MAX_VIDEO_SIDE {
            return Err(format!(
                "threads video dimensions must be at most {MAX_VIDEO_SIDE}x{MAX_VIDEO_SIDE}"
            ));
        }
        validate_aspect_ratio(width, height, "threads video")?;
    }
    Ok(detected)
}
