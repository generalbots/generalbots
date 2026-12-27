//! #4663 — Unix ar and Debian package container listing/extraction.
//! The `.deb` payload is an `ar` archive; nested compressed tar members are
//! listed/extracted only as opaque files (depth 1).

use super::archive_format::FormatSpec;
use super::archive_safe::*;
use super::archive_types::*;

struct ArRecord {
    name: String,
    size: u64,
    data_offset: usize,
    modified: Option<String>,
    entry_type: &'static str,
}

struct ArScan {
    records: Vec<ArRecord>,
    truncated: bool,
    corrupt: bool,
}

fn field_text(field: &[u8]) -> String {
    String::from_utf8_lossy(field).trim().to_string()
}

fn scan_ar(data: &[u8]) -> ArScan {
    let mut records = Vec::new();
    let mut truncated = false;
    let mut corrupt = false;
    if data.len() < 8 || &data[..8] != b"!<arch>\n" {
        return ArScan {
            records,
            truncated,
            corrupt: true,
        };
    }
    let mut offset = 8usize;
    while offset + 60 <= data.len() && records.len() < ARCHIVE_MAX_ENTRIES {
        let header = &data[offset..offset + 60];
        if &header[58..60] != b"`\n" {
            corrupt = true;
            break;
        }
        let raw_name = field_text(&header[0..16]);
        let name = raw_name.trim_end_matches('/').to_string();
        let size = field_text(&header[48..58]).parse::<u64>().unwrap_or(u64::MAX);
        if size == u64::MAX {
            corrupt = true;
            break;
        }
        let data_offset = offset + 60;
        let end = data_offset as u64 + size;
        if end > data.len() as u64 {
            truncated = true;
            break;
        }
        let modified = field_text(&header[16..28])
            .parse::<u64>()
            .ok()
            .and_then(|seconds| {
                i64::try_from(seconds)
                    .ok()
                    .and_then(|value| chrono::DateTime::<chrono::Utc>::from_timestamp(value, 0))
                    .map(|value| value.format("%Y-%m-%dT%H:%M:%SZ").to_string())
            });
        if name != "//" && name != "/" && !name.is_empty() {
            records.push(ArRecord {
                name,
                size,
                data_offset,
                modified,
                entry_type: "file",
            });
        }
        let padded = size.saturating_add(size % 2);
        let Some(next) = data_offset
            .checked_add(usize::try_from(padded).unwrap_or(usize::MAX))
        else {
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
    ArScan {
        records,
        truncated,
        corrupt,
    }
}

pub(crate) fn list_ar(data: &[u8], spec: &FormatSpec) -> ArchiveResult<ArchiveSummary> {
    let scan = scan_ar(data);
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
            ArchiveEntry::file(
                record.name.clone(),
                record.size,
                record.size,
                record.modified.clone(),
                false,
                Some("ar".to_string()),
            )
            .with_type(record.entry_type)
        })
        .collect();
    summary.refresh_totals();
    if scan.corrupt {
        summary.set_status("corrupt", Some("corrupt_archive"), Some("ar-corrupt"));
    } else if scan.truncated {
        summary.set_status("truncated", Some("truncated_archive"), Some("ar-truncated"));
    }
    Ok(summary)
}

fn selected_ar(name: &str, selected: Option<&[String]>) -> bool {
    match selected {
        None => true,
        Some(selected) => selected.iter().any(|wanted| wanted == name),
    }
}

pub(crate) fn extract_ar_entries(
    data: &[u8],
    selected: Option<&[String]>,
) -> ArchiveResult<Vec<ExtractedEntry>> {
    let scan = scan_ar(data);
    if scan.corrupt {
        return Err(ArchiveIssue::new("corrupt_archive", "ar archive is corrupt"));
    }
    if scan.truncated {
        return Err(ArchiveIssue::new(
            "truncated_archive",
            "ar archive is truncated",
        ));
    }
    let mut budget = ExtractionBudget::new();
    let mut out = Vec::new();
    for record in &scan.records {
        if !selected_ar(&record.name, selected) {
            continue;
        }
        let name = budget.accept_name(&record.name, false)?;
        reject_special_entry(&name, record.entry_type)?;
        budget.charge(record.size, record.size)?;
        let size = usize::try_from(record.size).map_err(|_| {
            ArchiveIssue::new("budget_exceeded", "ar entry size is out of range")
        })?;
        let end = record
            .data_offset
            .checked_add(size)
            .filter(|end| *end <= data.len())
            .ok_or_else(|| ArchiveIssue::new("truncated_archive", "ar entry is truncated"))?;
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
