//! Verifiable evidence for an uploaded image (#3521).
//!
//! The Vision app used to answer every upload with the same fabricated label
//! and confidence. A tab without a recognition backend must instead report what
//! can be checked: the decoded bytes, their SHA-256, the magic-byte format and,
//! when the container carries it, the pixel dimensions. Nothing here calls a
//! model, so nothing here can invent a finding.

use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Upload ceiling shared with `vision.js`: 10 MiB.
pub const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;

/// Facts measured from the received bytes, never from a model answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageEvidence {
    /// Lowercase hex SHA-256 of the decoded bytes.
    pub sha256: String,
    /// Number of decoded bytes.
    pub bytes: usize,
    /// Media type the caller declared in the data URL.
    pub declared_mime: Option<String>,
    /// Media type the magic bytes identify.
    pub detected_mime: Option<String>,
    /// Short container name (`png`, `jpeg`, `gif`, `webp`).
    pub format: Option<String>,
    /// Pixel width read from the container header, when present.
    pub width: Option<u32>,
    /// Pixel height read from the container header, when present.
    pub height: Option<u32>,
}

impl ImageEvidence {
    /// True when the magic bytes identify a supported image container.
    pub fn is_image(&self) -> bool {
        self.detected_mime.is_some()
    }
}

/// Why a payload could not become evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceError {
    Empty,
    TooLarge,
    NotDataUrl,
    Base64,
}

impl EvidenceError {
    /// Short, path-free message for the HTTP caller.
    pub fn message(self) -> &'static str {
        match self {
            Self::Empty => "the image is empty",
            Self::TooLarge => "the image exceeds the 10 MB limit",
            Self::NotDataUrl => "image_url must be a base64 data URL",
            Self::Base64 => "image_url is not valid base64",
        }
    }
}

/// Splits a `data:<mime>;base64,<payload>` URL and decodes the payload.
///
/// A remote URL is refused on purpose: this endpoint measures the bytes the
/// caller actually sent, and the server never fetches a URL on their behalf.
pub fn decode_data_url(image_url: &str) -> Result<(Option<String>, Vec<u8>), EvidenceError> {
    let rest = image_url
        .strip_prefix("data:")
        .ok_or(EvidenceError::NotDataUrl)?;
    let (meta, payload) = rest.split_once(',').ok_or(EvidenceError::NotDataUrl)?;
    let declared = meta
        .strip_suffix(";base64")
        .ok_or(EvidenceError::NotDataUrl)?;
    // Refuse an oversized payload before allocating the decoded buffer.
    let encoded_limit = MAX_IMAGE_BYTES / 3 * 4 + 8;
    if payload.len() > encoded_limit {
        return Err(EvidenceError::TooLarge);
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload.as_bytes())
        .map_err(|_| EvidenceError::Base64)?;
    if bytes.is_empty() {
        return Err(EvidenceError::Empty);
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(EvidenceError::TooLarge);
    }
    let declared_mime = (!declared.is_empty()).then(|| declared.to_string());
    Ok((declared_mime, bytes))
}

/// Measures a decoded payload. An unsupported container still gets a digest and
/// a byte count; only `detected_mime` stays empty.
pub fn inspect(bytes: &[u8], declared_mime: Option<String>) -> ImageEvidence {
    let format = detect_format(bytes);
    let dimensions = format.and_then(|kind| dimensions(bytes, kind));
    ImageEvidence {
        sha256: sha256_hex(bytes),
        bytes: bytes.len(),
        declared_mime,
        detected_mime: format.map(mime_for).map(str::to_string),
        format: format.map(str::to_string),
        width: dimensions.map(|(width, _)| width),
        height: dimensions.map(|(_, height)| height),
    }
}

/// Lowercase hex SHA-256, the value the browser recomputes before upload.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn mime_for(format: &str) -> &'static str {
    match format {
        "png" => "image/png",
        "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

fn detect_format(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        return Some("png");
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("gif");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    None
}

fn dimensions(bytes: &[u8], format: &str) -> Option<(u32, u32)> {
    let size = match format {
        "png" => png_dimensions(bytes),
        "jpeg" => jpeg_dimensions(bytes),
        "gif" => gif_dimensions(bytes),
        "webp" => webp_dimensions(bytes),
        _ => None,
    }?;
    (size.0 > 0 && size.1 > 0).then_some(size)
}

fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
    let height = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
    Some((width, height))
}

fn gif_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let width = u16::from_le_bytes([*bytes.get(6)?, *bytes.get(7)?]) as u32;
    let height = u16::from_le_bytes([*bytes.get(8)?, *bytes.get(9)?]) as u32;
    Some((width, height))
}

