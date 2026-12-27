//! #4663 — ZIP listing, extraction and bounded ZIP creation.
//!
//! Listing uses `zip::ZipArchive` so ZIP64 and all methods the crate decodes
//! are reflected accurately; a small central-directory scan recovers DOS
//! timestamps and encryption flags. Extraction always validates every entry
//! name/mode/size/ratio before returning bytes, and creation writes through a
//! bounded in-memory sink.

use super::archive_format::FormatSpec;
use super::archive_safe::*;
use super::archive_types::*;
use std::io::{Cursor, Read, Write};

#[derive(Debug, Clone, Default)]
struct CentralMeta {
    encrypted: bool,
    method: u16,
    time: u16,
    date: u16,
}

fn read_u16(data: &[u8], offset: usize) -> u32 {
    if offset + 2 > data.len() {
        return 0;
    }
    u32::from(data[offset]) | (u32::from(data[offset + 1]) << 8)
}

fn read_u32(data: &[u8], offset: usize) -> u32 {
    if offset + 4 > data.len() {
        return 0;
    }
    u32::from(data[offset])
        | (u32::from(data[offset + 1]) << 8)
        | (u32::from(data[offset + 2]) << 16)
        | (u32::from(data[offset + 3]) << 24)
}

fn read_u64(data: &[u8], offset: usize) -> u64 {
    u64::from(read_u32(data, offset)) | (u64::from(read_u32(data, offset + 4)) << 32)
}

fn dos_time(time: u32, date: u32) -> Option<String> {
    if date == 0 {
        return None;
    }
    let year = 1980 + ((date >> 9) & 0x7f);
    let month = (date >> 5) & 0x0f;
    let day = date & 0x1f;
    if month == 0 || day == 0 || month > 12 || day > 31 {
        return None;
    }
    let hour = (time >> 11) & 0x1f;
    let minute = (time >> 5) & 0x3f;
    let second = (time & 0x1f) * 2;
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"
    ))
}

fn compression_label(method: u32) -> Option<String> {
    match method {
        0 => Some("none".to_string()),
        8 => Some("deflate".to_string()),
        9 => Some("deflate64".to_string()),
        12 => Some("bzip2".to_string()),
        14 => Some("lzma".to_string()),
        93 => Some("zstd".to_string()),
        99 => Some("aes".to_string()),
        other => Some(format!("method-{other}")),
    }
}

fn find_eocd(data: &[u8]) -> Option<usize> {
    if data.len() < 22 {
        return None;
    }
    let min = data.len().saturating_sub(65_557);
    let mut pos = data.len() - 22;
    loop {
        if data[pos] == 0x50
            && data[pos + 1] == 0x4b
            && data[pos + 2] == 0x05
            && data[pos + 3] == 0x06
        {
            return Some(pos);
        }
        if pos == min {
            return None;
        }
        pos -= 1;
    }
}

fn central_slice(data: &[u8], eocd: usize) -> Option<(usize, usize)> {
    let mut count = read_u16(data, eocd + 10) as usize;
    let mut cd_size = read_u32(data, eocd + 12) as usize;
    let mut cd_offset = read_u32(data, eocd + 16) as usize;
    if count == 0xffff || cd_size == 0xffff_ffff || cd_offset == 0xffff_ffff {
        if eocd >= 20 && data[eocd - 20..].starts_with(b"PK\x06\x07") {
            let zip64_eocd = read_u64(data, eocd - 12) as usize;
            if zip64_eocd + 56 <= data.len()
                && data[zip64_eocd..].starts_with(b"PK\x06\x06")
            {
                count = read_u64(data, zip64_eocd + 32) as usize;
                cd_size = read_u64(data, zip64_eocd + 40) as usize;
                cd_offset = read_u64(data, zip64_eocd + 48) as usize;
            }
        }
    }
    let end = cd_offset.checked_add(cd_size)?;
    if cd_offset >= data.len() || end > data.len() {
        return None;
    }
    Some((count, cd_offset))
}

fn central_meta(data: &[u8]) -> Vec<CentralMeta> {
    let mut out = Vec::new();
    let Some(eocd) = find_eocd(data) else {
        return out;
    };
    let Some((count, mut cursor)) = central_slice(data, eocd) else {
        return out;
    };
    let limit = count.min(ARCHIVE_MAX_ENTRIES);
    while out.len() < limit && cursor + 46 <= data.len() {
        if !data[cursor..].starts_with(b"PK\x01\x02") {
            break;
        }
        let flags = read_u16(data, cursor + 8);
        let method = read_u16(data, cursor + 10) as u16;
        let time = read_u16(data, cursor + 12) as u16;
        let date = read_u16(data, cursor + 14) as u16;
        let name_len = read_u16(data, cursor + 28) as usize;
        let extra_len = read_u16(data, cursor + 30) as usize;
        let comment_len = read_u16(data, cursor + 32) as usize;
        out.push(CentralMeta {
            encrypted: flags & 1 != 0,
            method,
            time,
            date,
        });
        let Some(next) = cursor
            .checked_add(46)
            .and_then(|v| v.checked_add(name_len))
            .and_then(|v| v.checked_add(extra_len))
            .and_then(|v| v.checked_add(comment_len))
        else {
            break;
        };
        cursor = next;
    }
    out
}

