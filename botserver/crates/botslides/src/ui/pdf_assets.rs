//! Picture embedding for the offline PDF writer (#4193).
//!
//! The print command in the browser uses the HTML painter, while the server
//! PDF export needs the same assets: JPEG bytes travel straight into a
//! `/DCTDecode` XObject and PNG samples are unfiltered and re-compressed (RGB
//! plus a `/SMask` for RGBA) with the crate's zlib dependency.

use std::io::{Read, Write};

use base64::Engine;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

pub(super) struct PdfImage {
    pub(super) width: u32,
    pub(super) height: u32,
    color_space: &'static str,
    filter: &'static str,
    data: Vec<u8>,
    alpha: Option<Vec<u8>>,
}

impl PdfImage {
    /// The image object first (at `first_id`) and, for RGBA PNGs, its soft
    /// mask immediately after it.
    pub(super) fn objects(self, first_id: usize) -> Vec<Vec<u8>> {
        let PdfImage {
            width,
            height,
            color_space,
            filter,
            data,
            alpha,
        } = self;
        let mask = alpha.map(|alpha_data| (first_id + 1, alpha_data));
        let mask_entry = mask
            .as_ref()
            .map(|(id, _)| format!(" /SMask {id} 0 R"))
            .unwrap_or_default();
        let mut main = format!(
            "<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /{color_space} /BitsPerComponent 8 /Filter /{filter}{mask_entry} /Length {} >>\nstream\n",
            data.len()
        )
        .into_bytes();
        main.extend_from_slice(&data);
        main.extend_from_slice(b"\nendstream");
        let mut objects = vec![main];
        if let Some((_, alpha_data)) = mask {
            let mut mask_object = format!(
                "<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
                alpha_data.len()
            )
            .into_bytes();
            mask_object.extend_from_slice(&alpha_data);
            mask_object.extend_from_slice(b"\nendstream");
            objects.push(mask_object);
        }
        objects
    }
}

pub(super) fn decode(src: &str) -> Option<PdfImage> {
    let (mime, bytes) = data_uri(src)?;
    match mime.as_str() {
        "image/jpeg" | "image/jpg" => jpeg_image(&bytes),
        "image/png" => png_image(&bytes),
        _ => None,
    }
}

fn data_uri(src: &str) -> Option<(String, Vec<u8>)> {
    let rest = src.strip_prefix("data:")?;
    let (meta, encoded) = rest.split_once(',')?;
    if !meta
        .split(';')
        .any(|part| part.trim().eq_ignore_ascii_case("base64"))
    {
        return None;
    }
    let mime = meta.split(';').next()?.trim().to_ascii_lowercase();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .ok()?;
    Some((mime, bytes))
}

fn jpeg_image(bytes: &[u8]) -> Option<PdfImage> {
    let (width, height, components) = jpeg_dimensions(bytes)?;
    let color_space = match components {
        1 => "DeviceGray",
        3 => "DeviceRGB",
        4 => "DeviceCMYK",
        _ => return None,
    };
    Some(PdfImage {
        width,
        height,
        color_space,
        filter: "DCTDecode",
        data: bytes.to_vec(),
        alpha: None,
    })
}

fn jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32, u8)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut offset = 2usize;
    while offset + 1 < bytes.len() {
        if bytes[offset] != 0xFF {
            offset += 1;
            continue;
        }
        while offset < bytes.len() && bytes[offset] == 0xFF {
            offset += 1;
        }
        if offset >= bytes.len() {
            return None;
        }
        let marker = bytes[offset];
        offset += 1;
        if marker == 0xD8
            || marker == 0xD9
            || marker == 0x01
            || (0xD0..=0xD7).contains(&marker)
        {
            continue;
        }
        if offset + 2 > bytes.len() {
            return None;
        }
        let length = u16::from_be_bytes([bytes[offset], bytes[offset + 1]]) as usize;
        if length < 2 || offset + length > bytes.len() {
            return None;
        }
        if matches!(
            marker,
            0xC0 | 0xC1
                | 0xC2
                | 0xC3
                | 0xC5
                | 0xC6
                | 0xC7
                | 0xC9
                | 0xCA
                | 0xCB
                | 0xCD
                | 0xCE
                | 0xCF
        ) {
            if length < 8 {
                return None;
            }
            let height = u16::from_be_bytes([bytes[offset + 3], bytes[offset + 4]]) as u32;
            let width = u16::from_be_bytes([bytes[offset + 5], bytes[offset + 6]]) as u32;
            let components = bytes[offset + 7];
            if width == 0 || height == 0 {
                return None;
            }
            return Some((width, height, components));
        }
        offset += length;
    }
    None
}

