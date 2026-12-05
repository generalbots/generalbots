//! Pure decisions for the Google Drive transfer surface (#3142).
//!
//! Everything in this module answers a question without touching the network
//! or the database: whether a destination key may be written and what an export
//! should do when the remote file changed. The format map and export URLs live
//! in [`super::formats`]; the route and the job runner execute the decision.
//!
//! This split is what makes the issue's test plan possible without a fake
//! Drive server: the export MIME map, import dedupe, conflict policy and path
//! traversal are all asserted in one place.

use std::collections::BTreeSet;

use super::formats::{export_formats, ExportFormat};

/// Per-file cap for one import or export. A larger item is skipped with a
/// typed reason instead of exhausting the request's memory.
pub const MAX_TRANSFER_BYTES: usize = 100 * 1024 * 1024;
/// Items one folder job may contain; protects the provider quota and the job
/// table from a root-folder import by accident.
pub const MAX_IMPORT_ITEMS: usize = 5000;
/// Folder depth one import may walk.
pub const MAX_FOLDER_DEPTH: u32 = 20;

/// Why a transfer request was refused before anything was executed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferError {
    /// The requested format cannot represent this MIME type.
    UnsupportedFormat {
        /// The item's MIME type.
        mime: String,
        /// What the caller asked for, if anything.
        requested: Option<String>,
    },
    /// The destination key tried to leave the destination prefix.
    Path(PathIssue),
}

/// Resolve the export format for an item.
///
/// * a blob is downloaded as-is; asking for a format is a caller mistake;
/// * a Google-native item defaults to its first format;
/// * an unsupported requested format is refused instead of silently replaced.
pub fn resolve_export_format(
    mime: &str,
    requested: Option<&str>,
) -> Result<Option<ExportFormat>, TransferError> {
    let formats = export_formats(mime);
    if formats.is_empty() {
        return match requested.map(str::trim).filter(|value| !value.is_empty()) {
            Some(value) => Err(TransferError::UnsupportedFormat {
                mime: mime.to_string(),
                requested: Some(value.to_string()),
            }),
            None => Ok(None),
        };
    }
    match requested.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(formats.first().copied()),
        Some(value) => ExportFormat::parse(value)
            .filter(|format| formats.contains(format))
            .map(Some)
            .ok_or_else(|| TransferError::UnsupportedFormat {
                mime: mime.to_string(),
                requested: Some(value.to_string()),
            }),
    }
}

/// Why a destination key was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathIssue {
    /// No usable segment.
    Empty,
    /// An absolute path (`/etc/passwd`).
    Absolute,
    /// A backslash: an ambiguous separator that platforms disagree about.
    Backslash,
    /// A `.` or `..` segment.
    ParentSegment,
    /// A control character or NUL.
    Control,
    /// A segment longer than 200 characters.
    SegmentTooLong,
    /// More than 40 segments.
    TooDeep,
}

impl PathIssue {
    /// Stable code for the API and the job report.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Empty => "empty_path",
            Self::Absolute => "absolute_path",
            Self::Backslash => "backslash_path",
            Self::ParentSegment => "parent_segment",
            Self::Control => "control_character",
            Self::SegmentTooLong => "segment_too_long",
            Self::TooDeep => "too_deep",
        }
    }
}

/// Validate one path segment produced by a caller or a provider. Returns the
/// trimmed segment, or the reason it cannot be written.
fn safe_segment(segment: &str) -> Result<&str, PathIssue> {
    let segment = segment.trim();
    if segment.is_empty() {
        return Err(PathIssue::Empty);
    }
    if segment.chars().any(char::is_control) {
        return Err(PathIssue::Control);
    }
    if segment == "." || segment == ".." {
        return Err(PathIssue::ParentSegment);
    }
    if segment.chars().count() > 200 {
        return Err(PathIssue::SegmentTooLong);
    }
    Ok(segment)
}

/// Join a destination prefix and a relative path into one GB Drive key.
///
/// The whole input is validated: an absolute path, a backslash, a `.`/`..`
/// segment, a control character or an absurd depth is refused with a typed
/// reason. Repeated `/` and leading/trailing separators inside the relative
/// path are collapsed because they cannot escape the prefix.
pub fn safe_destination_key(prefix: &str, relative: &str) -> Result<String, PathIssue> {
    if prefix.starts_with('/') || relative.starts_with('/') {
        return Err(PathIssue::Absolute);
    }
    if prefix.contains('\\') || relative.contains('\\') {
        return Err(PathIssue::Backslash);
    }
    let mut segments: Vec<String> = Vec::new();
    for part in prefix
        .split('/')
        .chain(relative.split('/'))
        .filter(|part| !part.is_empty())
    {
        let segment = safe_segment(part)?;
        segments.push(segment.to_string());
    }
    if segments.is_empty() {
        return Err(PathIssue::Empty);
    }
    if segments.len() > 40 {
        return Err(PathIssue::TooDeep);
    }
    Ok(segments.join("/"))
}

