//! Explicit Vibe publish budgets (#4517).
//!
//! Source/app publishes and static websites served by the proxy share one
//! checker but not one ceiling:
//!
//! * Generic source/app publishes keep the original 20 MiB archive budget
//!   (#934). They are shipped through the JSON deployment API and are mostly
//!   authored source, not large static assets.
//! * Static sites live on the proxy's websites directory and legitimately
//!   carry large media assets (the first-party `generalbots.org` sites are
//!   ~123 MiB and ~52 MiB). They get a separate, larger but still bounded
//!   budget so materialization, staging and proxy-side checks all enforce the
//!   same hard upper bounds.
//!
//! Violations report the actual bytes/files plus the largest files and
//! top-level directories so users know what to trim.

use std::collections::BTreeMap;

/// A budget applied to a deploy payload before any bytes reach the proxy or
/// the deployment API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PublishBudget {
    pub(crate) max_total_bytes: u64,
    pub(crate) max_files: usize,
    pub(crate) max_single_file_bytes: u64,
}

impl PublishBudget {
    pub(crate) const fn new(
        max_total_bytes: u64,
        max_files: usize,
        max_single_file_bytes: u64,
    ) -> Self {
        Self {
            max_total_bytes,
            max_files,
            max_single_file_bytes,
        }
    }
}

/// Source/app payload budget (#934). Kept at the historical 20 MiB ceiling;
/// an environment variable must never raise the ceiling.
pub(crate) const PUBLISH_MAX_BYTES: u64 = 20 * 1024 * 1024;

pub(crate) const PUBLISH_SOURCE_BUDGET: PublishBudget = PublishBudget::new(
    PUBLISH_MAX_BYTES,
    2_000,
    PUBLISH_MAX_BYTES,
);

/// Static website payload budget (#4517). Covers the existing first-party
/// generalbots.org sites with headroom while staying a hard, bounded ceiling:
/// 256 MiB total, 4,000 files and 25 MiB per file.
pub(crate) const STATIC_SITE_MAX_BYTES: u64 = 256 * 1024 * 1024;
pub(crate) const STATIC_SITE_MAX_FILES: usize = 4_000;
pub(crate) const STATIC_SITE_MAX_SINGLE_FILE_BYTES: u64 = 25 * 1024 * 1024;

pub(crate) const STATIC_SITE_BUDGET: PublishBudget = PublishBudget::new(
    STATIC_SITE_MAX_BYTES,
    STATIC_SITE_MAX_FILES,
    STATIC_SITE_MAX_SINGLE_FILE_BYTES,
);

pub(crate) fn publish_source_budget() -> PublishBudget {
    PUBLISH_SOURCE_BUDGET
}

pub(crate) fn static_site_budget() -> PublishBudget {
    STATIC_SITE_BUDGET
}

/// One materialized deploy file, held as raw bytes (not a JSON byte array) so
/// large static assets do not multiply memory use through `serde_json::Value`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadFile {
    pub path: String,
    pub content: Vec<u8>,
}

/// Lightweight metadata used to validate a payload before reading its bytes
/// into memory and to build actionable budget diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PayloadFileMeta {
    pub(crate) path: String,
    pub(crate) bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BudgetViolation {
    TooManyFiles {
        count: usize,
        limit: usize,
    },
    FileTooLarge {
        path: String,
        bytes: u64,
        limit: u64,
    },
    TotalTooLarge {
        total_bytes: u64,
        limit: u64,
    },
}

pub(crate) fn total_payload_bytes(files: &[PayloadFileMeta]) -> u64 {
    files
        .iter()
        .fold(0u64, |total, file| total.saturating_add(file.bytes))
}

/// Check a payload against `budget`, reporting the most actionable violation:
/// file count, then the largest single file, then total bytes.
pub(crate) fn check_payload_budget(
    files: &[PayloadFileMeta],
    budget: PublishBudget,
) -> Result<(), BudgetViolation> {
    if files.len() > budget.max_files {
        return Err(BudgetViolation::TooManyFiles {
            count: files.len(),
            limit: budget.max_files,
        });
    }
    if let Some(largest) = files.iter().max_by_key(|file| file.bytes) {
        if largest.bytes > budget.max_single_file_bytes {
            return Err(BudgetViolation::FileTooLarge {
                path: largest.path.clone(),
                bytes: largest.bytes,
                limit: budget.max_single_file_bytes,
            });
        }
    }
    let total = total_payload_bytes(files);
    if total > budget.max_total_bytes {
        return Err(BudgetViolation::TotalTooLarge {
            total_bytes: total,
            limit: budget.max_total_bytes,
        });
    }
    Ok(())
}

/// Human-readable diagnostics appended to every budget error: actual file
/// count and bytes, the largest top-level directories and the largest files.
pub(crate) fn format_payload_diagnostics(files: &[PayloadFileMeta]) -> String {
    let total = total_payload_bytes(files);
    format!(
        "actual: {} file(s), {total} bytes; largest directories: {}; largest files: {}",
        files.len(),
        top_directories(files),
        top_files(files)
    )
}

fn top_directories(files: &[PayloadFileMeta]) -> String {
    let mut groups: BTreeMap<&str, (u64, usize)> = BTreeMap::new();
    for file in files {
        let dir = match file.path.split_once('/') {
            Some((head, _)) if !head.is_empty() => head,
            _ => "(root)",
        };
        let entry = groups.entry(dir).or_insert((0, 0));
        entry.0 = entry.0.saturating_add(file.bytes);
        entry.1 += 1;
    }
    if groups.is_empty() {
        return "(none)".to_string();
    }
    let mut ranked: Vec<(&str, (u64, usize))> = groups.into_iter().collect();
    ranked.sort_by(|left, right| {
        let (left_bytes, left_count) = left.1;
        let (right_bytes, right_count) = right.1;
        right_bytes
            .cmp(&left_bytes)
            .then_with(|| right_count.cmp(&left_count))
            .then_with(|| left.0.cmp(right.0))
    });
    ranked.truncate(5);
    ranked
        .into_iter()
        .map(|(dir, (bytes, count))| {
            if dir == "(root)" {
                format!("(root) ({count} files, {bytes} bytes)")
            } else {
                format!("{dir}/ ({count} files, {bytes} bytes)")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn top_files(files: &[PayloadFileMeta]) -> String {
    if files.is_empty() {
        return "(none)".to_string();
    }
    let mut ranked: Vec<&PayloadFileMeta> = files.iter().collect();
    ranked.sort_by(|left, right| {
        right
            .bytes
            .cmp(&left.bytes)
            .then_with(|| left.path.cmp(&right.path))
    });
    ranked.truncate(5);
    ranked
        .into_iter()
        .map(|file| format!("{} ({} bytes)", file.path, file.bytes))
        .collect::<Vec<_>>()
        .join(", ")
}
