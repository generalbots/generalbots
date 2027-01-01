//! #4661 — Bounded LZ4, Bzip2, CAB and CPIO header metadata.

use super::super::archive::safe_ratio;
use super::super::registry::*;

use super::gzip::empty_archive;

pub(super) fn parse_lz4(data: &[u8]) -> serde_json::Value {
    let mut archive = empty_archive("lz4", data.len());
    if data.len() < 7 {
        archive.insert("truncated".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("lz4-too-small"));
        return serde_json::Value::Object(archive);
    }
    if !bytes_match(data, 0, &hex_decode("04224D18")) {
        archive.insert("corrupt".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("lz4-signature"));
        return serde_json::Value::Object(archive);
    }
    let flg = data[4];
    let bd = data[5];
    if (flg >> 6) & 3 != 1 {
        archive.insert("corrupt".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("lz4-version"));
        return serde_json::Value::Object(archive);
    }
    let has_content_size = flg & 0x08 != 0;
    let content_checksum = flg & 0x04 != 0;
    let has_dict = flg & 0x01 != 0;
    let block_max = match (bd >> 4) & 7 {
        4 => Some(64u64),
        5 => Some(256),
        6 => Some(1024),
        7 => Some(4096),
        _ => None,
    };
    let mut pos = 6usize;
    let mut total_uncompressed: Option<u64> = None;
    if has_content_size {
        if pos + 8 > data.len() {
            archive.insert("truncated".into(), serde_json::json!(true));
            archive.insert("warning".into(), serde_json::json!("lz4-header-truncated"));
            return serde_json::Value::Object(archive);
        }
        total_uncompressed = Some(u64le(data, pos));
        pos += 8;
    }
    if has_dict {
        if pos + 4 > data.len() {
            archive.insert("truncated".into(), serde_json::json!(true));
            archive.insert("warning".into(), serde_json::json!("lz4-header-truncated"));
            return serde_json::Value::Object(archive);
        }
        pos += 4;
    }
    if pos >= data.len() {
        archive.insert("truncated".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("lz4-header-truncated"));
        return serde_json::Value::Object(archive);
    }
    archive.insert("blockMaxSize".into(), serde_json::json!(block_max));
    archive.insert(
        "totalUncompressed".into(),
        serde_json::json!(total_uncompressed),
    );
    archive.insert(
        "ratio".into(),
        serde_json::json!(total_uncompressed
            .and_then(|size| safe_ratio(data.len() as u64, size))),
    );
    archive.insert(
        "streamCheck".into(),
        if content_checksum {
            serde_json::json!("XXH32")
        } else {
            serde_json::Value::Null
        },
    );
    serde_json::Value::Object(archive)
}

pub(super) fn parse_bzip2(data: &[u8], format_id: &str) -> serde_json::Value {
    let mut archive = empty_archive(format_id, data.len());
    if data.len() < 10 {
        archive.insert("truncated".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("bzip2-too-small"));
        return serde_json::Value::Object(archive);
    }
    if !bytes_match(data, 0, b"BZh") || data[3] < b'1' || data[3] > b'9' {
        archive.insert("corrupt".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("bzip2-signature"));
        return serde_json::Value::Object(archive);
    }
    let level = data[3] - b'0';
    archive.insert("compressionLevel".into(), serde_json::json!(level));
    archive.insert(
        "formatVersion".into(),
        serde_json::json!(format!("BZh{level}")),
    );
    archive.insert(
        "blockSize".into(),
        serde_json::json!(u64::from(level) * 100_000),
    );
    if !bytes_match(data, 4, &hex_decode("314159265359")) {
        archive.insert("corrupt".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("bzip2-block-magic"));
    }
    serde_json::Value::Object(archive)
}

pub(super) fn parse_cab(data: &[u8]) -> serde_json::Value {
    let mut archive = empty_archive("cab", data.len());
    if data.len() < 36 {
        archive.insert("truncated".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("cab-too-small"));
        return serde_json::Value::Object(archive);
    }
    if !bytes_match(data, 0, b"MSCF") {
        archive.insert("corrupt".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("cab-signature"));
        return serde_json::Value::Object(archive);
    }
    let cabinet_size = u32le(data, 8);
    let coff_files = u32le(data, 16);
    let minor = data[24];
    let major = data[25];
    let folders = u16le(data, 26);
    let files = u16le(data, 28);
    archive.insert(
        "formatVersion".into(),
        serde_json::json!(format!("{major}.{minor}")),
    );
    archive.insert("entryCount".into(), serde_json::json!(files));
    archive.insert("blocks".into(), serde_json::json!(folders));
    archive.insert("coffFiles".into(), serde_json::json!(coff_files));
    if cabinet_size > 0 {
        archive.insert("totalCompressed".into(), serde_json::json!(cabinet_size));
    }
    if cabinet_size as usize > data.len() {
        archive.insert("truncated".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("cab-truncated"));
    }
    serde_json::Value::Object(archive)
}

fn oct_ascii(data: &[u8], start: usize, len: usize) -> Option<u64> {
    let text = ascii(data, start, len);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    u64::from_str_radix(trimmed, 8).ok()
}

fn hex_ascii(data: &[u8], start: usize, len: usize) -> Option<u64> {
    let text = ascii(data, start, len);
    u64::from_str_radix(text.trim(), 16).ok()
}

