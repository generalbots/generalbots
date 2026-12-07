//! Pure decisions for the Google Drive transfer surface (#3142).
//!
//! The conflict policy, the idempotency rule and the destination-key validation
//! are provider-independent and live in [`crate::external::transfer_rules`], so
//! Google Drive and OneDrive answer them identically (#3143). What stays here is
//! the one map that is Google-specific: which export format a Google-native item
//! becomes.
//!
//! This split is what makes the issue's test plan possible without a fake
//! Drive server: the export MIME map, import dedupe, conflict policy and path
//! traversal are all asserted without a network.

use super::formats::{export_formats, ExportFormat};

pub use crate::external::transfer_rules::{
    decide_export, import_is_duplicate, keep_both_name, safe_destination_key, ConflictPolicy,
    ExportDecision, PathIssue, RemoteVersion, MAX_FOLDER_DEPTH, MAX_IMPORT_ITEMS,
    MAX_TRANSFER_BYTES,
};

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

#[cfg(test)]
#[path = "../gdrive_transfer_tests.rs"]
mod tests;
