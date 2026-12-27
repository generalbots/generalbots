//! AT Protocol media, text and facet validation for Bluesky (#4581).
//!
//! All checks run locally before any network call so oversize assets, invalid
//! aspect ratios and overlong video jobs fail explicitly instead of being
//! uploaded and rejected asynchronously by the provider.

use std::collections::BTreeMap;

use serde_json::{json, Value};

/// Bluesky post text ceiling (characters/code points).
pub const MAX_TEXT_CHARS: usize = 300;
/// Bluesky post text byte ceiling.
pub const MAX_TEXT_BYTES: usize = 3_000;
/// Maximum images in one `app.bsky.embed.images` post.
pub const MAX_IMAGES_PER_POST: usize = 4;
/// Per-image blob ceiling documented by Bluesky.
pub const MAX_IMAGE_BYTES: u64 = 1_000_000;
/// MP4 blob ceiling from the `app.bsky.embed.video` lexicon.
pub const MAX_VIDEO_BYTES: u64 = 300_000_000;
/// Video duration ceiling enforced by the Bluesky video service.
pub const MAX_VIDEO_DURATION_SECS: u64 = 180;
/// Aspect ratio bounds (width / height) in thousandths: 0.05 ..= 20.
pub const MIN_ASPECT_RATIO_MILLI: u32 = 50;
pub const MAX_ASPECT_RATIO_MILLI: u32 = 20_000;
const MAX_URL_LEN: usize = 2_048;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageDimensions {
    pub width: u32,
    pub height: u32,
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

fn read_be_u16(data: &[u8], offset: usize) -> Option<u16> {
    let slice = data.get(offset..offset.checked_add(2)?)?;
    let mut bytes = [0u8; 2];
    bytes.copy_from_slice(slice);
    Some(u16::from_be_bytes(bytes))
}

fn read_le_u16(data: &[u8], offset: usize) -> Option<u16> {
    let slice = data.get(offset..offset.checked_add(2)?)?;
    let mut bytes = [0u8; 2];
    bytes.copy_from_slice(slice);
    Some(u16::from_le_bytes(bytes))
}

fn read_le_u24(data: &[u8], offset: usize) -> Option<u32> {
    let high = *data.get(offset)? as u32;
    let middle = *data.get(offset.checked_add(1)?)? as u32;
    let low = *data.get(offset.checked_add(2)?)? as u32;
    Some(high | (middle << 8) | (low << 16))
}

pub fn validate_text(text: &str) -> Result<(), String> {
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(format!(
            "bluesky text must be at most {MAX_TEXT_CHARS} characters"
        ));
    }
    if text.len() > MAX_TEXT_BYTES {
        return Err(format!(
            "bluesky text must be at most {MAX_TEXT_BYTES} bytes"
        ));
    }
    if text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err("bluesky text must not contain control characters".to_string());
    }
    Ok(())
}

fn facet_link(start: usize, end: usize, uri: &str) -> Value {
    json!({
        "$type": "app.bsky.richtext.facet",
        "index": { "byteStart": start, "byteEnd": end },
        "features": [{
            "$type": "app.bsky.richtext.facet#link",
            "uri": uri
        }]
    })
}

fn facet_tag(start: usize, end: usize, tag: &str) -> Value {
    json!({
        "$type": "app.bsky.richtext.facet",
        "index": { "byteStart": start, "byteEnd": end },
        "features": [{
            "$type": "app.bsky.richtext.facet#tag",
            "tag": tag
        }]
    })
}

fn next_link(text: &str, from: usize) -> Option<(usize, usize, String)> {
    let rest = text.get(from..)?;
    let https = rest.find("https://");
    let http = rest.find("http://");
    let relative = match (https, http) {
        (Some(left), Some(right)) => left.min(right),
        (Some(left), None) => left,
        (None, Some(right)) => right,
        (None, None) => return None,
    };
    let start = from.checked_add(relative)?;
    let previous = text.get(..start)?.chars().next_back();
    if previous.is_some_and(|ch| ch.is_alphanumeric()) {
        return next_link(text, start.checked_add(1)?);
    }
    let tail = text.get(start..)?;
    let mut end = start;
    for (offset, ch) in tail.char_indices() {
        if ch.is_whitespace() || matches!(ch, '<' | '>' | '"' | '\'' | '`') {
            break;
        }
        end = start.checked_add(offset)?.checked_add(ch.len_utf8())?;
    }
    if end <= start {
        return None;
    }
    let candidate = text.get(start..end)?;
    let trimmed = candidate.trim_end_matches(|ch: char| {
        matches!(ch, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}')
    });
    if trimmed.len() > MAX_URL_LEN || trimmed.len() < 8 {
        return next_link(text, end);
    }
    let trimmed_end = start.checked_add(trimmed.len())?;
    Some((start, trimmed_end, trimmed.to_string()))
}

