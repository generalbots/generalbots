//! #4661 — Archive header/central-directory metadata parsers.

use super::registry::*;

#[derive(Debug, Clone)]
pub(super) struct ZipEntryInfo {
    pub(super) name: String,
    pub(super) size: u64,
    pub(super) compressed_size: u64,
    pub(super) modified: Option<String>,
    pub(super) encrypted: bool,
    pub(super) directory: bool,
}

#[derive(Debug, Default)]
pub(super) struct ZipInfo {
    pub(super) entries: Vec<ZipEntryInfo>,
    pub(super) entry_count: u32,
    pub(super) total_uncompressed: u64,
    pub(super) total_compressed: u64,
    pub(super) encrypted: bool,
    pub(super) encrypted_entries: u32,
    pub(super) truncated: bool,
    pub(super) corrupt: bool,
    pub(super) zip64: bool,
    pub(super) error: Option<String>,
}

pub(super) fn parse_zip(data: &[u8]) -> ZipInfo {
    let mut info = ZipInfo::default();
    if data.len() < 22 {
        info.corrupt = true;
        info.error = Some("zip-too-small".to_string());
        return info;
    }
    let min_eocd = data.len().saturating_sub(65_557);
    let mut eocd: Option<usize> = None;
    let mut pos = data.len() - 22;
    loop {
        if data[pos] == 0x50
            && data[pos + 1] == 0x4b
            && data[pos + 2] == 0x05
            && data[pos + 3] == 0x06
        {
            eocd = Some(pos);
            break;
        }
        if pos == min_eocd {
            break;
        }
        pos -= 1;
    }
    let Some(eocd) = eocd else {
        info.truncated = bytes_match(data, 0, b"PK\x03\x04");
        info.corrupt = !info.truncated;
        info.error = Some(
            if info.truncated {
                "zip-eocd-missing"
            } else {
                "zip-not-an-archive"
            }
            .to_string(),
        );
        return info;
    };
    let count = u16le(data, eocd + 10);
    let cd_size = u32le(data, eocd + 12);
    let cd_offset = u32le(data, eocd + 16);
    if count == 0xffff || cd_size == 0xffff_ffff || cd_offset == 0xffff_ffff {
        info.zip64 = true;
    }
    if cd_offset as usize >= data.len()
        || (cd_offset as usize).saturating_add(cd_size as usize) > data.len() + 22
    {
        info.truncated = true;
        info.error = Some("zip-central-directory-out-of-range".to_string());
        return info;
    }
    info.entry_count = count;
    let mut cursor = cd_offset as usize;
    let limit = (count as usize).min(MAX_ARCHIVE_ENTRIES);
    while info.entries.len() < limit && cursor + 46 <= data.len() {
        if !(data[cursor] == 0x50
            && data[cursor + 1] == 0x4b
            && data[cursor + 2] == 0x01
            && data[cursor + 3] == 0x02)
        {
            break;
        }
        let flags = u16le(data, cursor + 8);
        let time = u16le(data, cursor + 12);
        let date = u16le(data, cursor + 14);
        let csize = u32le(data, cursor + 20) as u64;
        let usize_ = u32le(data, cursor + 24) as u64;
        let name_len = u16le(data, cursor + 28) as usize;
        let extra_len = u16le(data, cursor + 30) as usize;
        let comment_len = u16le(data, cursor + 32) as usize;
        let name_start = cursor + 46;
        if name_start + name_len > data.len() {
            info.truncated = true;
            break;
        }
        let name = String::from_utf8_lossy(&data[name_start..name_start + name_len]).to_string();
        let directory = name.ends_with('/');
        let encrypted = flags & 1 != 0;
        if encrypted {
            info.encrypted = true;
            info.encrypted_entries += 1;
        }
        if !directory {
            info.total_uncompressed = info.total_uncompressed.saturating_add(usize_);
            info.total_compressed = info.total_compressed.saturating_add(csize);
        }
        info.entries.push(ZipEntryInfo {
            name,
            size: usize_,
            compressed_size: csize,
            modified: dos_time(time, date),
            encrypted,
            directory,
        });
        cursor = name_start + name_len + extra_len + comment_len;
    }
    if info.entries.len() < count as usize && info.entries.len() < limit {
        info.truncated = true;
    }
    if info.truncated && info.error.is_none() {
        info.error = Some("zip-entry-limit".to_string());
    }
    info
}

pub(super) fn dos_time(time: u32, date: u32) -> Option<String> {
    if date == 0 {
        return None;
    }
    let year = 1980 + ((date >> 9) & 0x7f);
    let month = (date >> 5) & 0x0f;
    let day = date & 0x1f;
    if month == 0 || day == 0 {
        return None;
    }
    let hour = (time >> 11) & 0x1f;
    let minute = (time >> 5) & 0x3f;
    let second = (time & 0x1f) * 2;
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"
    ))
}