fn corrupt(message: impl Into<String>) -> ArchiveIssue {
    ArchiveIssue::new("corrupt_archive", message)
}

pub(crate) fn list_zip(data: &[u8], spec: &FormatSpec) -> ArchiveResult<ArchiveSummary> {
    let mut summary = ArchiveSummary::base(
        spec.id,
        spec.name,
        spec.extensions,
        spec.capabilities(),
        data.len() as u64,
    );
    let meta = central_meta(data);
    let cursor = Cursor::new(data);
    let mut archive = match zip::ZipArchive::new(cursor) {
        Ok(archive) => archive,
        Err(error) => {
            let message = error.to_string();
            let lower = message.to_ascii_lowercase();
            if lower.contains("password") || lower.contains("encrypt") {
                summary.set_status("encrypted", Some("encrypted_archive"), Some("encrypted_archive"));
            } else if data.starts_with(b"PK\x03\x04") {
                summary.set_status("truncated", Some("truncated_archive"), Some("zip-eocd-missing"));
            } else {
                summary.set_status("corrupt", Some("corrupt_archive"), Some("zip-not-an-archive"));
            }
            return Ok(summary);
        }
    };
    let total = archive.len().min(ARCHIVE_MAX_ENTRIES);
    let mut entries = Vec::with_capacity(total);
    let mut encrypted_any = false;
    let truncated = archive.len() > ARCHIVE_MAX_ENTRIES;
    for index in 0..total {
        let entry = match archive.by_index(index) {
            Ok(entry) => entry,
            Err(error) => {
                let warning = format!("zip-entry-read: {error}");
                summary.set_status(
                    "corrupt",
                    Some("corrupt_archive"),
                    Some(warning.as_str()),
                );
                break;
            }
        };
        let name = match entry.name() {
            Ok(name) => name.to_string(),
            Err(error) => {
                let warning = format!("zip-entry-name: {error}");
                summary.set_status(
                    "corrupt",
                    Some("corrupt_archive"),
                    Some(warning.as_str()),
                );
                break;
            }
        };
        let directory = entry.is_dir()
            || name.ends_with('/')
            || entry.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o040000);
        let entry_type = classify_mode(directory, entry.unix_mode());
        let meta_item = meta.get(index);
        let encrypted = meta_item.map(|item| item.encrypted).unwrap_or(false);
        if encrypted {
            encrypted_any = true;
        }
        let method = meta_item
            .map(|item| item.method)
            .map(|method| compression_label(u32::from(method)))
            .unwrap_or_default();
        let modified = meta_item.and_then(|item| dos_time(u32::from(item.time), u32::from(item.date)));
        let current = ArchiveEntry {
            name,
            size: entry.size(),
            compressed_size: entry.compressed_size(),
            modified,
            encrypted,
            directory,
            entry_type: entry_type.to_string(),
            compression: method,
        };
        entries.push(current);
    }
    summary.entries = entries;
    summary.refresh_totals();
    if encrypted_any {
        summary.set_status("encrypted", Some("encrypted_archive"), Some("encrypted_archive"));
    } else if truncated {
        summary.set_status("truncated", Some("truncated_archive"), Some("zip-entry-limit"));
    }
    Ok(summary)
}

fn selected_matches(name: &str, selected: Option<&[String]>) -> bool {
    let Some(selected) = selected else {
        return true;
    };
    let trimmed = name.trim_end_matches('/');
    selected
        .iter()
        .any(|wanted| wanted == name || wanted.trim_end_matches('/') == trimmed)
}

