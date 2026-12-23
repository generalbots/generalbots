//! Bounded, pure-Rust ZIP reader.
//!
//! Only metadata is parsed eagerly; member bytes are decompressed on demand
//! with limits enforced while streaming. Stored and raw-DEFLATE members are
//! supported, encryption and ZIP64 are refused, and names are validated before
//! any duplicate-normalized entry can enter an inventory.

use std::collections::HashSet;
use std::io::Read;

use flate2::read::DeflateDecoder;

use crate::error::CoreError;
use crate::limits::Limits;
use crate::sha256::sha256;

/// ZIP compression method: stored.
pub const METHOD_STORED: u16 = 0;
/// ZIP compression method: raw DEFLATE.
pub const METHOD_DEFLATED: u16 = 8;

/// Supported compression methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    Stored,
    Deflated,
}

impl Compression {
    /// Stable label used in inventory reports.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stored => "stored",
            Self::Deflated => "deflated",
        }
    }
}

/// Metadata for one central-directory entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipMember {
    pub index: usize,
    /// Original member spelling from the central directory.
    pub name: String,
    /// ASCII-lowercased validation key used for duplicate detection.
    pub normalized_name: String,
    pub is_directory: bool,
    pub compression: Compression,
    pub compression_method: u16,
    pub flags: u16,
    pub crc32: u32,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub local_header_offset: u64,
    pub data_start: usize,
    pub raw_copy_capable: bool,
    /// SHA-256 of the exact compressed bytes stored in the container.
    pub raw_sha256: [u8; 32],
}

/// Parsed central directory that owns the input bytes.
#[derive(Debug, Clone)]
pub struct ZipArchive {
    bytes: Vec<u8>,
    members: Vec<ZipMember>,
}

