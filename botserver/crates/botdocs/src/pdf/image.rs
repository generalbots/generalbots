//! Best-effort raster image support for the PDF export.
//!
//! Only JPEG payloads embedded as `data:` URIs can be passed through to the
//! PDF: their bytes are already a `DCTDecode` stream, so the writer embeds them
//! without a decoder. PNG (zlib/PNG filters), WebP and remote URLs are not
//! decoded — they are drawn as a framed placeholder with the alternative text,
//! which is the documented fidelity gap of this exporter.

use base64::Engine as _;

/// Prefixes a JPEG data URI may carry.
const JPEG_PREFIXES: [&str; 3] = [
    "data:image/jpeg;base64,",
    "data:image/jpg;base64,",
    "data:image/pjpeg;base64,",
];

/// Decodes a JPEG `data:` URI into the raw JPEG bytes.
///
/// Returns `None` for anything else (empty `src`, PNG, `http(s)` URLs, invalid
/// base64), so the caller falls back to the placeholder.
pub fn decode_jpeg_data_uri(source: &str) -> Option<Vec<u8>> {
    let trimmed = source.trim();
    let payload = JPEG_PREFIXES
        .iter()
        .find_map(|prefix| trimmed.strip_prefix(prefix))?;
    let payload: String = payload.chars().filter(|ch| !ch.is_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload)
        .ok()?;
    looks_like_jpeg(&bytes).then_some(bytes)
}

/// True when the payload carries the JPEG start-of-image marker.
pub fn looks_like_jpeg(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// Dimensions and colour components of a JPEG image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JpegInfo {
    pub width: u32,
    pub height: u32,
    /// 1 = grayscale, 3 = YCbCr/RGB, 4 = CMYK.
    pub components: u8,
}

/// Reads the start-of-frame header of a JPEG, when present.
///
/// Every JPEG produced by an editor or a phone carries an SOF marker
/// (`C0`–`CF`, except the DHT/JPG/DAC markers) before the scan data, so size
/// and colour space can be honoured without decoding the image.
pub fn jpeg_info(bytes: &[u8]) -> Option<JpegInfo> {
    if !looks_like_jpeg(bytes) {
        return None;
    }
    let mut offset = 2;
    while offset + 10 <= bytes.len() {
        if bytes[offset] != 0xFF {
            offset += 1;
            continue;
        }
        let marker = bytes[offset + 1];
        // Standalone markers carry no length field.
        if marker == 0xD8 || marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            offset += 2;
            continue;
        }
        let length = u16::from_be_bytes([bytes[offset + 2], bytes[offset + 3]]) as usize;
        if length < 2 {
            return None;
        }
        let is_sof =
            (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if is_sof {
            let height = u16::from_be_bytes([bytes[offset + 5], bytes[offset + 6]]) as u32;
            let width = u16::from_be_bytes([bytes[offset + 7], bytes[offset + 8]]) as u32;
            let components = bytes[offset + 9];
            return Some(JpegInfo {
                width,
                height,
                components,
            });
        }
        offset += 2 + length;
    }
    None
}