pub(super) fn parse_cpio(data: &[u8], format_id: &str) -> serde_json::Value {
    let mut archive = empty_archive(format_id, data.len());
    let newc = bytes_match(data, 0, b"070701") || bytes_match(data, 0, b"070702");
    let odc = bytes_match(data, 0, b"070707");
    if !newc && !odc {
        archive.insert("corrupt".into(), serde_json::json!(true));
        archive.insert("warning".into(), serde_json::json!("cpio-signature"));
        return serde_json::Value::Object(archive);
    }
    archive.insert(
        "formatVersion".into(),
        serde_json::json!(if newc { "newc" } else { "odc" }),
    );
    let mut entries = Vec::new();
    let mut total_uncompressed = 0u64;
    let mut truncated = false;
    let mut corrupt = false;
    let mut seen_trailer = false;
    let mut pos = 0usize;
    let mut seen_top = std::collections::HashSet::new();
    let mut top_names = Vec::new();
    if newc {
        while pos + 110 <= data.len() && entries.len() < MAX_ARCHIVE_ENTRIES {
            let magic = ascii(data, pos, 6);
            if magic != "070701" && magic != "070702" {
                corrupt = true;
                break;
            }
            let mode = hex_ascii(data, pos + 14, 8).unwrap_or(0);
            let Some(file_size) = hex_ascii(data, pos + 54, 8) else {
                corrupt = true;
                break;
            };
            let Some(name_size) = hex_ascii(data, pos + 94, 8) else {
                corrupt = true;
                break;
            };
            if name_size == 0 {
                corrupt = true;
                break;
            }
            let name_start = pos + 110;
            let name_len = name_size as usize;
            if name_start.saturating_add(name_len) > data.len() {
                truncated = true;
                break;
            }
            let name = String::from_utf8_lossy(
                &data[name_start..name_start + name_len.saturating_sub(1)],
            )
            .to_string();
            if name == "TRAILER!!!" {
                seen_trailer = true;
                break;
            }
            let directory = (mode & 0xf000) == 0x4000;
            if !directory {
                total_uncompressed = total_uncompressed.saturating_add(file_size);
            }
            let top = name.split('/').next().unwrap_or("").to_string();
            if !top.is_empty() && seen_top.insert(top.clone()) && top_names.len() < MAX_TOP_LEVEL_NAMES {
                top_names.push(top);
            }
            entries.push(serde_json::json!({
                "name": name,
                "size": if directory { 0 } else { file_size },
                "compressedSize": if directory { 0 } else { file_size },
                "modified": null,
                "directory": directory,
                "encrypted": false
            }));
            let next = name_start
                .saturating_add(name_len)
                .saturating_add(if directory { 0 } else { file_size as usize });
            let next = (next + 3) & !3;
            if next > data.len() {
                truncated = true;
                break;
            }
            pos = next;
        }
    } else {
        while pos + 76 <= data.len() && entries.len() < MAX_ARCHIVE_ENTRIES {
            if ascii(data, pos, 6) != "070707" {
                corrupt = true;
                break;
            }
            let mode = oct_ascii(data, pos + 18, 6).unwrap_or(0);
            let Some(name_size) = oct_ascii(data, pos + 59, 6) else {
                corrupt = true;
                break;
            };
            let Some(file_size) = oct_ascii(data, pos + 65, 11) else {
                corrupt = true;
                break;
            };
            if name_size == 0 {
                corrupt = true;
                break;
            }
            let name_start = pos + 76;
            let name_len = name_size as usize;
            if name_start.saturating_add(name_len) > data.len() {
                truncated = true;
                break;
            }
            let name = String::from_utf8_lossy(
                &data[name_start..name_start + name_len.saturating_sub(1)],
            )
            .to_string();
            if name == "TRAILER!!!" {
                seen_trailer = true;
                break;
            }
            let directory = (mode & 0xf000) == 0x4000;
            if !directory {
                total_uncompressed = total_uncompressed.saturating_add(file_size);
            }
            let top = name.split('/').next().unwrap_or("").to_string();
            if !top.is_empty() && seen_top.insert(top.clone()) && top_names.len() < MAX_TOP_LEVEL_NAMES {
                top_names.push(top);
            }
            entries.push(serde_json::json!({
                "name": name,
                "size": if directory { 0 } else { file_size },
                "compressedSize": if directory { 0 } else { file_size },
                "modified": null,
                "directory": directory,
                "encrypted": false
            }));
            pos = name_start
                .saturating_add(name_len)
                .saturating_add(if directory { 0 } else { file_size as usize });
            if pos > data.len() {
                truncated = true;
                break;
            }
        }
    }
    if entries.is_empty() && !seen_trailer && !data.is_empty() {
        corrupt = true;
    }
    archive.insert("entryCount".into(), serde_json::json!(entries.len()));
    archive.insert("parsedEntries".into(), serde_json::json!(entries.len()));
    archive.insert(
        "totalUncompressed".into(),
        serde_json::json!(total_uncompressed),
    );
    archive.insert(
        "ratio".into(),
        serde_json::json!(safe_ratio(data.len() as u64, total_uncompressed)),
    );
    archive.insert("entries".into(), serde_json::json!(entries));
    archive.insert("topLevelNames".into(), serde_json::json!(top_names));
    archive.insert("truncated".into(), serde_json::json!(truncated));
    archive.insert("corrupt".into(), serde_json::json!(corrupt));
    if corrupt {
        archive.insert("warning".into(), serde_json::json!("cpio-corrupt"));
    } else if truncated {
        archive.insert("warning".into(), serde_json::json!("cpio-truncated"));
    }
    serde_json::Value::Object(archive)
}