fn jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut offset = 2usize;
    while offset + 9 < bytes.len() {
        if *bytes.get(offset)? != 0xff {
            return None;
        }
        let marker = *bytes.get(offset + 1)?;
        // Start of scan / end of image: no frame header after this point.
        if marker == 0xda || marker == 0xd9 {
            return None;
        }
        // Standalone markers carry no length field.
        if marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            offset += 2;
            continue;
        }
        let length = u16::from_be_bytes([*bytes.get(offset + 2)?, *bytes.get(offset + 3)?]) as usize;
        if length < 2 {
            return None;
        }
        let is_frame = matches!(
            marker,
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf
        );
        if is_frame {
            let height =
                u16::from_be_bytes([*bytes.get(offset + 5)?, *bytes.get(offset + 6)?]) as u32;
            let width =
                u16::from_be_bytes([*bytes.get(offset + 7)?, *bytes.get(offset + 8)?]) as u32;
            return Some((width, height));
        }
        offset = offset.checked_add(2 + length)?;
    }
    None
}

fn webp_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    match bytes.get(12..16)? {
        b"VP8X" => {
            let width = 1 + u32::from_le_bytes([0, *bytes.get(24)?, *bytes.get(25)?, *bytes.get(26)?]);
            let height =
                1 + u32::from_le_bytes([0, *bytes.get(27)?, *bytes.get(28)?, *bytes.get(29)?]);
            Some((width, height))
        }
        b"VP8 " => {
            if bytes.get(23..26)? != &[0x9d, 0x01, 0x2a][..] {
                return None;
            }
            let width = (u16::from_le_bytes([*bytes.get(26)?, *bytes.get(27)?]) & 0x3fff) as u32;
            let height = (u16::from_le_bytes([*bytes.get(28)?, *bytes.get(29)?]) & 0x3fff) as u32;
            Some((width, height))
        }
        b"VP8L" => {
            if *bytes.get(20)? != 0x2f {
                return None;
            }
            let width = 1 + (((*bytes.get(22)? as u32 & 0x3f) << 8) | *bytes.get(21)? as u32);
            let height = 1
                + (((*bytes.get(24)? as u32 & 0x0f) << 10)
                    | ((*bytes.get(23)? as u32) << 2)
                    | ((*bytes.get(22)? as u32 & 0xc0) >> 6));
            Some((width, height))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_header(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&height.to_be_bytes());
        bytes.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        bytes
    }

    #[test]
    fn sha256_matches_the_published_digest_of_abc() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn a_png_header_yields_the_real_dimensions() {
        let evidence = inspect(&png_header(640, 480), Some("image/png".to_string()));
        assert_eq!(evidence.format.as_deref(), Some("png"));
        assert_eq!(evidence.detected_mime.as_deref(), Some("image/png"));
        assert_eq!((evidence.width, evidence.height), (Some(640), Some(480)));
        assert!(evidence.is_image());
        assert_eq!(evidence.sha256.len(), 64);
    }

    #[test]
    fn a_data_url_is_decoded_with_its_declared_type() {
        let encoded = base64::engine::general_purpose::STANDARD.encode(png_header(3, 2));
        let (declared, bytes) = decode_data_url(&format!("data:image/png;base64,{encoded}"))
            .expect("valid data url");
        assert_eq!(declared.as_deref(), Some("image/png"));
        assert_eq!(bytes, png_header(3, 2));
    }

    #[test]
    fn remote_urls_and_malformed_payloads_are_refused() {
        assert_eq!(
            decode_data_url("https://example.invalid/a.png"),
            Err(EvidenceError::NotDataUrl)
        );
        assert_eq!(
            decode_data_url("data:image/png;base64,not base64"),
            Err(EvidenceError::Base64)
        );
        assert_eq!(
            decode_data_url("data:image/png;base64,"),
            Err(EvidenceError::Empty)
        );
    }

    #[test]
    fn an_unsupported_container_keeps_its_digest_but_reports_no_format() {
        let evidence = inspect(b"not an image", Some("image/png".to_string()));
        assert!(!evidence.is_image());
        assert_eq!(evidence.detected_mime, None);
        assert_eq!(evidence.bytes, 12);
        assert_eq!(evidence.sha256.len(), 64);
    }

    #[test]
    fn gif_and_webp_dimensions_are_read_from_their_headers() {
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&7u16.to_le_bytes());
        gif.extend_from_slice(&9u16.to_le_bytes());
        gif.extend_from_slice(&[0, 0, 0]);
        assert_eq!(gif_dimensions(&gif), Some((7, 9)));

        let mut webp = b"RIFF".to_vec();
        webp.extend_from_slice(&30u32.to_le_bytes());
        webp.extend_from_slice(b"WEBPVP8X");
        webp.extend_from_slice(&10u32.to_le_bytes());
        webp.extend_from_slice(&[0, 0, 0, 0]); // flags + reserved
        webp.extend_from_slice(&[0x1f, 0x00, 0x00]); // width - 1 = 31
        webp.extend_from_slice(&[0x0f, 0x00, 0x00]); // height - 1 = 15
        assert_eq!(webp_dimensions(&webp), Some((32, 16)));
    }
}
