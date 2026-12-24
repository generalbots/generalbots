//! Operation, source-revision and committed-revision identity for save-back
//! replays (#4693).
//!
//! A retry is only allowed to replay the exact model operation and source
//! snapshot that owed the write. The pending marker carries that identity and
//! a durable ledger keeps the last committed package hash so a restart can
//! distinguish our own previous write from a concurrent external edit.

use botsheet_core::state::save_back::PendingWriteRecord;
use botsheet_core::state::{CommittedWriteRecord, SaveBackCode};

use super::remote::hash_bytes;
use super::*;

/// SHA-256 of the retained source package the model was opened from.
pub(super) fn source_revision(sheet: &Spreadsheet) -> Option<String> {
    sheet.source_bytes.as_deref().map(hash_bytes)
}

/// Stable operation identity. Including the candidate hash keeps two saves
/// with the same workbook id/timestamp distinguishable when their payload
/// differs, so a duplicate request cannot silently overwrite a newer result.
pub(super) fn operation_id(
    sheet: &Spreadsheet,
    target: &SaveBackTarget,
    candidate_hash: Option<&str>,
) -> String {
    match candidate_hash {
        Some(hash) => format!(
            "{}:{}:{}:{}",
            sheet.id,
            sheet.updated_at.timestamp_millis(),
            target.path,
            hash
        ),
        None => format!(
            "{}:{}:{}",
            sheet.id,
            sheet.updated_at.timestamp_millis(),
            target.path
        ),
    }
}

/// True when the durable marker still names the same workbook coordinates and
/// source snapshot. `None` identity fields keep older markers compatible.
pub(super) fn marker_matches_workbook(
    sheet: &Spreadsheet,
    target: &SaveBackTarget,
    record: &PendingWriteRecord,
) -> bool {
    let has_identity = record.source_revision.is_some() || record.operation_id.is_some();
    record.sheet_id == sheet.id
        && record.owner_id == sheet.owner_id
        && record.path == target.path
        && (!has_identity || record.target_in_place == target.in_place)
        && (record.source_revision.is_none() || record.source_revision == source_revision(sheet))
}

/// True when a marker's operation id matches the exact candidate being
/// replayed or the exact legacy id written before candidate hashes were
/// recorded. A marker with the same workbook/timestamp/path but a different
/// candidate hash is a foreign/stale operation and must not replay (#4693).
pub(super) fn marker_matches_operation(
    recorded: Option<&str>,
    sheet: &Spreadsheet,
    target: &SaveBackTarget,
    candidate_hash: &str,
) -> bool {
    let Some(recorded) = recorded else {
        return true;
    };
    let legacy = operation_id(sheet, target, None);
    recorded == legacy || recorded == operation_id(sheet, target, Some(candidate_hash))
}

impl WriterInner {
    /// Persists the pending marker with the supplied stable operation identity.
    pub(super) async fn record(
        &self,
        sheet: &Spreadsheet,
        target: &SaveBackTarget,
        code: SaveBackCode,
        attempts: u32,
        terminal: bool,
        operation_id: &str,
    ) {
        let record = PendingWriteRecord {
            sheet_id: sheet.id.clone(),
            owner_id: sheet.owner_id.clone(),
            bucket: target.bucket.clone(),
            path: target.path.clone(),
            code,
            attempts,
            terminal,
            source_revision: source_revision(sheet),
            operation_id: Some(operation_id.to_string()),
            target_in_place: target.in_place,
            updated_at: chrono::Utc::now(),
        };
        if let Err(error) = self.journal.record(&record).await {
            log::warn!(
                "sheet save-back: cannot record the pending write of {}: {error}",
                target.path
            );
        }
    }

    /// Terminalizes an existing marker while preserving the identity it was
    /// originally scheduled with (stale/conflicting replay rejection).
    pub(super) async fn record_preserving_identity(
        &self,
        record: &PendingWriteRecord,
        code: SaveBackCode,
        attempts: u32,
        terminal: bool,
    ) {
        let mut marker = record.clone();
        marker.code = code;
        marker.attempts = attempts;
        marker.terminal = terminal;
        marker.updated_at = chrono::Utc::now();
        if let Err(error) = self.journal.record(&marker).await {
            log::warn!(
                "sheet save-back: cannot update the pending write of {}: {error}",
                marker.path
            );
        }
    }

    pub(super) async fn clear_record(&self, sheet: &Spreadsheet) {
        if let Err(error) = self.journal.clear(&sheet.owner_id, &sheet.id).await {
            log::warn!(
                "sheet save-back: cannot clear the pending write of {}: {error}",
                sheet.id
            );
        }
    }

    /// Records a confirmed upload in memory, in the durable committed ledger
    /// and clears the pending marker.
    pub(super) async fn commit_success(
        &self,
        key: &str,
        sheet: &Spreadsheet,
        target: &SaveBackTarget,
        operation_id: &str,
        candidate_hash: &str,
    ) {
        self.remember_committed(key, candidate_hash);
        let committed = CommittedWriteRecord {
            sheet_id: sheet.id.clone(),
            owner_id: sheet.owner_id.clone(),
            bucket: target.bucket.clone(),
            path: target.path.clone(),
            operation_id: operation_id.to_string(),
            operation_time: sheet.updated_at,
            source_revision: source_revision(sheet),
            committed_revision: candidate_hash.to_string(),
            target_in_place: target.in_place,
            updated_at: chrono::Utc::now(),
        };
        if let Err(error) = self.ledger.record(&committed).await {
            log::warn!(
                "sheet save-back: cannot persist the committed revision of {}: {error}",
                target.path
            );
        }
        self.clear_record(sheet).await;
    }

    /// Loads the durable committed identity, mapping read failures to retryable
    /// storage errors instead of guessing no previous write exists.
    pub(super) async fn ledger_record(
        &self,
        sheet: &Spreadsheet,
    ) -> Result<Option<CommittedWriteRecord>, SaveBackCode> {
        self.ledger
            .load(&sheet.owner_id, &sheet.id)
            .await
            .map_err(|error| {
                log::warn!(
                    "sheet save-back: cannot read the committed ledger of {}: {error}",
                    sheet.id
                );
                SaveBackCode::StorageFailed
            })
    }

    /// Refuses a stale replay before producing/revoking anything when the
    /// ledger already names a newer operation for this workbook.
    pub(super) async fn check_ledger_epoch(
        &self,
        sheet: &Spreadsheet,
    ) -> Result<(), SaveBackCode> {
        let Some(record) = self.ledger_record(sheet).await? else {
            return Ok(());
        };
        if record.operation_time > sheet.updated_at {
            log::warn!(
                "sheet save-back: refusing stale operation {} for {} (ledger has a newer operation)",
                sheet.id,
                record.path
            );
            return Err(SaveBackCode::Conflict);
        }
        Ok(())
    }
}