impl ZipArchive {
    /// Parses central-directory metadata and validates every local header.
    pub fn parse(bytes: Vec<u8>, limits: &Limits) -> Result<Self, CoreError> {
        limits.check_input_len(bytes.len())?;
        if bytes.len() < 22 {
            return Err(CoreError::InvalidZip("archive is shorter than EOCD"));
        }
        let eocd_pos = find_eocd(&bytes)?;
        let disk = read_u16(&bytes, eocd_pos + 4)?;
        let cd_disk = read_u16(&bytes, eocd_pos + 6)?;
        let entries_disk = read_u16(&bytes, eocd_pos + 8)?;
        let entries_total = read_u16(&bytes, eocd_pos + 10)?;
        let cd_size = read_u32(&bytes, eocd_pos + 12)? as u64;
        let cd_offset = read_u32(&bytes, eocd_pos + 16)? as u64;
        if disk != 0 || cd_disk != 0 || entries_disk != entries_total {
            return Err(CoreError::InvalidZip(
                "multi-disk archives are not supported",
            ));
        }
        if entries_total == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF {
            return Err(CoreError::UnsupportedFormat("ZIP64 is not supported"));
        }
        limits.check_entries(entries_total as usize)?;
        let cd_end = cd_offset
            .checked_add(cd_size)
            .ok_or(CoreError::InvalidZip("central directory overflow"))?;
        if cd_end > eocd_pos as u64 {
            return Err(CoreError::InvalidZip("central directory overlaps EOCD"));
        }
        let cd_start = usize::try_from(cd_offset)
            .map_err(|_| CoreError::InvalidZip("central directory offset overflow"))?;
        let cd_end = usize::try_from(cd_end)
            .map_err(|_| CoreError::InvalidZip("central directory offset overflow"))?;
        let mut pos = cd_start;
        let mut members: Vec<ZipMember> = Vec::new();
        let mut seen_names: HashSet<String> = HashSet::new();
        let mut seen_local_offsets: HashSet<usize> = HashSet::new();
        let mut total_uncompressed: u64 = 0;

        for index in 0..entries_total as usize {
            if pos.checked_add(46).map_or(true, |end| end > cd_end) {
                return Err(CoreError::InvalidZip("truncated central directory record"));
            }
            if read_u32(&bytes, pos)? != 0x0201_4b50 {
                return Err(CoreError::InvalidZip("bad central directory signature"));
            }
            let flags = read_u16(&bytes, pos + 8)?;
            let method = read_u16(&bytes, pos + 10)?;
            let crc = read_u32(&bytes, pos + 16)?;
            let compressed_raw = read_u32(&bytes, pos + 20)?;
            let uncompressed_raw = read_u32(&bytes, pos + 24)?;
            let name_len = read_u16(&bytes, pos + 28)? as usize;
            let extra_len = read_u16(&bytes, pos + 30)? as usize;
            let comment_len = read_u16(&bytes, pos + 32)? as usize;
            let disk_start = read_u16(&bytes, pos + 34)?;
            let local_offset_raw = read_u32(&bytes, pos + 42)?;
            if local_offset_raw == 0xFFFF_FFFF
                || compressed_raw == 0xFFFF_FFFF
                || uncompressed_raw == 0xFFFF_FFFF
            {
                return Err(CoreError::UnsupportedFormat("ZIP64 is not supported"));
            }
            if disk_start != 0 {
                return Err(CoreError::InvalidZip(
                    "multi-disk entries are not supported",
                ));
            }
            if flags & 0x0001 != 0 || flags & 0x0040 != 0 || flags & 0x2000 != 0 {
                return Err(CoreError::UnsupportedFormat("encrypted ZIP entries"));
            }
            let name_start = pos + 46;
            let name_end = name_start
                .checked_add(name_len)
                .ok_or(CoreError::InvalidZip("member name overflow"))?;
            let extra_end = name_end
                .checked_add(extra_len)
                .ok_or(CoreError::InvalidZip("member extra overflow"))?;
            let next = extra_end
                .checked_add(comment_len)
                .ok_or(CoreError::InvalidZip("member comment overflow"))?;
            if next > cd_end {
                return Err(CoreError::InvalidZip("member fields exceed central directory"));
            }
            let name_bytes = &bytes[name_start..name_end];
            let name = std::str::from_utf8(name_bytes).map_err(|_| {
                CoreError::UnsupportedEncoding("ZIP member name is not valid UTF-8")
            })?;
            limits.check_name_len(name.len())?;
            let (normalized_name, is_directory) = validate_member_name(name)?;
            if !seen_names.insert(normalized_name.clone()) {
                return Err(CoreError::DuplicateEntry(name.to_string()));
            }

            let compression = match method {
                METHOD_STORED => Compression::Stored,
                METHOD_DEFLATED => Compression::Deflated,
                _ => {
                    return Err(CoreError::UnsupportedEncoding(
                        "unsupported ZIP compression method",
                    ))
                }
            };
            let compressed_size = compressed_raw as u64;
            let uncompressed_size = uncompressed_raw as u64;
            limits.check_part_uncompressed(uncompressed_size)?;
            limits.check_compression(compressed_size, uncompressed_size)?;
            if compression == Compression::Stored && compressed_size != uncompressed_size {
                return Err(CoreError::InvalidZip(
                    "stored member size does not match",
                ));
            }
            total_uncompressed = total_uncompressed
                .checked_add(uncompressed_size)
                .ok_or(CoreError::UnsafeSize("total uncompressed size overflow"))?;
            limits.check_total_uncompressed(total_uncompressed)?;

            let local_offset = local_offset_raw as usize;
            if local_offset >= cd_start || local_offset.checked_add(30).map_or(true, |end| end > cd_start)
            {
                return Err(CoreError::InvalidZip("local header outside data area"));
            }
            if !seen_local_offsets.insert(local_offset) {
                return Err(CoreError::InvalidZip("duplicate local header offset"));
            }
            if read_u32(&bytes, local_offset)? != 0x0403_4b50 {
                return Err(CoreError::InvalidZip("bad local header signature"));
            }
            let local_flags = read_u16(&bytes, local_offset + 6)?;
            let local_method = read_u16(&bytes, local_offset + 8)?;
            if local_flags & 0x0001 != 0 {
                return Err(CoreError::UnsupportedFormat("encrypted ZIP entries"));
            }
            if local_method != method {
                return Err(CoreError::InvalidZip(
                    "local and central compression methods differ",
                ));
            }
            let local_name_len = read_u16(&bytes, local_offset + 26)? as usize;
            let local_extra_len = read_u16(&bytes, local_offset + 28)? as usize;
            let local_name_start = local_offset + 30;
            let local_name_end = local_name_start
                .checked_add(local_name_len)
                .ok_or(CoreError::InvalidZip("local name overflow"))?;
            let data_start = local_name_end
                .checked_add(local_extra_len)
                .ok_or(CoreError::InvalidZip("local extra overflow"))?;
            let compressed_bytes = usize::try_from(compressed_size)
                .map_err(|_| CoreError::InvalidZip("compressed size overflow"))?;
            let data_end = data_start
                .checked_add(compressed_bytes)
                .ok_or(CoreError::InvalidZip("member data overflow"))?;
            if data_end > cd_start || local_name_end > cd_start {
                return Err(CoreError::InvalidZip("member data exceeds data area"));
            }
            if &bytes[local_name_start..local_name_end] != name_bytes {
                return Err(CoreError::InvalidZip(
                    "local and central member names differ",
                ));
            }
            let raw_sha256 = sha256(&bytes[data_start..data_end]);

            members.push(ZipMember {
                index,
                name: name.to_string(),
                normalized_name,
                is_directory,
                compression,
                compression_method: method,
                flags,
                crc32: crc,
                compressed_size,
                uncompressed_size,
                local_header_offset: local_offset_raw as u64,
                data_start,
                raw_copy_capable: true,
                raw_sha256,
            });
            pos = next;
        }
        if pos != cd_end {
            return Err(CoreError::InvalidZip(
                "central directory size does not match entries",
            ));
        }

        Ok(Self { bytes, members })
    }

