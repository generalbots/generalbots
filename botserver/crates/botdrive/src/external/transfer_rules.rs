//! Rules shared by every external-drive transfer surface (#3142, #3143).
//!
//! Google Drive and OneDrive differ in vocabulary — page tokens, versions,
//! upload shapes — but they must answer the same questions the same way:
//! may this destination key be written, is this remote item already imported,
//! and what should an export do when the remote counterpart exists? Keeping
//! those answers here (instead of once per provider) is what makes the transfer
//! contract *shared*: the conflict policy a caller sends to OneDrive is parsed
//! by the same code that parses it for Google Drive, so `skip`, `overwrite` and
//! `keep_both` cannot drift apart.
//!
//! Nothing in this module touches the network or the database, which is what
//! lets both providers' test suites assert the contract without a fake server.

use std::collections::BTreeSet;

/// Per-file cap for one import or export. A larger item is skipped with a
/// typed reason instead of exhausting the request's memory.
pub const MAX_TRANSFER_BYTES: usize = 100 * 1024 * 1024;
/// Items one folder job may contain; protects the provider quota and the job
/// table from a root-folder import by accident.
pub const MAX_IMPORT_ITEMS: usize = 5000;
/// Folder depth one import may walk.
pub const MAX_FOLDER_DEPTH: u32 = 20;
/// Segments one destination key may have. A key deeper than this is a caller
/// mistake, not a tree.
pub const MAX_KEY_SEGMENTS: usize = 40;
/// Longest single destination segment.
pub const MAX_SEGMENT_CHARS: usize = 200;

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
    /// A segment longer than [`MAX_SEGMENT_CHARS`].
    SegmentTooLong,
    /// More than [`MAX_KEY_SEGMENTS`] segments.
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
    if segment.chars().count() > MAX_SEGMENT_CHARS {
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
    if segments.len() > MAX_KEY_SEGMENTS {
        return Err(PathIssue::TooDeep);
    }
    Ok(segments.join("/"))
}

/// Immutable remote metadata the conflict check compares against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteVersion {
    /// Provider file id.
    pub remote_id: String,
    /// Name at the time it was read.
    pub name: String,
    /// Opaque version marker (`version` in Drive, `eTag`/`cTag` in Graph).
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
        /// Remote id to update.
        remote_id: String,
        /// Name to store.
        name: String,
        /// Version that was replaced.
        remote_version: Option<String>,
    },
    /// Do nothing and report the untouched file.
    Skip {
        /// Remote id that was left alone.
        remote_id: String,
        /// Its current version.
        remote_version: Option<String>,
    },
    /// Both versions must be reported to the operator.
    Conflict {
        /// Remote id whose version differs.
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
#[path = "transfer_rules_tests.rs"]
mod tests;
