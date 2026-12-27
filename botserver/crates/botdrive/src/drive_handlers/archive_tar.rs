//! #4663 — Pure-Rust TAR listing/extraction with ustar, GNU long-name and
//! bounded header scanning. No host tool is invoked.

use super::archive_format::FormatSpec;
use super::archive_safe::*;
use super::archive_types::*;

struct TarRecord {
    name: String,
    size: u64,
    data_offset: usize,
    modified: Option<String>,
    entry_type: &'static str,
    directory: bool,
}

struct TarScan {
    records: Vec<TarRecord>,
    truncated: bool,
    corrupt: bool,
    warning: Option<String>,
}

fn c_string(data: &[u8]) -> String {
    let end = data.iter().position(|b| *b == 0).unwrap_or(data.len());
    String::from_utf8_lossy(&data[..end]).trim().to_string()
}

fn octal_or_zero(field: &[u8]) -> u64 {
    if field.first().is_some_and(|b| b & 0x80 != 0) {
        let mut value = 0u64;
        for byte in field.iter().skip(1).take(7) {
            value = value.saturating_mul(256).saturating_add(u64::from(*byte));
        }
        return value;
    }
    let text: String = field
        .iter()
        .copied()
        .map(char::from)
        .take_while(|c| *c != '\0')
        .collect();
    let trimmed = text.trim();
    u64::from_str_radix(trimmed, 8).unwrap_or(0)
}

fn checksum_matches(header: &[u8]) -> bool {
    if header.len() < 512 {
        return false;
    }
    let expected = octal_or_zero(&header[148..156]);
    if expected == 0 {
        return true;
    }
    let mut unsigned = 0u64;
    let mut signed = 0i64;
    for (index, byte) in header.iter().enumerate() {
        if (148..156).contains(&index) {
            unsigned += u64::from(b' ');
            signed += i64::from(b' ');
        } else {
            unsigned += u64::from(*byte);
            signed += i64::from(*byte as i8);
        }
    }
    expected == unsigned || expected as i64 == signed
}

fn timestamp(seconds: u64) -> Option<String> {
    if seconds == 0 {
        return None;
    }
    i64::try_from(seconds)
        .ok()
        .and_then(|value| chrono::DateTime::<chrono::Utc>::from_timestamp(value, 0))
        .map(|value| value.format("%Y-%m-%dT%H:%M:%SZ").to_string())
}

fn typeflag_info(flag: u8) -> Option<(&'static str, bool)> {
    match flag {
        0 | b'0' | 55 => Some(("file", false)),
        b'5' => Some(("directory", true)),
        b'2' => Some(("symlink", false)),
        b'1' => Some(("hardlink", false)),
        b'3' | b'4' => Some(("device", false)),
        b'6' => Some(("device", false)),
        _ => None,
    }
}

fn scan_tar(data: &[u8]) -> TarScan {
    let mut records = Vec::new();
    let mut offset = 0usize;
    let mut truncated = false;
    let mut corrupt = false;
    let mut warning: Option<String> = None;
    let mut pending_long_name: Option<String> = None;
    while offset + 512 <= data.len() && records.len() < ARCHIVE_MAX_ENTRIES {
        let header = &data[offset..offset + 512];
        if header.iter().all(|byte| *byte == 0) {
            break;
        }
        if !checksum_matches(header) {
            corrupt = true;
            warning = Some("tar-checksum-mismatch".to_string());
            break;
        }
        let size = octal_or_zero(&header[124..136]);
        let data_offset = offset + 512;
        let padded = size
            .checked_add(511)
            .map(|value| value / 512 * 512)
            .unwrap_or(size);
        if data_offset as u64 > data.len() as u64
            || (data_offset as u64).saturating_add(padded) > data.len() as u64
        {
            truncated = true;
            warning = Some("tar-truncated".to_string());
            break;
        }
        let flag = header[156];
        if flag == b'L' {
            let name_size = usize::try_from(size).unwrap_or(0).min(ARCHIVE_MAX_NAME_BYTES);
            pending_long_name = Some(c_string(&data[data_offset..data_offset + name_size]));
            offset = data_offset + padded as usize;
            continue;
        }
        if flag == b'x' || flag == b'g' {
            offset = data_offset + padded as usize;
            continue;
        }
        let Some((entry_type, directory)) = typeflag_info(flag) else {
            corrupt = true;
            warning = Some("tar-unsupported-type".to_string());
            break;
        };
        let raw_name = if let Some(long) = pending_long_name.take() {
            long
        } else {
            let name = c_string(&header[0..100]);
            let prefix = c_string(&header[345..500]);
            if prefix.is_empty() || header.get(257..262) != Some(b"ustar") {
                name
            } else if name.is_empty() {
                prefix
            } else {
                format!("{prefix}/{name}")
            }
        };
        let modified = timestamp(octal_or_zero(&header[136..148]));
        records.push(TarRecord {
            name: raw_name,
            size: if directory { 0 } else { size },
            data_offset,
            modified,
            entry_type,
            directory,
        });
        let next = data_offset.saturating_add(padded as usize);
        if next <= offset {
            corrupt = true;
            warning = Some("tar-loop".to_string());
            break;
        }
        offset = next;
    }
    if offset + 512 <= data.len() && records.len() >= ARCHIVE_MAX_ENTRIES {
        truncated = true;
        warning = Some("tar-entry-limit".to_string());
    }
    if records.is_empty() && !data.is_empty() && !truncated {
        corrupt = true;
        if warning.is_none() {
            warning = Some("tar-corrupt".to_string());
        }
    }
    TarScan {
        records,
        truncated,
        corrupt,
        warning,
    }
}

