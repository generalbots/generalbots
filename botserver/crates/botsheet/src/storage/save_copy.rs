//! #4690 — typed save-copy write for a read-only/denied source file.
//!
//! When the save-back refuses the opened source with `write_denied`, the save
//! reply's `source_update.copy_action` offers `save_copy` to the canonical
//! `.gbsheet.xlsx` sibling. This module performs that write after the caller
//! has authenticated and authorised the workbook:
//!
//! * the destination is recomputed from the workbook's source coordinates and
//!   must match a client-supplied `destination`;
//! * unsafe paths (empty segments, traversal, backslashes, control characters),
//!   the source path itself and an already-existing destination are refused;
//! * the owner/tenant gate is re-run on the destination before any write;
//! * the candidate is produced with the same `produce_xlsx` plan as the save
//!   and verified to be an OOXML package before the upload.
//!
//! Neither the opened source nor the persisted working copy is modified.

use botsheet_core::state::{drive_error_is_not_found, DriveOps, SaveBackCode, SaveBackState};
use botsheet_core::types::Spreadsheet;
use std::sync::Arc;

const XLSX_MIME: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// Exact sibling destination reported by `source_update.copy_action`.
pub fn copy_destination(target_path: &str) -> String {
    if target_path.ends_with(".gbsheet.xlsx") {
        target_path.to_string()
    } else {
        super::sibling_xlsx_path(target_path)
    }
}

/// True when a destination/source path has no traversal, empty segment,
/// leading or trailing whitespace, control character or backslash.
pub fn is_safe_copy_path(path: &str) -> bool {
    if path.is_empty() || path.trim() != path || path.starts_with('/') {
        return false;
    }
    if path.chars().any(|c| c.is_control() || c == '\\') {
        return false;
    }
    path.split('/')
        .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

/// A Drive permission/read-only refusal is terminal and offers the copy path;
/// transient transport failures stay retryable.
pub fn is_read_only_error(error: &str) -> bool {
    let lowered = error.to_ascii_lowercase();
    lowered.contains("access denied")
        || lowered.contains("access_denied")
        || lowered.contains("accessdenied")
        || lowered.contains("permission denied")
        || lowered.contains("read-only")
        || lowered.contains("readonly")
        || lowered.contains("forbidden")
        || lowered.contains("status 403")
        || lowered.contains(" 403 ")
}

/// What the save-copy operation wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveCopyReceipt {
    pub id: String,
    pub bucket: String,
    pub source_path: String,
    pub destination: String,
    pub bytes: usize,
}

/// Typed reasons the copy was refused or failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveCopyError {
    NoSource,
    NotOffered,
    DestinationMismatch {
        expected: String,
        requested: String,
    },
    UnsafeDestination(String),
    Forbidden(String),
    DestinationExists(String),
    StorageUnavailable(String),
    ProduceFailed(String),
    InvalidCandidate,
    UploadFailed(String),
}

impl SaveCopyError {
    /// Stable machine code for the JSON refusal.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoSource => "sheet_copy_no_source",
            Self::NotOffered => "sheet_copy_not_available",
            Self::DestinationMismatch { .. } => "sheet_copy_destination_mismatch",
            Self::UnsafeDestination(_) => "sheet_copy_destination_unsafe",
            Self::Forbidden(_) => "sheet_copy_forbidden",
            Self::DestinationExists(_) => "sheet_copy_destination_exists",
            Self::StorageUnavailable(_) => "sheet_copy_storage_unavailable",
            Self::ProduceFailed(_) => "sheet_copy_produce_failed",
            Self::InvalidCandidate => "sheet_copy_candidate_invalid",
            Self::UploadFailed(_) => "sheet_copy_upload_failed",
        }
    }
}

/// Produces and verifies the package that a save-copy would upload.
pub fn produce_copy_candidate(sheet: &Spreadsheet) -> Result<Vec<u8>, SaveCopyError> {
    let produced = super::produce_xlsx(sheet).map_err(SaveCopyError::ProduceFailed)?;
    if !super::xlsx_source::is_ooxml_package(&produced.bytes) {
        return Err(SaveCopyError::InvalidCandidate);
    }
    Ok(produced.bytes)
}

/// Writes the verified candidate to the canonical sibling destination.
///
/// `status` must be the workbook's current write-back state and must be
/// `failed` with `write_denied`; any other state refuses (`NotOffered`).
pub async fn write_save_copy(
    drive: &Arc<dyn DriveOps>,
    sheet: &Spreadsheet,
    status: &SaveBackState,
    requested_destination: Option<&str>,
) -> Result<SaveCopyReceipt, SaveCopyError> {
    let bucket = sheet
        .source_bucket
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(SaveCopyError::NoSource)?;
    let source_path = sheet
        .source_path
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or(SaveCopyError::NoSource)?;
    let status_path = match status {
        SaveBackState::Failed { code, path, .. } if *code == SaveBackCode::WriteDenied => {
            path.as_str()
        }
        _ => return Err(SaveCopyError::NotOffered),
    };
    let target = super::save_back_target(sheet).ok_or(SaveCopyError::NoSource)?;
    if status_path != target.path {
        return Err(SaveCopyError::NotOffered);
    }
    let destination = copy_destination(&target.path);
    if let Some(requested) = requested_destination {
        if requested != destination {
            return Err(SaveCopyError::DestinationMismatch {
                expected: destination,
                requested: requested.to_string(),
            });
        }
    }
    if !is_safe_copy_path(source_path) || !is_safe_copy_path(&destination) {
        return Err(SaveCopyError::UnsafeDestination(destination));
    }
    if destination == source_path {
        return Err(SaveCopyError::UnsafeDestination(destination));
    }
    let bucket = crate::tenant_access::ensure_source_writable(
        &sheet.owner_id,
        bucket,
        &destination,
    )
    .map_err(|(_, body)| {
        let message = body
            .0
            .get("error")
            .and_then(|value| value.as_str())
            .unwrap_or("Access denied for this copy destination")
            .to_string();
        SaveCopyError::Forbidden(message)
    })?;

    match drive.get_object(&bucket, &destination).await {
        Ok(_) => return Err(SaveCopyError::DestinationExists(destination)),
        Err(error) if drive_error_is_not_found(&error) => {}
        Err(error) => {
            log::warn!("sheet save-copy: cannot check destination {destination}: {error}");
            return Err(SaveCopyError::StorageUnavailable(error));
        }
    }

    let candidate = produce_copy_candidate(sheet)?;
    let bytes = candidate.len();
    drive
        .put_object(&bucket, &destination, candidate, XLSX_MIME)
        .await
        .map_err(|error| {
            log::warn!("sheet save-copy: upload of {destination} failed: {error}");
            SaveCopyError::UploadFailed(error)
        })?;
    Ok(SaveCopyReceipt {
        id: sheet.id.clone(),
        bucket,
        source_path: source_path.to_string(),
        destination,
        bytes,
    })
}
