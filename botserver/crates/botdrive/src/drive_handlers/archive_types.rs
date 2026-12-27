//! #4663 — Shared Drive archive contract and hard safety budgets.
//!
//! The archive service is deliberately storage-agnostic: handlers read and
//! write Drive objects, while this module describes the typed result shape,
//! limits and error codes shared by every format reader.

use serde::{Deserialize, Serialize};

/// Maximum entries accepted by listing and extraction.
pub(crate) const ARCHIVE_MAX_ENTRIES: usize = 2000;
/// Maximum uncompressed size of one extracted entry.
pub(crate) const ARCHIVE_MAX_ENTRY_BYTES: u64 = 32 * 1024 * 1024;
/// Maximum aggregate uncompressed bytes produced by one extraction.
pub(crate) const ARCHIVE_MAX_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
/// Maximum Drive object bytes read for one archive request.
pub(crate) const ARCHIVE_MAX_SOURCE_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum ZIP produced by Compress to ZIP.
pub(crate) const ARCHIVE_MAX_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum bytes in one entry path.
pub(crate) const ARCHIVE_MAX_NAME_BYTES: usize = 512;
/// Reject compressed payloads that expand past this aggregate ratio.
pub(crate) const ARCHIVE_MAX_RATIO: f64 = 200.0;
/// Nested archives are never expanded recursively.
pub(crate) const ARCHIVE_MAX_DEPTH: usize = 1;
/// Maximum entries returned in a single listing page.
pub(crate) const ARCHIVE_LIST_PAGE_MAX: u32 = 500;
/// Default entries per listing page.
pub(crate) const ARCHIVE_LIST_PAGE_DEFAULT: u32 = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ArchiveIssue {
    pub code: &'static str,
    pub message: String,
}

impl ArchiveIssue {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

pub(crate) type ArchiveResult<T> = Result<T, ArchiveIssue>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArchiveEntry {
    pub name: String,
    pub size: u64,
    pub compressed_size: u64,
    pub modified: Option<String>,
    pub encrypted: bool,
    pub directory: bool,
    pub entry_type: String,
    pub compression: Option<String>,
}

impl ArchiveEntry {
    pub(crate) fn file(
        name: impl Into<String>,
        size: u64,
        compressed_size: u64,
        modified: Option<String>,
        encrypted: bool,
        compression: Option<String>,
    ) -> Self {
        Self {
            name: name.into(),
            size,
            compressed_size,
            modified,
            encrypted,
            directory: false,
            entry_type: "file".to_string(),
            compression,
        }
    }

    pub(crate) fn directory(name: impl Into<String>, modified: Option<String>) -> Self {
        Self {
            name: name.into(),
            size: 0,
            compressed_size: 0,
            modified,
            encrypted: false,
            directory: true,
            entry_type: "directory".to_string(),
            compression: None,
        }
    }

