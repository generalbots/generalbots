//! #4663 — Shared Drive archive service facade.
//!
//! Handlers call this facade for listing, entry read, extraction and ZIP
//! creation. Format readers are pure Rust and bounds-checked; unsupported
//! formats return a typed reason instead of a silent failure.

use super::archive_ar::{extract_ar_entries, list_ar};
use super::archive_compress::{
    extract_compressed_stream, extract_compressed_tar, list_compressed_stream, list_compressed_tar,
};
use super::archive_cpio::{extract_cpio_entries, list_cpio};
use super::archive_format::{detect_format, format_matrix, unsupported_summary, ArchiveKind};
use super::archive_tar::{extract_tar_entries, list_tar};
use super::archive_types::*;
use super::archive_zip::{create_zip, extract_zip_entries, list_zip};

pub(crate) fn summarize(file_name: &str, data: &[u8]) -> ArchiveSummary {
    let spec = detect_format(file_name, data);
    let summary = match spec.kind {
        ArchiveKind::Zip => list_zip(data, spec),
        ArchiveKind::Tar => list_tar(data, spec),
        ArchiveKind::Ar => list_ar(data, spec),
        ArchiveKind::Cpio => list_cpio(data, spec),
        ArchiveKind::CompressedStream(codec) => {
            list_compressed_stream(file_name, spec, codec, data)
        }
        ArchiveKind::CompressedTar(codec) => list_compressed_tar(spec, codec, data),
        ArchiveKind::Unsupported => {
            return unsupported_summary(spec, data);
        }
    };
    match summary {
        Ok(summary) => summary,
        Err(issue) => {
            let mut summary = ArchiveSummary::base(
                spec.id,
                spec.name,
                spec.extensions,
                spec.capabilities(),
                data.len() as u64,
            );
            let warning = issue.message;
            let status = match issue.code {
                "truncated_archive" => "truncated",
                "encrypted_archive" => "encrypted",
                _ => "corrupt",
            };
            summary.set_status(status, Some(issue.code), Some(warning.as_str()));
            summary
        }
    }
}

pub(crate) fn extract_entries(
    file_name: &str,
    data: &[u8],
    selected: Option<&[String]>,
) -> ArchiveResult<Vec<ExtractedEntry>> {
    let spec = detect_format(file_name, data);
    if !spec.can_extract {
        let reason = spec.reason.unwrap_or("unsupported_format");
        return Err(ArchiveIssue::new(
            reason,
            format!("{} cannot be extracted in Drive", spec.name),
        ));
    }
    match spec.kind {
        ArchiveKind::Zip => extract_zip_entries(data, selected),
        ArchiveKind::Tar => extract_tar_entries(data, selected),
        ArchiveKind::Ar => extract_ar_entries(data, selected),
        ArchiveKind::Cpio => extract_cpio_entries(data, selected),
        ArchiveKind::CompressedStream(codec) => {
            extract_compressed_stream(file_name, spec, codec, data, selected)
        }
        ArchiveKind::CompressedTar(codec) => extract_compressed_tar(codec, data, selected),
        ArchiveKind::Unsupported => Err(ArchiveIssue::new(
            "unsupported_format",
            "Archive format is not supported",
        )),
    }
}

pub(crate) fn read_entry(
    file_name: &str,
    data: &[u8],
    entry: &str,
) -> ArchiveResult<ExtractedEntry> {
    let selected = vec![entry.to_string()];
    let mut entries = extract_entries(file_name, data, Some(selected.as_slice()))?;
    match entries.pop() {
        Some(found) => Ok(found),
        None => Err(ArchiveIssue::new(
            "no_entries",
            "Archive entry was not found",
        )),
    }
}

pub(crate) fn compress_zip(entries: &[(String, Vec<u8>)]) -> ArchiveResult<Vec<u8>> {
    let mut source_total = 0u64;
    for (name, body) in entries {
        if name.is_empty() {
            return Err(ArchiveIssue::new("invalid_name", "Archive entry name is empty"));
        }
        source_total = source_total
            .checked_add(body.len() as u64)
            .ok_or_else(|| ArchiveIssue::new("budget_exceeded", "Source size overflowed"))?;
        if source_total > ARCHIVE_MAX_SOURCE_BYTES {
            return Err(ArchiveIssue::new(
                "budget_exceeded",
                format!(
                    "Compression exceeds the {} MiB source budget",
                    ARCHIVE_MAX_SOURCE_BYTES / (1024 * 1024)
                ),
            ));
        }
    }
    create_zip(entries)
}

pub(crate) fn format_matrix_json() -> serde_json::Value {
    let formats: Vec<serde_json::Value> = format_matrix()
        .iter()
        .map(|spec| {
            serde_json::json!({
                "id": spec.id,
                "name": spec.name,
                "extensions": spec.extensions,
                "canList": spec.can_list,
                "canExtract": spec.can_extract,
                "canCreate": spec.can_create,
                "encryption": spec.encryption,
                "reason": spec.reason
            })
        })
        .collect();
    serde_json::json!({
        "schema": "gb.drive.archive-matrix.v1",
        "formats": formats,
        "limits": ArchiveLimits::default()
    })
}
