//! ZIP field readers, entry-name validation and CRC-32.

use crate::error::CoreError;

pub(super) fn validate_member_name(name: &str) -> Result<(String, bool), CoreError> {
    if name.is_empty() {
        return Err(CoreError::UnsafeEntryName("empty member name"));
    }
    if name.starts_with('/') {
        return Err(CoreError::UnsafeEntryName("absolute member path"));
    }
    if name.contains('\\') {
        return Err(CoreError::UnsafeEntryName("backslash in member path"));
    }
    if name
        .bytes()
        .any(|byte| byte == 0 || byte < 0x20 || byte == 0x7f)
    {
        return Err(CoreError::UnsafeEntryName("control character in name"));
    }
    let is_directory = name.ends_with('/');
    let trimmed = if is_directory {
        &name[..name.len() - 1]
    } else {
        name
    };
    if trimmed.is_empty() {
        return Err(CoreError::UnsafeEntryName("empty member path"));
    }
    for segment in trimmed.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(CoreError::UnsafeEntryName(
                "traversal or empty path segment",
            ));
        }
        let lower = segment.to_ascii_lowercase();
        if lower.contains("%2e") || lower.contains("%2f") || lower.contains("%5c") {
            return Err(CoreError::UnsafeEntryName(
                "percent-encoded traversal or separator",
            ));
        }
    }
    Ok((name.to_ascii_lowercase(), is_directory))
}

pub(super) fn find_eocd(bytes: &[u8]) -> Result<usize, CoreError> {
    let min_pos = bytes.len().saturating_sub(22 + 65_535);
    let mut pos = bytes.len() - 22;
    loop {
        if bytes[pos] == 0x50
            && bytes[pos + 1] == 0x4b
            && bytes[pos + 2] == 0x05
            && bytes[pos + 3] == 0x06
        {
            let comment_len = read_u16(bytes, pos + 20)? as usize;
            if pos + 22 + comment_len == bytes.len() {
                return Ok(pos);
            }
        }
        if pos == min_pos {
            break;
        }
        pos -= 1;
    }
    Err(CoreError::InvalidZip(
        "end of central directory record not found",
    ))
}

pub(super) fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, CoreError> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or(CoreError::InvalidZip("truncated 16-bit field"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

pub(super) fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, CoreError> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or(CoreError::InvalidZip("truncated 32-bit field"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Standard IEEE CRC-32 used by ZIP members.
#[must_use]
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320u32 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::crc32;

    #[test]
    fn crc32_known_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