pub(super) fn zip_markers_match(data: &[u8], markers: &[String]) -> bool {
    if markers.is_empty() {
        return false;
    }
    let zip = parse_zip(data);
    if zip.entries.is_empty() && zip.entry_count == 0 {
        return false;
    }
    for marker in markers {
        let matched_name = zip.entries.iter().any(|entry| {
            entry.name == *marker
                || entry.name.starts_with(&format!("{marker}/"))
                || entry.name.ends_with(&format!("/{marker}"))
                || (marker.ends_with('/') && entry.name.starts_with(marker.as_str()))
        });
        if matched_name {
            return true;
        }
        if marker.starts_with("application/vnd.") && contains_text_bounded(data, marker) {
            return true;
        }
    }
    false
}


pub(super) fn safe_ratio(compressed: u64, uncompressed: u64) -> Option<f64> {
    if uncompressed == 0 || compressed == 0 {
        return None;
    }
    Some(((uncompressed as f64 / compressed as f64) * 100.0).round() / 100.0)
}

pub(super) fn top_level_names(entries: &[ZipEntryInfo]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for entry in entries {
        let top = entry.name.split('/').next().unwrap_or("");
        if !top.is_empty() && seen.insert(top.to_string()) && out.len() < MAX_TOP_LEVEL_NAMES {
            out.push(top.to_string());
        }
    }
    out
}

pub(super) fn zip_archive_json(info: &ZipInfo, format_id: &str) -> serde_json::Value {
    let entries: Vec<serde_json::Value> = info
        .entries
        .iter()
        .map(|entry| {
            serde_json::json!({
                "name": entry.name.as_str(),
                "size": entry.size,
                "compressedSize": entry.compressed_size,
                "modified": entry.modified.as_deref(),
                "encrypted": entry.encrypted,
                "directory": entry.directory
            })
        })
        .collect();
    serde_json::json!({
        "format": format_id,
        "entryCount": info.entry_count,
        "parsedEntries": info.entries.len(),
        "totalUncompressed": info.total_uncompressed,
        "totalCompressed": info.total_compressed,
        "ratio": safe_ratio(info.total_compressed, info.total_uncompressed),
        "encrypted": info.encrypted,
        "encryptedEntries": info.encrypted_entries,
        "topLevelNames": top_level_names(&info.entries),
        "entries": entries,
        "truncated": info.truncated,
        "corrupt": info.corrupt,
        "zip64": info.zip64,
        "warning": info.error.as_deref()
    })
}

pub(super) fn parse_tar(data: &[u8]) -> serde_json::Value {
    let mut entries = Vec::new();
    let mut total_size: u64 = 0;
    let mut offset = 0usize;
    let mut truncated = false;
    let mut corrupt = false;
    let scan_limit = data.len().min(MAX_TAR_SCAN_BYTES);
    while offset + 512 <= scan_limit && entries.len() < MAX_ARCHIVE_ENTRIES {
        let header = &data[offset..offset + 512];
        if header.iter().all(|byte| *byte == 0) {
            break;
        }
        let mut name = ascii(data, offset, 100);
        let prefix = ascii(data, offset + 345, 155);
        if !prefix.is_empty() {
            name = format!("{prefix}/{name}");
        }
        let size_field = ascii(data, offset + 124, 12)
            .trim_matches('\0')
            .trim()
            .to_string();
        let size = u64::from_str_radix(size_field.trim(), 8).unwrap_or(0);
        let mtime = u64::from_str_radix(
            ascii(data, offset + 136, 12).trim_matches('\0').trim(),
            8,
        )
        .unwrap_or(0);
        let typeflag = if data[offset + 156] == 0 {
            '0'
        } else {
            data[offset + 156] as char
        };
        entries.push(serde_json::json!({
            "name": name,
            "size": size,
            "compressedSize": size,
            "modified": if mtime > 0 { Some(mtime.to_string()) } else { None },
            "directory": typeflag == '5',
            "encrypted": false
        }));
        if typeflag != '5' {
            total_size = total_size.saturating_add(size);
        }
        offset = offset.saturating_add(512);
        if offset.saturating_add(size as usize) > data.len() {
            truncated = true;
            break;
        }
        let padded = ((size as usize) + 511) / 512 * 512;
        offset = offset.saturating_add(padded);
    }
    if entries.is_empty() && !data.is_empty() {
        corrupt = true;
    }
    let tops: Vec<String> = entries
        .iter()
        .filter_map(|entry| {
            entry
                .get("name")
                .and_then(|value| value.as_str())
                .map(|name| name.split('/').next().unwrap_or("").to_string())
        })
        .collect();
    let mut seen = std::collections::HashSet::new();
    let top_level: Vec<String> = tops
        .into_iter()
        .filter(|name| !name.is_empty() && seen.insert(name.clone()))
        .take(MAX_TOP_LEVEL_NAMES)
        .collect();
    serde_json::json!({
        "format": "tar",
        "entryCount": entries.len(),
        "totalUncompressed": total_size,
        "totalCompressed": data.len(),
        "ratio": safe_ratio(data.len() as u64, total_size),
        "encrypted": false,
        "topLevelNames": top_level,
        "entries": entries,
        "truncated": truncated,
        "corrupt": corrupt,
        "warning": if corrupt { Some("tar-corrupt") } else if truncated { Some("tar-truncated") } else { None }
    })
}