fn png_image(bytes: &[u8]) -> Option<PdfImage> {
    if bytes.len() < 33 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let mut offset = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut interlace = 0u8;
    let mut idat = Vec::new();
    while offset + 8 <= bytes.len() {
        let length =
            u32::from_be_bytes([bytes[offset], bytes[offset + 1], bytes[offset + 2], bytes[offset + 3]])
                as usize;
        let kind = &bytes[offset + 4..offset + 8];
        let data_start = offset + 8;
        let data_end = data_start.checked_add(length)?;
        let next = data_end.checked_add(4)?;
        if next > bytes.len() {
            return None;
        }
        if kind == b"IHDR" && length >= 13 {
            width = u32::from_be_bytes([
                bytes[data_start],
                bytes[data_start + 1],
                bytes[data_start + 2],
                bytes[data_start + 3],
            ]);
            height = u32::from_be_bytes([
                bytes[data_start + 4],
                bytes[data_start + 5],
                bytes[data_start + 6],
                bytes[data_start + 7],
            ]);
            bit_depth = bytes[data_start + 8];
            color_type = bytes[data_start + 9];
            interlace = bytes[data_start + 12];
        } else if kind == b"IDAT" {
            idat.extend_from_slice(&bytes[data_start..data_end]);
        } else if kind == b"IEND" {
            break;
        }
        offset = next;
    }
    if width == 0 || height == 0 || bit_depth != 8 || interlace != 0 {
        return None;
    }
    let channels = match color_type {
        0 => 1,
        2 => 3,
        6 => 4,
        _ => return None,
    };
    let pixels = unfilter_png(&idat, width as usize, height as usize, channels)?;
    if channels == 4 {
        let pixel_count = width as usize * height as usize;
        let mut rgb = Vec::with_capacity(pixel_count * 3);
        let mut alpha = Vec::with_capacity(pixel_count);
        for pixel in pixels.chunks_exact(4) {
            rgb.extend_from_slice(&pixel[..3]);
            alpha.push(pixel[3]);
        }
        Some(PdfImage {
            width,
            height,
            color_space: "DeviceRGB",
            filter: "FlateDecode",
            data: deflate(&rgb)?,
            alpha: Some(deflate(&alpha)?),
        })
    } else {
        Some(PdfImage {
            width,
            height,
            color_space: if channels == 1 {
                "DeviceGray"
            } else {
                "DeviceRGB"
            },
            filter: "FlateDecode",
            data: deflate(&pixels)?,
            alpha: None,
        })
    }
}

fn unfilter_png(
    idat: &[u8],
    width: usize,
    height: usize,
    channels: usize,
) -> Option<Vec<u8>> {
    let stride = width.checked_mul(channels)?;
    let expected = stride.checked_add(1)?.checked_mul(height)?;
    if expected > 256 * 1024 * 1024 {
        return None;
    }
    let mut decoder = ZlibDecoder::new(idat);
    let mut raw = Vec::with_capacity(expected);
    decoder.read_to_end(&mut raw).ok()?;
    if raw.len() < expected {
        return None;
    }
    let mut pixels = Vec::with_capacity(stride * height);
    let mut previous = vec![0u8; stride];
    let mut cursor = 0usize;
    for _ in 0..height {
        let filter = *raw.get(cursor)?;
        cursor += 1;
        let row = raw.get(cursor..cursor + stride)?;
        cursor += stride;
        let mut current = vec![0u8; stride];
        for index in 0..stride {
            let left = if index >= channels {
                current[index - channels]
            } else {
                0
            };
            let up = previous[index];
            let up_left = if index >= channels {
                previous[index - channels]
            } else {
                0
            };
            let filtered = row[index];
            let value = match filter {
                0 => filtered,
                1 => filtered.wrapping_add(left),
                2 => filtered.wrapping_add(up),
                3 => filtered.wrapping_add((((left as u16) + (up as u16)) / 2) as u8),
                4 => {
                    let p = left as i32 + up as i32 - up_left as i32;
                    let pa = (p - left as i32).abs();
                    let pb = (p - up as i32).abs();
                    let pc = (p - up_left as i32).abs();
                    let predictor = if pa <= pb && pa <= pc {
                        left
                    } else if pb <= pc {
                        up
                    } else {
                        up_left
                    };
                    filtered.wrapping_add(predictor)
                }
                _ => return None,
            };
            current[index] = value;
        }
        pixels.extend_from_slice(&current);
        previous = current;
    }
    Some(pixels)
}

fn deflate(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).ok()?;
    encoder.finish().ok()
}
