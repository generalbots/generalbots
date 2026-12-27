//! Full bounded PNG validation. Metadata-only WASM previews cannot authorize media.
use botslides_core::picture::{png_dimensions, MAX_PNG_BYTES};
use std::io::Read;

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

pub fn validate_png(bytes: &[u8]) -> Result<(u32, u32), String> {
    let header = bytes.get(..33).ok_or("picture_invalid_png")?;
    let dimensions = png_dimensions(header, bytes.len())?;
    let channels = match header[25] {
        0 => 1usize,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return Err("picture_unsupported_png".into()),
    };
    let row = (dimensions.0 as usize)
        .checked_mul(channels)
        .and_then(|n| n.checked_add(1))
        .ok_or("picture_pixel_budget")?;
    let expected = row
        .checked_mul(dimensions.1 as usize)
        .ok_or("picture_pixel_budget")?;
    let mut offset = 8usize;
    let mut data = Vec::new();
    let mut ended = false;
    let mut saw_data = false;
    let mut closed_data = false;
    while offset < bytes.len() {
        let chunk = bytes
            .get(offset..offset.checked_add(8).ok_or("picture_invalid_png")?)
            .ok_or("picture_invalid_png")?;
        let len = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) as usize;
        let end = offset
            .checked_add(12)
            .and_then(|n| n.checked_add(len))
            .ok_or("picture_invalid_png")?;
        let complete = bytes.get(offset..end).ok_or("picture_invalid_png")?;
        let crc = &complete[8 + len..];
        if crc32(&complete[4..8 + len]) != u32::from_be_bytes([crc[0], crc[1], crc[2], crc[3]]) {
            return Err("picture_png_crc".into());
        }
        let kind = &chunk[4..8];
        if offset == 8 && kind != b"IHDR" {
            return Err("picture_invalid_png".into());
        }
        match kind {
            b"IHDR" if offset == 8 && len == 13 => {}
            b"IDAT" if !closed_data => {
                saw_data = true;
                if data.len().saturating_add(len) > MAX_PNG_BYTES {
                    return Err("picture_byte_budget".into());
                }
                data.extend_from_slice(&complete[8..8 + len]);
            }
            b"IEND" if len == 0 && saw_data && end == bytes.len() => {
                ended = true;
                break;
            }
            b"PLTE" if !saw_data && len > 0 && len <= 768 && len % 3 == 0 => {}
            _ if kind[0].is_ascii_lowercase() => {
                if saw_data {
                    closed_data = true;
                }
            }
            _ => return Err("picture_unsupported_png".into()),
        }
        offset = end;
    }
    if !ended {
        return Err("picture_invalid_png".into());
    }
    let mut decoder = flate2::read::ZlibDecoder::new(data.as_slice());
    let mut decoded = Vec::new();
    decoder
        .by_ref()
        .take(expected as u64 + 1)
        .read_to_end(&mut decoded)
        .map_err(|_| "picture_png_decode".to_string())?;
    if decoded.len() != expected
        || decoder.total_in() != data.len() as u64
        || decoded.chunks_exact(row).any(|r| r[0] > 4)
    {
        return Err("picture_png_decode".into());
    }
    Ok(dimensions)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;
    pub fn fixture() -> Result<Vec<u8>, String> {
        fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let start = out.len();
            out.extend_from_slice(kind);
            out.extend_from_slice(data);
            let crc = crc32(&out[start..]);
            out.extend_from_slice(&crc.to_be_bytes());
        }
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        chunk(&mut png, b"IHDR", &[0, 0, 0, 2, 0, 0, 0, 1, 8, 6, 0, 0, 0]);
        let mut zip = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        zip.write_all(&[0, 255, 0, 0, 0, 0, 255, 0, 255])
            .map_err(|e| e.to_string())?;
        chunk(&mut png, b"IDAT", &zip.finish().map_err(|e| e.to_string())?);
        chunk(&mut png, b"IEND", &[]);
        Ok(png)
    }
    #[test]
    fn validates_pixels_and_crc() -> Result<(), String> {
        let mut bytes = fixture()?;
        assert_eq!(validate_png(&bytes)?, (2, 1));
        bytes[45] ^= 1;
        assert!(validate_png(&bytes).is_err());
        assert!(validate_png(&bytes[..33]).is_err());
        Ok(())
    }
}
