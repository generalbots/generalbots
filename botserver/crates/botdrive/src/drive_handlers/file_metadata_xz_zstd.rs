//! #4661 — Bounded XZ index and Zstandard frame metadata.

use super::super::archive::safe_ratio;
use super::super::registry::*;

use super::gzip::empty_archive;

struct VliReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> VliReader<'a> {
    fn vli(&mut self) -> Option<u64> {
        let mut value = 0u64;
        let mut shift = 0u32;
        for _ in 0..9 {
            let byte = *self.data.get(self.pos)?;
            self.pos += 1;
            value = value.saturating_add(u64::from(byte & 0x7f).saturating_mul(1u64 << shift));
            if byte & 0x80 == 0 {
                return Some(value);
            }
            shift += 7;
        }
        None
    }
}

pub(crate) fn parse_xz(data: &[u8], format_id: &str) -> serde_json::Value {
    let mut archive = empty_archive(format_id, data.len());
    archive.insert("formatVersion".into(), serde_json::json!("XZ"));
    if data.len() < 24 {
        archive.insert("truncated".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("xz-too-small"));
        return serde_json::Value::Object(archive);
    }
    if !bytes_match(data, 0, &hex_decode("FD377A585A00")) {
        archive.insert("corrupt".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("xz-signature"));
        return serde_json::Value::Object(archive);
    }
    let header_flags = (u16::from(data[6]) << 8) | u16::from(data[7]);
    let check_id = header_flags & 0x0f;
    let check_name = match check_id {
        0 => "none",
        1 => "CRC32",
        4 => "CRC64",
        10 => "SHA-256",
        _ => "unknown",
    };
    archive.insert("streamCheck".into(), serde_json::json!(check_name));
    if data[data.len() - 2] != 0x59 || data[data.len() - 1] != 0x5a {
        archive.insert("truncated".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("xz-footer-missing"));
        return serde_json::Value::Object(archive);
    }
    let footer_start = data.len() - 12;
    let footer_flags = (u16::from(data[footer_start + 8]) << 8) | u16::from(data[footer_start + 9]);
    if footer_flags != header_flags {
        archive.insert("corrupt".into(), serde_json::json!(true));
        archive.insert(
            "warning".into(),
            serde_json::json!("xz-stream-flags-mismatch"),
        );
        return serde_json::Value::Object(archive);
    }
    let backward_size = u64::from(u32le(data, footer_start + 4));
    let index_size = backward_size.saturating_add(1).saturating_mul(4);
    if index_size < 8 || index_size > footer_start as u64 {
        archive.insert("corrupt".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("xz-index-invalid"));
        return serde_json::Value::Object(archive);
    }
    let index_start = footer_start - index_size as usize;
    if index_start < 12 || data[index_start] != 0 {
        archive.insert("corrupt".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("xz-index-invalid"));
        return serde_json::Value::Object(archive);
    }
    let mut reader = VliReader {
        data,
        pos: index_start + 1,
    };
    let Some(count) = reader.vli() else {
        archive.insert("corrupt".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("xz-index-invalid"));
        return serde_json::Value::Object(archive);
    };
    if count > 100_000 {
        archive.insert("corrupt".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("xz-index-invalid"));
        return serde_json::Value::Object(archive);
    }
    let mut total_uncompressed = 0u64;
    for _ in 0..count {
        let Some(_unpadded) = reader.vli() else {
            archive.insert("corrupt".into(), serde_json::json!(true));
            archive.insert("warning".into(), serde_json::json!("xz-index-truncated"));
            return serde_json::Value::Object(archive);
        };
        let Some(unpacked) = reader.vli() else {
            archive.insert("corrupt".into(), serde_json::json!(true));
            archive.insert("warning".into(), serde_json::json!("xz-index-truncated"));
            return serde_json::Value::Object(archive);
        };
        total_uncompressed = total_uncompressed.saturating_add(unpacked);
    }
    archive.insert("blocks".into(), serde_json::json!(count));
    archive.insert(
        "totalUncompressed".into(),
        serde_json::json!(total_uncompressed),
    );
    archive.insert(
        "ratio".into(),
        serde_json::json!(safe_ratio(data.len() as u64, total_uncompressed)),
    );
    serde_json::Value::Object(archive)
}