    pub(crate) fn with_type(mut self, entry_type: &str) -> Self {
        self.entry_type = entry_type.to_string();
        self
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArchiveCapabilities {
    pub can_list: bool,
    pub can_extract: bool,
    pub can_create: bool,
    pub encryption: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArchiveLimits {
    pub max_entries: usize,
    pub max_entry_bytes: u64,
    pub max_total_bytes: u64,
    pub max_source_bytes: u64,
    pub max_archive_bytes: u64,
    pub max_name_bytes: usize,
    pub max_ratio: f64,
    pub max_depth: usize,
}

impl Default for ArchiveLimits {
    fn default() -> Self {
        Self {
            max_entries: ARCHIVE_MAX_ENTRIES,
            max_entry_bytes: ARCHIVE_MAX_ENTRY_BYTES,
            max_total_bytes: ARCHIVE_MAX_TOTAL_BYTES,
            max_source_bytes: ARCHIVE_MAX_SOURCE_BYTES,
            max_archive_bytes: ARCHIVE_MAX_ARCHIVE_BYTES,
            max_name_bytes: ARCHIVE_MAX_NAME_BYTES,
            max_ratio: ARCHIVE_MAX_RATIO,
            max_depth: ARCHIVE_MAX_DEPTH,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArchiveSummary {
    pub format: String,
    pub format_name: String,
    pub extensions: Vec<String>,
    pub capabilities: ArchiveCapabilities,
    pub status: String,
    pub status_code: String,
    pub reason: Option<String>,
    pub entry_count: u64,
    pub total_uncompressed: u64,
    pub total_compressed: u64,
    pub ratio: Option<f64>,
    pub encrypted: bool,
    pub truncated: bool,
    pub corrupt: bool,
    pub entries: Vec<ArchiveEntry>,
    pub warning: Option<String>,
    pub original_name: Option<String>,
    pub limits: ArchiveLimits,
}

impl ArchiveSummary {
    pub(crate) fn base(
        format: &str,
        format_name: &str,
        extensions: &[&str],
        capabilities: ArchiveCapabilities,
        source_len: u64,
    ) -> Self {
        Self {
            format: format.to_string(),
            format_name: format_name.to_string(),
            extensions: extensions.iter().map(|ext| (*ext).to_string()).collect(),
            capabilities,
            status: "ok".to_string(),
            status_code: "archive-ok".to_string(),
            reason: None,
            entry_count: 0,
            total_uncompressed: 0,
            total_compressed: source_len,
            ratio: None,
            encrypted: false,
            truncated: false,
            corrupt: false,
            entries: Vec::new(),
            warning: None,
            original_name: None,
            limits: ArchiveLimits::default(),
        }
    }

    pub(crate) fn set_status(&mut self, status: &str, reason: Option<&str>, warning: Option<&str>) {
        self.status = status.to_string();
        let status_slug = status.replace('_', "-");
        self.status_code = format!("archive-{status_slug}");
        self.reason = reason.map(str::to_string);
        self.warning = warning.map(str::to_string);
        if status == "encrypted" {
            self.encrypted = true;
        }
        if status == "truncated" {
            self.truncated = true;
        }
        if status == "corrupt" {
            self.corrupt = true;
        }
    }

    pub(crate) fn refresh_totals(&mut self) {
        let mut total_uncompressed = 0u64;
        let mut total_compressed = 0u64;
        for entry in &self.entries {
            if entry.directory {
                continue;
            }
            total_uncompressed = total_uncompressed.saturating_add(entry.size);
            total_compressed = total_compressed.saturating_add(entry.compressed_size);
        }
        self.entry_count = self.entries.len() as u64;
        self.total_uncompressed = total_uncompressed;
        if total_compressed > 0 {
            self.total_compressed = total_compressed;
        }
        self.ratio = safe_ratio(self.total_compressed, self.total_uncompressed);
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ExtractedEntry {
    pub name: String,
    pub directory: bool,
    pub size: u64,
    pub data: Vec<u8>,
}

pub(crate) fn safe_ratio(compressed: u64, uncompressed: u64) -> Option<f64> {
    if uncompressed == 0 || compressed == 0 {
        return None;
    }
    Some(((uncompressed as f64 / compressed as f64) * 100.0).round() / 100.0)
}

/// Typed extraction response helpers.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArchiveExtractResponse {
    pub success: bool,
    pub created: usize,
    pub failed: usize,
    pub skipped: usize,
    pub folder: Option<String>,
    pub entries: Vec<ArchiveExtractItem>,
    pub audit_id: String,
    pub conflict_policy: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArchiveExtractItem {
    pub source: String,
    pub path: String,
    pub action: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ArchiveCompressResponse {
    pub success: bool,
    pub bucket: String,
    pub path: String,
    pub name: String,
    pub size: u64,
    pub entry_count: usize,
    pub audit_id: String,
    pub conflict_policy: String,
}
