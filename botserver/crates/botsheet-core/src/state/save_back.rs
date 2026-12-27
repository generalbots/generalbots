//! Durable save-back state machine (#3272).
//!
//! `save_sheet_to_drive` persists the JSON working copy and then writes the
//! package back to the Drive file the workbook was opened from. That second
//! write used to run in a detached task whose only failure trace was a log
//! line: a transient storage error — or a restart between the response and the
//! upload — left the file stale while the save answered success.
//!
//! The write-back is now awaited (bounded) and its outcome is part of the save
//! result ([`SaveBackState`]). A storage failure keeps the model, which is
//! already persisted, and schedules a bounded retry with exponential backoff
//! ([`SaveBackPolicy`]); the pending write is recorded next to the workbook
//! ([`SaveBackJournal`]) so a restart can still reconcile it, and the save
//! response plus `/api/sheet/save-status` report it.
//!
//! Nothing here invents a second source of truth: the workbook JSON remains the
//! durable artifact, the journal only names the file write that is still owed.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;

use super::{get_user_sheets_path, DriveOps};
use crate::types::{SheetSaveOutcome, Spreadsheet};

/// Why a write-back to the opened file did not complete.
///
/// Machine codes only: the value travels in the save response, the status
/// endpoint and the logs, and is never built from a provider error string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveBackCode {
    /// The source coordinates were refused by the tenant gate (#3173). A retry
    /// cannot help: the working copy and the source stay untouched.
    WriteDenied,
    /// The package could not be produced from the model, so there are no bytes
    /// to write. The file is unchanged and the model is intact.
    ProduceFailed,
    /// The public links of the key could not be revoked before the overwrite
    /// (GHSA-7g4m-qrx4-c49j). Fail closed: nothing was uploaded.
    LinkRevokeFailed,
    /// The remote source changed after it was opened and no longer matches the
    /// base snapshot, the last write by this process, or the candidate bytes.
    /// The working model is preserved; the remote file is not overwritten.
    Conflict,
    /// `put_object` answered an error — the retryable case.
    StorageFailed,
    /// `put_object` did not answer within the attempt budget — also retried.
    TimedOut,
    /// Every scheduled attempt failed; this is the terminal state.
    RetryExhausted,
}

impl SaveBackCode {
    /// Stable machine-readable label.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WriteDenied => "write_denied",
            Self::ProduceFailed => "produce_failed",
            Self::LinkRevokeFailed => "link_revoke_failed",
            Self::Conflict => "conflict",
            Self::StorageFailed => "storage_failed",
            Self::TimedOut => "write_timeout",
            Self::RetryExhausted => "retry_exhausted",
        }
    }

    /// True when another attempt may succeed.
    #[must_use]
    pub fn is_retryable(self) -> bool {
        matches!(self, Self::StorageFailed | Self::TimedOut)
    }
}

/// State of the write-back to the opened Drive file.
///
/// Serialized internally tagged (`{"state":"pending_retry",…}`) so the save
/// response and the status endpoint carry the same shape.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SaveBackState {
    /// The workbook was never opened from Drive: there is no file to write.
    #[default]
    NoTarget,
    /// The file now holds the edits (possibly after a retry).
    Ok {
        attempts: u32,
        path: String,
        in_place: bool,
    },
    /// The model is saved; the file write failed and a retry is scheduled.
    PendingRetry {
        code: SaveBackCode,
        attempts: u32,
        next_retry_in_ms: u64,
        path: String,
    },
    /// The model is saved; the file write gave up (terminal for this save).
    Failed {
        code: SaveBackCode,
        attempts: u32,
        path: String,
    },
}

impl SaveBackState {
    /// A completed write to `path` after `attempts` upload attempts.
    #[must_use]
    pub fn ok(attempts: u32, path: &str, in_place: bool) -> Self {
        Self::Ok {
            attempts,
            path: path.to_string(),
            in_place,
        }
    }

