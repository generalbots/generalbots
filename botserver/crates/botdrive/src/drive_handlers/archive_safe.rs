//! #4663 — Extraction path safety, duplicate detection and hard budgets.
//!
//! Every archive entry name is validated before anything is written:
//! absolute/Windows/UNC paths, `..`/`.` segments, empty segments, control
//! characters and over-long names are rejected. Symlinks, hard links, device
//! nodes and setuid/setgid modes are refused by type. Duplicate or
//! case-colliding names are refused, and byte/entry/ratio budgets fail closed.

use super::archive_types::*;
use std::collections::HashSet;

pub(crate) fn safe_entry_path(raw: &str, directory_hint: bool) -> ArchiveResult<String> {
    if raw.is_empty() {
        return Err(ArchiveIssue::new("invalid_name", "Archive entry name is empty"));
    }
    if raw.len() > ARCHIVE_MAX_NAME_BYTES {
        return Err(ArchiveIssue::new(
            "invalid_name",
            format!("Archive entry name exceeds {ARCHIVE_MAX_NAME_BYTES} bytes"),
        ));
    }
    if raw.starts_with('/') || raw.starts_with('\\') || raw.starts_with("//") {
        return Err(ArchiveIssue::new(
            "traversal_blocked",
            "Absolute and UNC archive entry paths are refused",
        ));
    }
    let mut name = raw;
    if directory_hint || name.ends_with('/') {
        name = name.trim_end_matches('/');
    }
    if name.is_empty() {
        return Err(ArchiveIssue::new("invalid_name", "Archive entry name is empty"));
    }
    let bytes = name.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(ArchiveIssue::new(
            "traversal_blocked",
            "Windows drive-qualified archive entry paths are refused",
        ));
    }
    for part in name.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err(ArchiveIssue::new(
                "traversal_blocked",
                "Archive entry contains an empty, dot or parent path segment",
            ));
        }
        if part.chars().any(|c| {
            let code = c as u32;
            code == 0 || code < 32 || code == 127 || c == '\\' || c == ':'
        }) {
            return Err(ArchiveIssue::new(
                "traversal_blocked",
                "Archive entry contains a control character or Windows path separator",
            ));
        }
    }
    Ok(name.to_string())
}

pub(crate) fn safe_folder_path(raw: &str) -> ArchiveResult<String> {
    let trimmed = raw.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    safe_entry_path(trimmed, true)
}

pub(crate) fn classify_mode(directory: bool, unix_mode: Option<u32>) -> &'static str {
    if let Some(mode) = unix_mode {
        let kind = mode & 0o170000;
        if kind == 0o120000 {
            return "symlink";
        }
        if kind == 0o020000 {
            return "device";
        }
        if kind == 0o060000 {
            return "device";
        }
        if kind == 0o010000 {
            return "device";
        }
        if kind == 0o140000 {
            return "device";
        }
        if mode & 0o6000 != 0 {
            return "special";
        }
    }
    if directory {
        "directory"
    } else {
        "file"
    }
}

pub(crate) fn reject_special_entry(name: &str, entry_type: &str) -> ArchiveResult<()> {
    match entry_type {
        "file" | "directory" => Ok(()),
        "symlink" | "hardlink" => Err(ArchiveIssue::new(
            "symlink_blocked",
            format!("Archive entry is a link and will not be extracted: {name}"),
        )),
        "device" | "special" => Err(ArchiveIssue::new(
            "special_file_blocked",
            format!("Archive entry is a special file and will not be extracted: {name}"),
        )),
        _ => Err(ArchiveIssue::new(
            "special_file_blocked",
            format!("Archive entry type is not extractable: {name}"),
        )),
    }
}

pub(crate) fn ratio_within_budget(uncompressed: u64, compressed: u64) -> bool {
    if uncompressed == 0 {
        return true;
    }
    if compressed == 0 {
        return false;
    }
    (uncompressed as f64 / compressed as f64) <= ARCHIVE_MAX_RATIO
}

#[derive(Debug, Default)]
pub(crate) struct ExtractionBudget {
    entries: usize,
    total_bytes: u64,
    seen: HashSet<String>,
    seen_folded: HashSet<String>,
}

impl ExtractionBudget {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn accept_name(&mut self, raw: &str, directory: bool) -> ArchiveResult<String> {
        if self.entries >= ARCHIVE_MAX_ENTRIES {
            return Err(ArchiveIssue::new(
                "budget_exceeded",
                format!("Archive has more than {ARCHIVE_MAX_ENTRIES} entries"),
            ));
        }
        let name = safe_entry_path(raw, directory)?;
        let folded = name.to_lowercase();
        if self.seen.contains(&name) || self.seen_folded.contains(&folded) {
            return Err(ArchiveIssue::new(
                "duplicate_entry",
                format!("Archive contains duplicate or case-colliding entry: {name}"),
            ));
        }
        self.entries += 1;
        self.seen.insert(name.clone());
        self.seen_folded.insert(folded);
        Ok(name)
    }

