//! Image header sniffing for the layout parser (#3091).
//!
//! Only the container header is read: pixel decoding belongs to the OCR
//! engine, and a header read cannot be turned into an out-of-bounds access on
//! a truncated upload.

/// Size budget for one parsed document (PDF or image).
pub const MAX_DOCUMENT_BYTES: usize = 32 * 1024 * 1024;

/// Frame size assumed when a header does not carry dimensions, so that
/// normalised boxes stay well defined.
pub const NOMINAL_PAGE_SIZE: f32 = 1000.0;

/// Image containers the layout parser can classify.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Gif,
    Webp,
    Bmp,
    Tiff,
}

/// What a header sniff produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageInfo {
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
}

/// Classifies the payload's leading bytes, or `None` when it is not one of the
/// supported image containers.
pub fn detect(data: &[u8]) -> Option<ImageInfo> {
    detect_png(data)
        .or_else(|| detect_jpeg(data))
        .or_else(|| detect_gif(data))
        .or_else(|| detect_webp(data))
        .or_else(|| detect_bmp(data))
        .or_else(|| detect_tiff(data))
}

fn u16_be(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset + 2)?;
    Some(u32::from(u16::from_be_bytes([bytes[0], bytes[1]])))
}

fn u32_be(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset + 4)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn u32_le(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn u16_le(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset + 2)?;
    Some(u32::from(u16::from_le_bytes([bytes[0], bytes[1]])))
}

/// 24-bit little-endian value; WebP stores its canvas size that way.
fn u24_le(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset + 3)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0]))
}

fn detect_png(data: &[u8]) -> Option<ImageInfo> {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if !data.starts_with(&SIGNATURE) {
        return None;
    }
    let width = u32_be(data, 16)?;
    let height = u32_be(data, 20)?;
    Some(ImageInfo {
        format: ImageFormat::Png,
        width,
        height,
    })
}

fn detect_jpeg(data: &[u8]) -> Option<ImageInfo> {
    if !data.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let mut offset = 2usize;
    while offset + 4 <= data.len() {
        if data[offset] != 0xff {
            offset += 1;
            continue;
        }
        let marker = data[offset + 1];
        // Standalone markers carry no payload.
        if marker == 0xd8 || marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            offset += 2;
            continue;
        }
        if marker == 0xd9 || marker == 0xda {
            return None;
        }
        if (0xc0..=0xcf).contains(&marker) && marker != 0xc4 && marker != 0xc8 && marker != 0xcc {
            let height = u16_be(data, offset + 5)?;
            let width = u16_be(data, offset + 7)?;
            return Some(ImageInfo {
                format: ImageFormat::Jpeg,
                width,
                height,
            });
        }
        let length = u16_be(data, offset + 2)? as usize;
        offset = offset.saturating_add(2 + length);
    }
    None
}

fn detect_gif(data: &[u8]) -> Option<ImageInfo> {
    if !data.starts_with(b"GIF87a") && !data.starts_with(b"GIF89a") {
        return None;
    }
    // A GIF header carries each dimension as a 16-bit little-endian word.
    let width = u16_le(data, 6)?;
    let height = u16_le(data, 8)?;
    Some(ImageInfo {
        format: ImageFormat::Gif,
        width,
        height,
    })
}

fn detect_webp(data: &[u8]) -> Option<ImageInfo> {
    if data.len() < 30 || !data.starts_with(b"RIFF") || &data[8..12] != b"WEBP" {
        return None;
    }
    let chunk = data.get(12..16)?;
    match chunk {
        b"VP8X" => {
            // The canvas size is two 24-bit little-endian values at 24 and 27;
            // reading them as 32-bit words would mix in the neighbouring field.
            let width = u24_le(data, 24)?.checked_add(1)?;
            let height = u24_le(data, 27)?.checked_add(1)?;
            Some(ImageInfo {
                format: ImageFormat::Webp,
                width,
                height,
            })
        }
        b"VP8L" => {
            let bits = u32_le(data, 21)?;
            let width = (bits & 0x3fff).checked_add(1)?;
            let height = ((bits >> 14) & 0x3fff).checked_add(1)?;
            Some(ImageInfo {
                format: ImageFormat::Webp,
                width,
                height,
            })
        }
        _ => None,
    }
}

fn detect_bmp(data: &[u8]) -> Option<ImageInfo> {
    if !data.starts_with(b"BM") {
        return None;
    }
    let width = u32_le(data, 18)?;
    // A negative height means the rows are stored top-down; the frame is the
    // absolute value.
    let height = u32_le(data, 22)? as i32;
    Some(ImageInfo {
        format: ImageFormat::Bmp,
        width,
        height: height.unsigned_abs(),
    })
}

fn detect_tiff(data: &[u8]) -> Option<ImageInfo> {
    let little_endian = match data.get(0..4)? {
        [b'I', b'I', 0x2a, 0x00] => true,
        [b'M', b'M', 0x00, 0x2a] => false,
        _ => return None,
    };
    let read_u16 = |offset: usize| -> Option<u32> {
        let bytes = data.get(offset..offset + 2)?;
        let value = if little_endian {
            u32::from(u16::from_le_bytes([bytes[0], bytes[1]]))
        } else {
            u32::from(u16::from_be_bytes([bytes[0], bytes[1]]))
        };
        Some(value)
    };
    let read_u32 = |offset: usize| -> Option<u32> {
        let bytes = data.get(offset..offset + 4)?;
        let value = if little_endian {
            u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
        } else {
            u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
        };
        Some(value)
    };
    // Bytes 4..8 point at the first IFD; the directory itself starts with its
    // entry count, and the entries follow at a fixed stride.
    let directory = read_u32(4)? as usize;
    let entries = read_u16(directory)? as usize;
    let mut width = None;
    let mut height = None;
    for index in 0..entries.min(512) {
        let entry = directory + 2 + index * 12;
        if data.len() < entry + 12 {
            break;
        }
        match read_u16(entry)? {
            0x0100 => width = read_u32(entry + 8),
            0x0101 => height = read_u32(entry + 8),
            _ => {}
        }
        if width.is_some() && height.is_some() {
            break;
        }
    }
    Some(ImageInfo {
        format: ImageFormat::Tiff,
        width: width?,
        height: height?,
    })
}