    /// Every member in container order.
    #[must_use]
    pub fn members(&self) -> &[ZipMember] {
        &self.members
    }

    /// Exact container bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Finds a member by normalized name.
    #[must_use]
    pub fn find_normalized(&self, normalized: &str) -> Option<&ZipMember> {
        self.members
            .iter()
            .find(|member| member.normalized_name == normalized)
    }

    /// Streaming, bounded decompression of one member with CRC verification.
    pub fn read_member(&self, index: usize, limits: &Limits) -> Result<Vec<u8>, CoreError> {
        let member = self
            .members
            .get(index)
            .ok_or(CoreError::InvalidZip("unknown member index"))?;
        limits.check_part_uncompressed(member.uncompressed_size)?;
        let start = member.data_start;
        let end = start
            .checked_add(
                usize::try_from(member.compressed_size)
                    .map_err(|_| CoreError::InvalidZip("compressed size overflow"))?,
            )
            .ok_or(CoreError::InvalidZip("member data overflow"))?;
        let data = self
            .bytes
            .get(start..end)
            .ok_or(CoreError::InvalidZip("member data out of bounds"))?;

        let content = match member.compression {
            Compression::Stored => {
                if data.len() as u64 != member.uncompressed_size {
                    return Err(CoreError::InvalidZip("stored member size mismatch"));
                }
                data.to_vec()
            }
            Compression::Deflated => {
                let mut decoder = DeflateDecoder::new(data);
                let mut output: Vec<u8> = Vec::new();
                let mut buffer = [0u8; 8192];
                loop {
                    let read = decoder
                        .read(&mut buffer)
                        .map_err(|_| CoreError::InvalidZip("deflate stream failed"))?;
                    if read == 0 {
                        break;
                    }
                    let next_len = output
                        .len()
                        .checked_add(read)
                        .ok_or(CoreError::UnsafeSize("inflated size overflow"))?;
                    if next_len as u64 > member.uncompressed_size {
                        return Err(CoreError::InvalidZip(
                            "inflated data exceeds declared size",
                        ));
                    }
                    if next_len as u64 > limits.max_part_uncompressed_bytes {
                        return Err(CoreError::Limit {
                            counter: "part_uncompressed_bytes",
                            limit: limits.max_part_uncompressed_bytes,
                            found: next_len as u64,
                        });
                    }
                    output.extend_from_slice(&buffer[..read]);
                }
                if output.len() as u64 != member.uncompressed_size {
                    return Err(CoreError::InvalidZip("inflated size mismatch"));
                }
                output
            }
        };
        if crc32(&content) != member.crc32 {
            return Err(CoreError::InvalidZip("member CRC mismatch"));
        }
        Ok(content)
    }

    /// Reads a member by normalized name, returning `None` when absent.
    pub fn read_normalized(
        &self,
        normalized: &str,
        limits: &Limits,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        match self
            .members
            .iter()
            .position(|member| member.normalized_name == normalized)
        {
            Some(index) => self.read_member(index, limits).map(Some),
            None => Ok(None),
        }
    }
}

fn validate_member_name(name: &str) -> Result<(String, bool), CoreError> {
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

fn find_eocd(bytes: &[u8]) -> Result<usize, CoreError> {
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

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, CoreError> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or(CoreError::InvalidZip("truncated 16-bit field"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, CoreError> {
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