    /// True when the file holds the edits (or there was nothing to write).
    #[must_use]
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::NoTarget | Self::Ok { .. })
    }

    /// True when the model is saved but the file write is owed.
    #[must_use]
    pub fn is_pending(&self) -> bool {
        matches!(self, Self::PendingRetry { .. })
    }

    /// True when the write gave up for this save.
    #[must_use]
    pub fn is_failed(&self) -> bool {
        matches!(self, Self::Failed { .. })
    }

    /// The typed reason of a write-back that did not complete.
    #[must_use]
    pub fn code(&self) -> Option<SaveBackCode> {
        match self {
            Self::PendingRetry { code, .. } | Self::Failed { code, .. } => Some(*code),
            Self::NoTarget | Self::Ok { .. } => None,
        }
    }

    /// The stable label of the variant (`no_target`, `ok`, `pending_retry`,
    /// `failed`), for logs and assertions.
    #[must_use]
    pub fn state_string(&self) -> &'static str {
        match self {
            Self::NoTarget => "no_target",
            Self::Ok { .. } => "ok",
            Self::PendingRetry { .. } => "pending_retry",
            Self::Failed { .. } => "failed",
        }
    }

    /// Upload attempts spent so far (0 when there was nothing to write).
    #[must_use]
    pub fn attempts(&self) -> u32 {
        match self {
            Self::NoTarget => 0,
            Self::Ok { attempts, .. }
            | Self::PendingRetry { attempts, .. }
            | Self::Failed { attempts, .. } => *attempts,
        }
    }

    /// Milliseconds until the scheduled retry, when one is pending.
    #[must_use]
    pub fn retry_in_ms(&self) -> Option<u64> {
        match self {
            Self::PendingRetry {
                next_retry_in_ms, ..
            } => Some(*next_retry_in_ms),
            _ => None,
        }
    }

    /// The destination file, when there is one.
    #[must_use]
    pub fn path(&self) -> Option<&str> {
        match self {
            Self::NoTarget => None,
            Self::Ok { path, .. } | Self::PendingRetry { path, .. } | Self::Failed { path, .. } => {
                Some(path)
            }
        }
    }

    /// The sentence a save message appends when the file write did not finish.
    /// `None` for a clean save, which keeps the existing message intact.
    #[must_use]
    pub fn message_suffix(&self) -> Option<String> {
        match self {
            Self::NoTarget | Self::Ok { .. } => None,
            Self::PendingRetry {
                code,
                attempts,
                next_retry_in_ms,
                path,
            } => Some(format!(
                " — the write to {path} is pending retry ({}, attempt {attempts}, next in {next_retry_in_ms} ms); your edits are saved locally",
                code.as_str()
            )),
            Self::Failed {
                code,
                attempts,
                path,
            } => Some(format!(
                " — the write to {path} failed ({}, attempts {attempts}); your edits are saved locally and the file is unchanged",
                code.as_str()
            )),
        }
    }

    /// The HTTP error code the save/status answer names for a write-back that
    /// did not complete.
    #[must_use]
    pub fn response_code(&self) -> Option<&'static str> {
        match self {
            Self::NoTarget | Self::Ok { .. } => None,
            Self::PendingRetry { .. } => Some("sheet_write_back_pending"),
            Self::Failed { .. } => Some("sheet_write_back_failed"),
        }
    }
}

/// Retry budget and attempt deadline for the save-back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveBackPolicy {
    /// Total upload attempts, the first one included.
    pub max_attempts: u32,
    /// First backoff step; doubles every attempt.
    pub base_delay_ms: u64,
    /// Ceiling for the backoff step.
    pub max_delay_ms: u64,
    /// Budget for one `put_object` round-trip.
    pub attempt_timeout: Duration,
}

impl Default for SaveBackPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 4,
            base_delay_ms: 500,
            max_delay_ms: 8_000,
            attempt_timeout: Duration::from_secs(10),
        }
    }
}

impl SaveBackPolicy {
    /// Backoff before retry number `attempt` (1-based), exponential and capped.
    #[must_use]
    pub fn delay_ms(&self, attempt: u32) -> u64 {
        let step = attempt.max(1).saturating_sub(1).min(16);
        let factor = 1u64.checked_shl(step).unwrap_or(u64::MAX);
        self.base_delay_ms
            .saturating_mul(factor)
            .min(self.max_delay_ms)
    }
}