    pub(crate) fn charge(&mut self, size: u64, compressed: u64) -> ArchiveResult<()> {
        if size > ARCHIVE_MAX_ENTRY_BYTES {
            return Err(ArchiveIssue::new(
                "budget_exceeded",
                format!(
                    "Archive entry is larger than the {} MiB entry budget",
                    ARCHIVE_MAX_ENTRY_BYTES / (1024 * 1024)
                ),
            ));
        }
        let next = self.total_bytes.checked_add(size).ok_or_else(|| {
            ArchiveIssue::new("budget_exceeded", "Archive uncompressed size overflowed")
        })?;
        if next > ARCHIVE_MAX_TOTAL_BYTES {
            return Err(ArchiveIssue::new(
                "budget_exceeded",
                format!(
                    "Archive extraction exceeds the {} MiB total budget",
                    ARCHIVE_MAX_TOTAL_BYTES / (1024 * 1024)
                ),
            ));
        }
        if compressed > 0 && !ratio_within_budget(size, compressed) {
            return Err(ArchiveIssue::new(
                "archive_bomb",
                format!("Archive compression ratio exceeds {ARCHIVE_MAX_RATIO}:1"),
            ));
        }
        self.total_bytes = next;
        Ok(())
    }

    pub(crate) fn charge_total_ratio(&self, compressed: u64) -> ArchiveResult<()> {
        if self.total_bytes > 0 && !ratio_within_budget(self.total_bytes, compressed) {
            return Err(ArchiveIssue::new(
                "archive_bomb",
                format!("Archive compression ratio exceeds {ARCHIVE_MAX_RATIO}:1"),
            ));
        }
        Ok(())
    }
}

pub(crate) fn default_extract_folder_name(archive_path: &str) -> String {
    let base = archive_path
        .rsplit(|c| c == '/' || c == '\\')
        .next()
        .unwrap_or("archive");
    let lower = base.to_ascii_lowercase();
    let suffix = [
        ".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst", ".tar.lz4", ".tgz", ".tbz2",
        ".txz", ".tzst", ".tlz4",
    ]
    .iter()
    .find(|candidate| lower.ends_with(**candidate))
    .copied();
    let stem = match suffix {
        Some(suffix) => &base[..base.len().saturating_sub(suffix.len())],
        None => base.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(base),
    };
    let cleaned: String = stem
        .chars()
        .map(|c| {
            let code = c as u32;
            if code < 32 || c == '/' || c == '\\' || c == ':' || c == '*' || c == '?'
                || c == '"' || c == '<' || c == '>' || c == '|'
            {
                '-'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    if trimmed.is_empty() {
        "archive".to_string()
    } else {
        trimmed.chars().take(80).collect()
    }
}

pub(crate) fn unique_name(desired: &str, taken: &HashSet<String>) -> String {
    if !taken.contains(desired) {
        return desired.to_string();
    }
    let (base, ext) = match desired.rsplit_once('.') {
        Some((base, ext)) if !base.is_empty() && !ext.is_empty() && !ext.contains('/') => {
            (base, format!(".{ext}"))
        }
        _ => (desired, String::new()),
    };
    for index in 1..=10_000 {
        let candidate = format!("{base} ({index}){ext}");
        if !taken.contains(&candidate) {
            return candidate;
        }
    }
    format!("{base} (copy){ext}")
}

pub(crate) fn sanitize_zip_name(raw: Option<&str>, fallback: &str) -> ArchiveResult<String> {
    let candidate = raw.unwrap_or("").trim();
    let base = if candidate.is_empty() {
        fallback.trim()
    } else {
        candidate
    };
    if base.is_empty() {
        return Err(ArchiveIssue::new("invalid_name", "Archive name is empty"));
    }
    if base.contains('/') || base.contains('\\') || base.contains("..") {
        return Err(ArchiveIssue::new(
            "invalid_name",
            "Archive name must be a plain file name without path separators",
        ));
    }
    if base.chars().any(|c| {
        let code = c as u32;
        code < 32 || code == 127 || c == ':' || c == '*' || c == '?' || c == '"'
            || c == '<' || c == '>' || c == '|'
    }) {
        return Err(ArchiveIssue::new(
            "invalid_name",
            "Archive name contains an unsupported character",
        ));
    }
    let mut name = base.to_string();
    if !name.to_ascii_lowercase().ends_with(".zip") {
        name.push_str(".zip");
    }
    if name.len() > 160 {
        return Err(ArchiveIssue::new(
            "invalid_name",
            "Archive name is longer than 160 bytes",
        ));
    }
    Ok(name)
}

pub(crate) fn conflict_policy(raw: Option<&str>) -> Result<&'static str, ArchiveIssue> {
    match raw.unwrap_or("keep_both").trim().to_ascii_lowercase().as_str() {
        "" | "keep_both" | "keep-both" | "keepboth" => Ok("keep_both"),
        "overwrite" | "replace" => Ok("overwrite"),
        "skip" => Ok("skip"),
        "fail" => Ok("fail"),
        _ => Err(ArchiveIssue::new(
            "invalid_conflict_policy",
            "Conflict policy must be keep_both, overwrite, skip or fail",
        )),
    }
}

pub(crate) fn join_key(base: &str, name: &str) -> String {
    let base = base.trim_matches('/');
    let name = name.trim_matches('/');
    if base.is_empty() {
        name.to_string()
    } else if name.is_empty() {
        base.to_string()
    } else {
        format!("{base}/{name}")
    }
}