pub(crate) fn list_tar(data: &[u8], spec: &FormatSpec) -> ArchiveResult<ArchiveSummary> {
    let scan = scan_tar(data);
    let mut summary = ArchiveSummary::base(
        spec.id,
        spec.name,
        spec.extensions,
        spec.capabilities(),
        data.len() as u64,
    );
    summary.entries = scan
        .records
        .iter()
        .map(|record| {
            let mut entry = ArchiveEntry::file(
                record.name.clone(),
                record.size,
                record.size,
                record.modified.clone(),
                false,
                Some("tar".to_string()),
            );
            if record.directory {
                entry = ArchiveEntry::directory(record.name.clone(), record.modified.clone());
                entry.entry_type = "directory".to_string();
            } else if record.entry_type != "file" {
                entry = entry.with_type(record.entry_type);
            }
            entry
        })
        .collect();
    summary.refresh_totals();
    if scan.corrupt {
        summary.set_status(
            "corrupt",
            Some("corrupt_archive"),
            scan.warning.as_deref().or(Some("tar-corrupt")),
        );
    } else if scan.truncated {
        summary.set_status(
            "truncated",
            Some("truncated_archive"),
            scan.warning.as_deref().or(Some("tar-truncated")),
        );
    }
    Ok(summary)
}

fn selected_tar(name: &str, selected: Option<&[String]>) -> bool {
    let Some(selected) = selected else {
        return true;
    };
    let trimmed = name.trim_end_matches('/');
    selected
        .iter()
        .any(|wanted| wanted == name || wanted.trim_end_matches('/') == trimmed)
}

pub(crate) fn extract_tar_entries(
    data: &[u8],
    selected: Option<&[String]>,
) -> ArchiveResult<Vec<ExtractedEntry>> {
    let scan = scan_tar(data);
    if scan.corrupt {
        return Err(ArchiveIssue::new(
            "corrupt_archive",
            "TAR archive is corrupt",
        ));
    }
    if scan.truncated {
        return Err(ArchiveIssue::new(
            "truncated_archive",
            "TAR archive is truncated",
        ));
    }
    let mut budget = ExtractionBudget::new();
    let mut out = Vec::new();
    for record in &scan.records {
        if !selected_tar(&record.name, selected) {
            continue;
        }
        let directory = record.directory;
        let name = budget.accept_name(&record.name, directory)?;
        reject_special_entry(&name, record.entry_type)?;
        if directory {
            out.push(ExtractedEntry {
                name,
                directory: true,
                size: 0,
                data: Vec::new(),
            });
            continue;
        }
        budget.charge(record.size, record.size)?;
        let size = usize::try_from(record.size).map_err(|_| {
            ArchiveIssue::new("budget_exceeded", "TAR entry size is out of range")
        })?;
        let end = record
            .data_offset
            .checked_add(size)
            .filter(|end| *end <= data.len())
            .ok_or_else(|| ArchiveIssue::new("truncated_archive", "TAR entry is truncated"))?;
        let bytes = data[record.data_offset..end].to_vec();
        out.push(ExtractedEntry {
            name,
            directory: false,
            size: record.size,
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