/// The durable record of a file write that is still owed for a workbook.
///
/// Stored next to the workbook (`…/{sheet_id}.pending-write`) so a restart can
/// reconcile it. The record carries coordinates and counters only — never cell
/// content, which already lives in the workbook JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingWriteRecord {
    pub sheet_id: String,
    pub owner_id: String,
    pub bucket: String,
    pub path: String,
    pub code: SaveBackCode,
    pub attempts: u32,
    /// True when the retry budget is spent and the record is a tombstone.
    pub terminal: bool,
    /// SHA-256 of the opened source package when the attempt was scheduled, so
    /// a restarted process can detect a changed remote revision (#4693).
    #[serde(default)]
    pub source_revision: Option<String>,
    /// Stable identity of the edit operation that owed this write.
    #[serde(default)]
    pub operation_id: Option<String>,
    /// True when the write targets the opened file in place (not a sibling).
    #[serde(default)]
    pub target_in_place: bool,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

/// Reads and writes the pending-write marker of a workbook.
#[derive(Clone)]
pub struct SaveBackJournal {
    drive: Arc<dyn DriveOps>,
}

impl SaveBackJournal {
    #[must_use]
    pub fn new(drive: Arc<dyn DriveOps>) -> Self {
        Self { drive }
    }

    /// Key of the marker: it sits inside the workbook's prefix and carries the
    /// workbook id, so delete and listing treat it as part of that document.
    #[must_use]
    pub fn marker_key(owner_id: &str, sheet_id: &str) -> String {
        format!(
            "{}/{sheet_id}.pending-write",
            get_user_sheets_path(owner_id)
        )
    }

    /// Persists the marker (best effort: a failure is logged by the caller).
    pub async fn record(&self, record: &PendingWriteRecord) -> Result<(), String> {
        let body = serde_json::to_vec(record)
            .map_err(|e| format!("pending-write record serialization failed: {e}"))?;
        self.drive
            .put_object(
                "gbo",
                &Self::marker_key(&record.owner_id, &record.sheet_id),
                body,
                "application/json",
            )
            .await
    }

    /// Removes the marker once the file holds the edits.
    pub async fn clear(&self, owner_id: &str, sheet_id: &str) -> Result<(), String> {
        self.drive
            .delete_object("gbo", &Self::marker_key(owner_id, sheet_id))
            .await
    }

    /// Loads the marker of a workbook, when one is present.
    pub async fn load(
        &self,
        owner_id: &str,
        sheet_id: &str,
    ) -> Result<Option<PendingWriteRecord>, String> {
        match self
            .drive
            .get_object("gbo", &Self::marker_key(owner_id, sheet_id))
            .await
        {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(record) => Ok(Some(record)),
                Err(e) => {
                    log::warn!(
                        "sheet save-back: pending-write marker for {sheet_id} is unreadable: {e}"
                    );
                    Ok(None)
                }
            },
            Err(e) if is_missing(&e) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// True when a Drive error means "no such object" rather than a real failure.
fn is_missing(error: &str) -> bool {
    let lowered = error.to_ascii_lowercase();
    lowered.contains("404") || lowered.contains("no such") || lowered.contains("not found")
}

/// Awaits (bounded) the write-back to the opened Drive file.
///
/// Implemented by the `botsheet` crate, which owns the package producer and the
/// tenant gate. `botsheet-core` only keeps the vocabulary, the policy and the
/// journal so every save path reports the same typed state.
#[async_trait]
pub trait SaveBackWriter: Send + Sync {
    /// Writes the edited workbook back to its source file and returns the typed
    /// outcome. Never blocks indefinitely and never hides a failure.
    async fn write_back(&self, sheet: &Spreadsheet) -> SheetSaveOutcome;

    /// Current (or last known) write-back state of a workbook, recovering a
    /// pending write recorded before a restart when that is all there is.
    async fn status(&self, owner_id: &str, sheet_id: &str) -> SaveBackState;
}

#[cfg(test)]
#[path = "save_back_tests.rs"]
mod tests;