/// Builds Bluesky rich-text facets (links and hashtags) with byte offsets.
pub fn build_facets(text: &str) -> Vec<Value> {
    let mut facets = Vec::new();
    let mut link_ranges: Vec<(usize, usize)> = Vec::new();
    let mut cursor = 0usize;
    while cursor < text.len() {
        let Some((start, end, uri)) = next_link(text, cursor) else {
            break;
        };
        facets.push(facet_link(start, end, &uri));
        link_ranges.push((start, end));
        cursor = end.max(cursor.saturating_add(1));
    }
    let mut previous: Option<char> = None;
    let mut chars = text.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        let is_tag_start = ch == '#'
            && previous.is_none_or(|value| !value.is_alphanumeric() && value != '_')
            && chars
                .peek()
                .is_some_and(|(_, next)| next.is_alphanumeric() || *next == '_');
        if is_tag_start {
            let mut end = start.saturating_add(ch.len_utf8());
            while let Some((offset, next)) = chars.peek().copied() {
                if !(next.is_alphanumeric() || next == '_') {
                    break;
                }
                chars.next();
                end = offset.saturating_add(next.len_utf8());
            }
            let inside_link = link_ranges
                .iter()
                .any(|(link_start, link_end)| start >= *link_start && start < *link_end);
            if !inside_link {
                if let Some(tag) = text.get(start.saturating_add(1)..end) {
                    if !tag.is_empty() {
                        facets.push(facet_tag(start, end, tag));
                    }
                }
            }
            previous = text.get(..end).and_then(|slice| slice.chars().next_back());
            continue;
        }
        previous = Some(ch);
    }
    facets.sort_by_key(|facet| {
        facet
            .pointer("/index/byteStart")
            .and_then(Value::as_u64)
            .unwrap_or(0)
    });
    facets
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

fn jpeg_dimensions(bytes: &[u8]) -> Option<ImageDimensions> {
    let mut index = 2usize;
    while index.checked_add(4)? <= bytes.len() {
        if bytes.get(index)? != &0xFF {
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

fn webp_dimensions(bytes: &[u8]) -> Option<ImageDimensions> {
    let chunk = bytes.get(12..16)?;
    if chunk == &b"VP8X"[..] {
        let width = read_le_u24(bytes, 24)?.checked_add(1)?;
        let height = read_le_u24(bytes, 27)?.checked_add(1)?;
        return Some(ImageDimensions { width, height });
    }
    if chunk == &b"VP8 "[..] {
        if bytes.get(23..26) != Some(&b"\x9d\x01\x2a"[..]) {
            return None;
        }
        let width = (read_le_u16(bytes, 26)? & 0x3FFF) as u32;
        let height = (read_le_u16(bytes, 28)? & 0x3FFF) as u32;
        return Some(ImageDimensions { width, height });
    }
    None
}

/// Reads dimensions from PNG/GIF/JPEG/WebP headers without decoding pixels.
pub fn parse_image_dimensions(bytes: &[u8]) -> Option<ImageDimensions> {
    match image_mime(bytes)? {
        "image/png" => {
            if !bytes
                .get(12..16)
                .is_some_and(|chunk| chunk == &b"IHDR"[..])
            {
                return None;
            }
            Some(ImageDimensions {
                width: read_be_u32(bytes, 16)?,
                height: read_be_u32(bytes, 20)?,
            })
        }
        "image/gif" => Some(ImageDimensions {
            width: read_le_u16(bytes, 6)? as u32,
            height: read_le_u16(bytes, 8)? as u32,
        }),
        "image/jpeg" => jpeg_dimensions(bytes),
        "image/webp" => webp_dimensions(bytes),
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
            "{label} aspect ratio must be between 0.05 and 20"
        ));
    }
    Ok(())
}

pub fn is_mp4(bytes: &[u8]) -> bool {
    bytes.len() >= 12
        && bytes
            .get(4..8)
            .is_some_and(|chunk| chunk == &b"ftyp"[..])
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

pub fn metadata_u64(metadata: &BTreeMap<String, String>, keys: &[&str]) -> Option<u64> {
    keys.iter()
        .find_map(|key| metadata.get(*key))
        .and_then(|value| value.trim().parse::<u64>().ok())
}

pub fn validate_video_size(size: u64) -> Result<(), String> {
    if size == 0 {
        return Err("bluesky video asset is empty".to_string());
    }
    if size > MAX_VIDEO_BYTES {
        return Err(format!(
            "bluesky video exceeds the {MAX_VIDEO_BYTES} byte limit"
        ));
    }
    Ok(())
}

pub fn validate_video_duration(duration_secs: u64) -> Result<(), String> {
    if duration_secs > MAX_VIDEO_DURATION_SECS {
        return Err(format!(
            "bluesky video duration exceeds the {MAX_VIDEO_DURATION_SECS} second limit"
        ));
    }
    Ok(())
}

pub fn validate_image_size(size: u64) -> Result<(), String> {
    if size == 0 {
        return Err("bluesky image asset is empty".to_string());
    }
    if size > MAX_IMAGE_BYTES {
        return Err(format!(
            "bluesky image exceeds the {MAX_IMAGE_BYTES} byte limit"
        ));
    }
    Ok(())
}