/// Immutable remote metadata the conflict check compares against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteVersion {
    /// Drive file id.
    pub remote_id: String,
    /// Name at the time it was read.
    pub name: String,
    /// `version` reported by Drive.
    pub version: Option<String>,
}

/// What the caller wants when the destination already has the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictPolicy {
    /// Leave the remote file untouched.
    Skip,
    /// Replace it, but only when the version the caller saw is still current.
    Overwrite,
    /// Create a second file and keep both.
    KeepBoth,
}

impl ConflictPolicy {
    /// Parse the API value.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "skip" => Some(Self::Skip),
            "overwrite" => Some(Self::Overwrite),
            "keep_both" | "keep-both" | "keepboth" => Some(Self::KeepBoth),
            _ => None,
        }
    }

    /// Canonical API value.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Skip => "skip",
            Self::Overwrite => "overwrite",
            Self::KeepBoth => "keep_both",
        }
    }
}

/// The decision an export executes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportDecision {
    /// Upload a new file with this name.
    Create {
        /// Name to store.
        name: String,
    },
    /// Replace the existing file.
    Update {
        /// Drive id to update.
        remote_id: String,
        /// Name to store.
        name: String,
        /// Version that was replaced.
        remote_version: Option<String>,
    },
    /// Do nothing and report the untouched file.
    Skip {
        /// Drive id that was left alone.
        remote_id: String,
        /// Its current version.
        remote_version: Option<String>,
    },
    /// Both versions must be reported to the operator.
    Conflict {
        /// Drive id whose version differs.
        remote_id: String,
        /// Version the caller expected.
        expected_version: Option<String>,
        /// Version the provider reports now.
        remote_version: Option<String>,
    },
}

/// Decide an export.
///
/// * no remote file → create;
/// * `Skip` → skip whatever the versions say;
/// * `KeepBoth` → create a deterministic second name;
/// * `Overwrite` → update only when the caller's expected version matches (or
///   it supplied none, which is the explicit "replace by id" case); otherwise
///   report both versions.
pub fn decide_export(
    policy: ConflictPolicy,
    existing: Option<&RemoteVersion>,
    expected_version: Option<&str>,
    name: &str,
) -> ExportDecision {
    let Some(existing) = existing else {
        return ExportDecision::Create {
            name: name.to_string(),
        };
    };
    match policy {
        ConflictPolicy::Skip => ExportDecision::Skip {
            remote_id: existing.remote_id.clone(),
            remote_version: existing.version.clone(),
        },
        ConflictPolicy::KeepBoth => ExportDecision::Create {
            name: keep_both_name(name),
        },
        ConflictPolicy::Overwrite => {
            let expected = expected_version.map(str::trim).filter(|v| !v.is_empty());
            let matches = match expected {
                None => true,
                Some(expected) => existing.version.as_deref() == Some(expected),
            };
            if matches {
                ExportDecision::Update {
                    remote_id: existing.remote_id.clone(),
                    name: name.to_string(),
                    remote_version: existing.version.clone(),
                }
            } else {
                ExportDecision::Conflict {
                    remote_id: existing.remote_id.clone(),
                    expected_version: expected.map(String::from),
                    remote_version: existing.version.clone(),
                }
            }
        }
    }
}

/// Deterministic second name for `KeepBoth`: `report.pdf` →
/// `report (General Bots copy).pdf`.
pub fn keep_both_name(name: &str) -> String {
    let trimmed = name.trim();
    match trimmed.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() && !extension.is_empty() => {
            format!("{stem} (General Bots copy).{extension}")
        }
        _ => format!("{trimmed} (General Bots copy)"),
    }
}

/// True when this remote item was already written to the destination bucket.
/// The ledger key is the remote id: renaming the item must not import it twice.
pub fn import_is_duplicate(recorded: &BTreeSet<String>, remote_id: &str) -> bool {
    recorded.contains(remote_id)
}

#[cfg(test)]
#[path = "../gdrive_transfer_tests.rs"]
mod tests;