pub(crate) fn parse_zstd(data: &[u8]) -> serde_json::Value {
    let mut archive = empty_archive("zst", data.len());
    if data.len() < 5 {
        archive.insert("truncated".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("zstd-too-small"));
        return serde_json::Value::Object(archive);
    }
    if !bytes_match(data, 0, &hex_decode("28B52FFD")) {
        archive.insert("corrupt".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("zstd-signature"));
        return serde_json::Value::Object(archive);
    }
    let mut pos = 0usize;
    let mut frames = 0u64;
    let mut total_uncompressed = 0u64;
    let mut has_size = false;
    let mut checksum = false;
    let mut truncated = false;
    while pos + 4 <= data.len() {
        let magic = u32le(data, pos);
        if (magic & 0xffff_fff0) == 0x184d_2a50 {
            if pos + 8 > data.len() {
                truncated = true;
                break;
            }
            let skip = u32le(data, pos + 4) as usize;
            pos = pos.saturating_add(8).saturating_add(skip);
            if pos > data.len() {
                truncated = true;
                break;
            }
            continue;
        }
        if magic != 0xfd2f_b528 {
            if frames == 0 {
                archive.insert("corrupt".into(), serde_json::json!(true));
            }
            break;
        }
        if pos + 5 > data.len() {
            truncated = true;
            break;
        }
        frames += 1;
        let fhd = data[pos + 4];
        pos += 5;
        let fcs_flag = (fhd >> 6) & 3;
        let single_segment = (fhd >> 5) & 1;
        let content_checksum = (fhd >> 2) & 1;
        let dict_flag = fhd & 3;
        if content_checksum != 0 {
            checksum = true;
        }
        if single_segment == 0 {
            pos += 1;
        }
        let dict_size = match dict_flag {
            1 => 1,
            2 => 2,
            3 => 4,
            _ => 0,
        };
        if pos.saturating_add(dict_size) > data.len() {
            truncated = true;
            break;
        }
        pos += dict_size;
        let fcs_size = match fcs_flag {
            0 => {
                if single_segment != 0 {
                    1
                } else {
                    0
                }
            }
            1 => 2,
            2 => 4,
            _ => 8,
        };
        if pos.saturating_add(fcs_size) > data.len() {
            truncated = true;
            break;
        }
        match fcs_size {
            1 => {
                total_uncompressed += u64::from(data[pos]);
                has_size = true;
            }
            2 => {
                total_uncompressed += u64::from(u16le(data, pos)) + 256;
                has_size = true;
            }
            4 => {
                total_uncompressed += u64::from(u32le(data, pos));
                has_size = true;
            }
            8 => {
                total_uncompressed = total_uncompressed.saturating_add(u64le(data, pos));
                has_size = true;
            }
            _ => {}
        }
        pos += fcs_size;
        let mut last = false;
        while !last {
            if pos + 3 > data.len() {
                truncated = true;
                break;
            }
            let bh = u32::from(data[pos])
                | (u32::from(data[pos + 1]) << 8)
                | (u32::from(data[pos + 2]) << 16);
            pos += 3;
            last = bh & 1 != 0;
            let block_type = (bh >> 1) & 3;
            let block_size = (bh >> 3) as usize;
            let data_len = if block_type == 1 { 1 } else { block_size };
            pos = pos.saturating_add(data_len);
            if pos > data.len() {
                truncated = true;
                break;
            }
            if last && content_checksum != 0 {
                pos = pos.saturating_add(4);
                if pos > data.len() {
                    truncated = true;
                    break;
                }
            }
        }
        if truncated {
            break;
        }
    }
    archive.insert("blocks".into(), serde_json::json!(frames));
    archive.insert(
        "totalUncompressed".into(),
        if has_size {
            serde_json::json!(total_uncompressed)
        } else {
            serde_json::Value::Null
        },
    );
    archive.insert(
        "ratio".into(),
        if has_size {
            serde_json::json!(safe_ratio(data.len() as u64, total_uncompressed))
        } else {
            serde_json::Value::Null
        },
    );
    archive.insert(
        "streamCheck".into(),
        if checksum {
            serde_json::json!("XXH64")
        } else {
            serde_json::Value::Null
        },
    );
    if truncated {
        archive.insert("truncated".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("zstd-truncated"));
    }
    serde_json::Value::Object(archive)
}