pub(crate) fn extract_zip_entries(
    data: &[u8],
    selected: Option<&[String]>,
) -> ArchiveResult<Vec<ExtractedEntry>> {
    let meta = central_meta(data);
    let mut archive = zip::ZipArchive::new(Cursor::new(data))
        .map_err(|error| corrupt(format!("ZIP archive could not be opened: {error}")))?;
    let mut budget = ExtractionBudget::new();
    let mut out = Vec::new();
    let count = archive.len().min(ARCHIVE_MAX_ENTRIES);
    for index in 0..count {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| corrupt(format!("ZIP entry could not be read: {error}")))?;
        let raw_name = entry
            .name()
            .map_err(|error| corrupt(format!("ZIP entry name is invalid: {error}")))?
            .to_string();
        if !selected_matches(&raw_name, selected) {
            continue;
        }
        let directory = entry.is_dir() || raw_name.ends_with('/');
        let entry_type = classify_mode(directory, entry.unix_mode());
        let name = budget.accept_name(&raw_name, directory)?;
        reject_special_entry(&name, entry_type)?;
        if meta.get(index).is_some_and(|item| item.encrypted) {
            return Err(ArchiveIssue::new(
                "encrypted_archive",
                format!("Archive entry is password-protected: {name}"),
            ));
        }
        if directory {
            out.push(ExtractedEntry {
                name,
                directory: true,
                size: 0,
                data: Vec::new(),
            });
            continue;
        }
        let declared = entry.size();
        budget.charge(declared, entry.compressed_size())?;
        let mut bytes = Vec::new();
        let mut reader = (&mut entry).take(ARCHIVE_MAX_ENTRY_BYTES.saturating_add(1));
        if let Err(error) = reader.read_to_end(&mut bytes) {
            let lower = error.to_string().to_ascii_lowercase();
            if lower.contains("password") || lower.contains("encrypt") {
                return Err(ArchiveIssue::new(
                    "encrypted_archive",
                    format!("Archive entry is password-protected: {name}"),
                ));
            }
            return Err(corrupt(format!("Could not read ZIP entry: {error}")));
        }
        if bytes.len() as u64 > ARCHIVE_MAX_ENTRY_BYTES {
            return Err(ArchiveIssue::new(
                "budget_exceeded",
                format!(
                    "ZIP entry exceeds the {} MiB entry budget",
                    ARCHIVE_MAX_ENTRY_BYTES / (1024 * 1024)
                ),
            ));
        }
        if bytes.len() as u64 != declared {
            return Err(corrupt(format!(
                "ZIP entry size does not match its directory record: {name}"
            )));
        }
        out.push(ExtractedEntry {
            name,
            directory: false,
            size: bytes.len() as u64,
            data: bytes,
        });
    }
    budget.charge_total_ratio(data.len() as u64)?;
    if out.is_empty() && selected.is_some() {
        return Err(ArchiveIssue::new(
            "no_entries",
            "None of the selected archive entries exist",
        ));
    }
    Ok(out)
}

pub(crate) fn read_zip_entry(data: &[u8], wanted: &str) -> ArchiveResult<ExtractedEntry> {
    let selected = vec![wanted.to_string()];
    let mut entries = extract_zip_entries(data, Some(selected.as_slice()))?;
    match entries.pop() {
        Some(entry) => Ok(entry),
        None => Err(ArchiveIssue::new(
            "no_entries",
            "Archive entry was not found",
        )),
    }
}

pub(crate) fn create_zip(entries: &[(String, Vec<u8>)]) -> ArchiveResult<Vec<u8>> {
    if entries.is_empty() {
        return Err(ArchiveIssue::new("no_entries", "Nothing to compress"));
    }
    let mut seen = std::collections::HashSet::new();
    for (name, _) in entries {
        let directory = name.ends_with('/');
        let clean = safe_entry_path(name, directory)?;
        let directory_name = if directory {
            format!("{clean}/")
        } else {
            clean
        };
        if !seen.insert(directory_name.to_lowercase()) {
            return Err(ArchiveIssue::new(
                "duplicate_entry",
                "Selected files contain duplicate or case-colliding paths",
            ));
        }
    }
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in entries {
        let directory = name.ends_with('/');
        let clean = safe_entry_path(name, directory)?;
        let archive_name = if directory {
            format!("{clean}/")
        } else {
            clean
        };
        let options = zip::write::SimpleFileOptions::default();
        writer
            .start_file(archive_name, options)
            .map_err(|error| corrupt(format!("Could not start ZIP entry: {error}")))?;
        if !body.is_empty() {
            writer
                .write_all(body)
                .map_err(|error| corrupt(format!("Could not write ZIP entry: {error}")))?;
        }
    }
    let bytes = writer
        .finish()
        .map_err(|error| corrupt(format!("Could not finish ZIP archive: {error}")))?
        .into_inner();
    if bytes.len() as u64 > ARCHIVE_MAX_ARCHIVE_BYTES {
        return Err(ArchiveIssue::new(
            "budget_exceeded",
            format!(
                "ZIP archive exceeds the {} MiB archive budget",
                ARCHIVE_MAX_ARCHIVE_BYTES / (1024 * 1024)
            ),
        ));
    }
    Ok(bytes)
}