pub(super) fn parse_gzip(data: &[u8], format_id: &str) -> serde_json::Value {
    let mut archive = serde_json::json!({
        "format": format_id,
        "entryCount": null,
        "totalUncompressed": null,
        "totalCompressed": data.len(),
        "ratio": null,
        "encrypted": false,
        "topLevelNames": [],
        "entries": [],
        "truncated": false,
        "corrupt": false,
        "warning": null
    });
    if data.len() < 18 {
        if let Some(obj) = archive.as_object_mut() {
            obj.insert("truncated".to_string(), serde_json::json!(true));
            obj.insert("warning".to_string(), serde_json::json!("gzip-too-small"));
        }
        return archive;
    }
    let flags = data[3];
    let mtime = u32le(data, 4);
    let mut pos = 10usize;
    let mut original_name: Option<String> = None;
    if flags & 4 != 0 && pos + 2 <= data.len() {
        let xlen = u16le(data, pos) as usize;
        pos += 2 + xlen;
    }
    if flags & 8 != 0 {
        let start = pos;
        while pos < data.len() && data[pos] != 0 {
            pos += 1;
        }
        if pos >= data.len() {
            if let Some(obj) = archive.as_object_mut() {
                obj.insert("truncated".to_string(), serde_json::json!(true));
            }
        } else {
            original_name = Some(ascii(data, start, pos - start));
        }
    }
    let isize_ = u32le(data, data.len() - 4) as u64;
    if let Some(obj) = archive.as_object_mut() {
        obj.insert("originalName".to_string(), serde_json::json!(original_name));
        obj.insert(
            "modified".to_string(),
            serde_json::json!(if mtime > 0 { Some(mtime.to_string()) } else { None }),
        );
        obj.insert("totalUncompressed".to_string(), serde_json::json!(isize_));
        obj.insert(
            "ratio".to_string(),
            serde_json::json!(safe_ratio(data.len() as u64, isize_)),
        );
    }
    archive
}

pub(super) fn parse_7z(data: &[u8]) -> serde_json::Value {
    let mut truncated = false;
    let mut warning: Option<&str> = None;
    let mut version: Option<String> = None;
    let mut header_size: u64 = 0;
    let mut header_encoded = false;
    let mut encrypted: Option<bool> = None;
    if data.len() < 32 {
        truncated = true;
        warning = Some("7z-too-small");
    } else {
        version = Some(format!("{}.{}", data[6], data[7]));
        let next_offset = u64le(data, 12);
        header_size = u64le(data, 20);
        if header_size > 0 && next_offset.saturating_add(header_size).saturating_add(32) > data.len() as u64 + 4 {
            truncated = true;
            warning = Some("7z-header-out-of-range");
        }
        if header_size > 0 {
            if let Ok(start) = usize::try_from(next_offset.saturating_add(32)) {
                if start < data.len() {
                    if data[start] == 0x17 {
                        header_encoded = true;
                    }
                    let scan_len = usize::try_from(header_size.min(4096)).unwrap_or(0);
                    let end = start.saturating_add(scan_len).min(data.len());
                    let header = &data[start..end];
                    if header.windows(4).any(|w| w == &[0x06u8, 0xf1, 0x07, 0x01][..]) {
                        encrypted = Some(true);
                    }
                }
            }
        }
    }
    serde_json::json!({
        "format": "7z",
        "version": version,
        "entryCount": null,
        "totalUncompressed": null,
        "totalCompressed": data.len(),
        "ratio": null,
        "encrypted": encrypted,
        "headerEncoded": header_encoded,
        "nextHeaderSize": header_size,
        "topLevelNames": [],
        "entries": [],
        "truncated": truncated,
        "corrupt": false,
        "warning": warning
    })
}

pub(super) fn parse_rar(data: &[u8]) -> serde_json::Value {
    let is_v5 = bytes_match(data, 0, &hex_decode("526172211A070100"));
    let is_v4 = bytes_match(data, 0, &hex_decode("526172211A0700"));
    let mut truncated = false;
    let mut corrupt = false;
    let mut encrypted: Option<bool> = None;
    if !is_v5 && !is_v4 {
        corrupt = true;
    } else if is_v5 {
        if data.len() < 16 {
            truncated = true;
        } else {
            encrypted = Some(false);
        }
    } else if data.len() < 14 {
        truncated = true;
    } else {
        let head_type = data[9];
        let flags = u16le(data, 10);
        encrypted = Some(head_type == 0x7b || (head_type == 0x73 && (flags & 0x0080) != 0));
    }
    serde_json::json!({
        "format": "rar",
        "version": if is_v5 { Some("5") } else if is_v4 { Some("4") } else { None },
        "entryCount": null,
        "totalCompressed": data.len(),
        "encrypted": encrypted,
        "topLevelNames": [],
        "entries": [],
        "truncated": truncated,
        "corrupt": corrupt,
        "warning": if corrupt { Some("rar-signature") } else if truncated { Some("rar-truncated") } else { None }
    })
}
