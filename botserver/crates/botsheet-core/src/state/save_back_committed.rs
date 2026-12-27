//! Durable committed-revision ledger for save-back replay identity (#4693).
//!
//! The pending-write marker only exists while a write is owed. Once a write
//! lands, a restarted process still needs the SHA-256 it committed so a later
//! edit can be patched over our own previous revision instead of being
//! mistaken for an external conflict. This sidecar records that identity next
//! to the workbook; it is keyed by owner/sheet id and carries metadata only.

use super::{get_user_sheets_path, DriveOps};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Identity of the last package this server committed to a workbook target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommittedWriteRecord {
    pub sheet_id: String,
    pub owner_id: String,
    pub bucket: String,
    pub path: String,
    /// Operation identity that produced the committed package.
    pub operation_id: String,
    /// Timestamp carried by the workbook model for that operation.
    pub operation_time: DateTime<Utc>,
    /// SHA-256 of the retained source package the model was opened from.
    #[serde(default)]
    pub source_revision: Option<String>,
    /// SHA-256 of the package bytes confirmed on the target.
    pub committed_revision: String,
    #[serde(default)]
    pub target_in_place: bool,
    pub updated_at: DateTime<Utc>,
}

/// Reads and writes the committed-revision sidecar of a workbook.
#[derive(Clone)]
pub struct SaveBackLedger {
    drive: Arc<dyn DriveOps>,
}

impl SaveBackLedger {
    #[must_use]
    pub fn new(drive: Arc<dyn DriveOps>) -> Self {
        Self { drive }
    }

    /// Sidecar key: inside the workbook prefix and carrying `.save-back` so a
    /// listing/delete treats it as part of that workbook, never a document.
    #[must_use]
    pub fn key(owner_id: &str, sheet_id: &str) -> String {
        format!(
            "{}/{sheet_id}.save-back",
            get_user_sheets_path(owner_id)
        )
    }

    /// Persists the last committed revision identity (best effort at caller).
    pub async fn record(&self, record: &CommittedWriteRecord) -> Result<(), String> {
        let body = serde_json::to_vec(record)
            .map_err(|error| format!("committed-write record serialization failed: {error}"))?;
        self.drive
            .put_object(
                "gbo",
                &Self::key(&record.owner_id, &record.sheet_id),
                body,
                "application/json",
            )
            .await
    }

    /// Loads the committed identity, distinguishing absence from a read error.
    pub async fn load(
        &self,
        owner_id: &str,
        sheet_id: &str,
    ) -> Result<Option<CommittedWriteRecord>, String> {
        match self
            .drive
            .get_object("gbo", &Self::key(owner_id, sheet_id))
            .await
        {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(record) => Ok(Some(record)),
                Err(error) => {
                    log::warn!(
                        "sheet save-back: committed ledger for {sheet_id} is unreadable: {error}"
                    );
                    Ok(None)
                }
            },
            Err(error) if is_missing_remote(&error) => Ok(None),
            Err(error) => Err(error),
        }
    }
}

fn is_missing_remote(error: &str) -> bool {
    let lowered = error.to_ascii_lowercase();
    lowered.contains("404")
        || lowered.contains("no such")
        || lowered.contains("not found")
        || lowered.contains("does not exist")
}
