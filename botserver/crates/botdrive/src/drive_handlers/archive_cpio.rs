//! #4663 — CPIO newc/CRC listing and bounded extraction (pure Rust).

use super::archive_format::FormatSpec;
use super::archive_safe::*;
use super::archive_types::*;

struct CpioRecord {
    name: String,
    size: u64,
    data_offset: usize,
    entry_type: &'static str,
    directory: bool,
    modified: Option<String>,
}

struct CpioScan {
    records: Vec<CpioRecord>,
    truncated: bool,
    corrupt: bool,
}

fn hex_field(header: &[u8], start: usize) -> Option<u64> {
    let text = std::str::from_utf8(header.get(start..start + 8)?).ok()?;
    u64::from_str_radix(text, 16).ok()
}

fn align4(value: usize) -> usize {
    (value + 3) & !3
}

fn mode_type(mode: u64) -> Option<(&'static str, bool)> {
    match mode & 0o170000 {
        0o100000 => Some(("file", false)),
        0o040000 => Some(("directory", true)),
        0o120000 => Some(("symlink", false)),
        0o010000 => Some(("device", false)),
        0o020000 | 0o060000 => Some(("device", false)),
        0o140000 => Some(("device", false)),
        0 => Some(("file", false)),
        _ => None,
    }
}

fn scan_cpio(data: &[u8]) -> CpioScan {
    let mut records = Vec::new();
    let mut offset = 0usize;
    let mut truncated = false;
    let mut corrupt = false;
    while offset + 110 <= data.len() && records.len() < ARCHIVE_MAX_ENTRIES {
        let header = &data[offset..offset + 110];
        if &header[0..6] != b"070701" && &header[0..6] != b"070702" {
            corrupt = true;
            break;
        }
        let Some(mode) = hex_field(header, 14) else {
            corrupt = true;
            break;
        };
        let Some(filesize) = hex_field(header, 54) else {
            corrupt = true;
            break;
        };
        let Some(mtime) = hex_field(header, 46) else {
            corrupt = true;
            break;
        };
        let Some(namesize) = hex_field(header, 94) else {
            corrupt = true;
            break;
        };
        let namesize = usize::try_from(namesize).unwrap_or(0);
        if namesize == 0 || namesize > ARCHIVE_MAX_NAME_BYTES + 1 {
            corrupt = true;
            break;
        }
        let name_start = offset + 110;
        let name_end = match name_start.checked_add(namesize) {
            Some(value) if value <= data.len() => value,
            _ => {
                truncated = true;
                break;
            }
        };
        let name_bytes = &data[name_start..name_end];
        let trimmed = name_bytes
            .split(|byte| *byte == 0)
            .next()
            .unwrap_or(name_bytes);
        let name = String::from_utf8_lossy(trimmed).to_string();
        let data_offset = align4(name_end);
        let data_end = match data_offset
            .checked_add(usize::try_from(filesize).unwrap_or(usize::MAX))
        {
            Some(value) if value <= data.len() => value,
            _ => {
                truncated = true;
                break;
            }
        };
        if name == "TRAILER!!!" {
            break;
        }
        let Some((entry_type, directory)) = mode_type(mode) else {
            corrupt = true;
            break;
        };
        let modified = if mtime == 0 {
            None
        } else {
            i64::try_from(mtime)
                .ok()
                .and_then(|value| chrono::DateTime::<chrono::Utc>::from_timestamp(value, 0))
                .map(|value| value.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        };
        records.push(CpioRecord {
            name,
            size: if directory { 0 } else { filesize },
            data_offset,
            entry_type,
            directory,
            modified,
        });
        let Some(next) = data_end.checked_add((4 - data_end % 4) % 4) else {
            corrupt = true;
            break;
        };
        if next <= offset {
            corrupt = true;
            break;
        }
        offset = next;
    }
    if records.is_empty() && !corrupt && !truncated {
        corrupt = true;
    }
    CpioScan {
        records,
        truncated,
        corrupt,
    }
}

pub(crate) fn list_cpio(data: &[u8], spec: &FormatSpec) -> ArchiveResult<ArchiveSummary> {
    let scan = scan_cpio(data);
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
            if record.directory {
                let mut entry = ArchiveEntry::directory(record.name.clone(), record.modified.clone());
                entry.entry_type = record.entry_type.to_string();
                entry
            } else {
                ArchiveEntry::file(
                    record.name.clone(),
                    record.size,
                    record.size,
                    record.modified.clone(),
                    false,
                    Some("cpio".to_string()),
                )
                .with_type(record.entry_type)
            }
        })
        .collect();
    summary.refresh_totals();
    if scan.corrupt {
        summary.set_status("corrupt", Some("corrupt_archive"), Some("cpio-corrupt"));
    } else if scan.truncated {
        summary.set_status("truncated", Some("truncated_archive"), Some("cpio-truncated"));
    }
    Ok(summary)
}

fn selected_cpio(name: &str, selected: Option<&[String]>) -> bool {
    let Some(selected) = selected else {
        return true;
    };
    let trimmed = name.trim_matches('/');
    selected
        .iter()
        .any(|wanted| wanted == name || wanted.trim_matches('/') == trimmed)
}

pub(crate) fn extract_cpio_entries(
    data: &[u8],
    selected: Option<&[String]>,
) -> ArchiveResult<Vec<ExtractedEntry>> {
    let scan = scan_cpio(data);
    if scan.corrupt {
        return Err(ArchiveIssue::new(
            "corrupt_archive",
            "CPIO archive is corrupt",
        ));
    }
    if scan.truncated {
        return Err(ArchiveIssue::new(
            "truncated_archive",
            "CPIO archive is truncated",
        ));
    }
    let mut budget = ExtractionBudget::new();
    let mut out = Vec::new();
    for record in &scan.records {
        if !selected_cpio(&record.name, selected) {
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
            ArchiveIssue::new("budget_exceeded", "CPIO entry size is out of range")
        })?;
        let end = record
            .data_offset
            .checked_add(size)
            .filter(|end| *end <= data.len())
            .ok_or_else(|| ArchiveIssue::new("truncated_archive", "CPIO entry is truncated"))?;
        out.push(ExtractedEntry {
            name,
            directory: false,
            size: record.size,
            data: data[record.data_offset..end].to_vec(),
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
