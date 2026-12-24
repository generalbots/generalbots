//! Remote revision checks for the save-back (#4693).
//!
//! A retry must replay the exact operation, source revision and candidate it
//! was scheduled for. Before an upload the writer compares the remote file
//! with the base snapshot, the durable committed ledger, the in-memory last
//! committed hash and the candidate it is about to write: a stale operation or
//! an unrelated remote revision is refused instead of overwritten, and a
//! candidate that already landed (a lost response, duplicate request) finishes
//! without an extra write. The storage trait has no ETag/conditional put, so
//! SHA-256 content preconditions are the strongest offline guard available.

use super::identity::{operation_id, source_revision};
use super::*;
use sha2::{Digest, Sha256};

pub(super) fn hash_bytes(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn is_missing_remote(error: &str) -> bool {
    let lowered = error.to_ascii_lowercase();
    lowered.contains("404")
        || lowered.contains("no such")
        || lowered.contains("not found")
        || lowered.contains("does not exist")
}

impl WriterInner {
    /// Records the hash of bytes this process just wrote or confirmed remote.
    pub(super) fn remember_committed(&self, key: &str, hash: &str) {
        let mut map = lock(&self.committed);
        if map.len() > MAX_ENTRIES && !map.contains_key(key) {
            map.clear();
        }
        map.insert(key.to_string(), hash.to_string());
    }

    pub(super) fn committed_hash(&self, key: &str) -> Option<String> {
        lock(&self.committed).get(key).cloned()
    }

    /// Compares the remote file with the operation identity, base snapshot,
    /// durable/in-memory committed revisions and the candidate. Returns
    /// `Ok(true)` when the candidate is already present (idempotent retry or
    /// duplicate request), `Ok(false)` when the upload must proceed, and
    /// `Conflict` for a stale operation, conflicting duplicate or externally
    /// changed target.
    pub(super) async fn precheck_upload(
        &self,
        key: &str,
        bucket: &str,
        target: &SaveBackTarget,
        sheet: &Spreadsheet,
        candidate_hash: &str,
    ) -> Result<bool, SaveBackCode> {
        let current_operation = operation_id(sheet, target, Some(candidate_hash));
        let base_revision = source_revision(sheet);
        let ledger = self.ledger_record(sheet).await?;
        let mut allowed_hashes: Vec<String> = Vec::new();
        if target.in_place {
            if let Some(base) = &base_revision {
                allowed_hashes.push(base.clone());
            }
        }
        if let Some(last) = self.committed_hash(key) {
            allowed_hashes.push(last);
        }
        if let Some(record) = &ledger {
            if record.operation_time > sheet.updated_at {
                log::warn!(
                    "sheet save-back: refusing stale replay for {}; ledger has a newer operation",
                    target.path
                );
                return Err(SaveBackCode::Conflict);
            }
            let same_target = record.bucket == target.bucket && record.path == target.path;
            if same_target && record.operation_time == sheet.updated_at {
                if record.operation_id != current_operation {
                    log::warn!(
                        "sheet save-back: refusing conflicting duplicate operation for {}",
                        target.path
                    );
                    return Err(SaveBackCode::Conflict);
                }
                if record.committed_revision != candidate_hash {
                    log::warn!(
                        "sheet save-back: duplicate operation for {} carries different bytes",
                        target.path
                    );
                    return Err(SaveBackCode::Conflict);
                }
            }
            if same_target {
                let same_base = record.source_revision == base_revision;
                let reopened_from_committed =
                    base_revision.as_deref() == Some(record.committed_revision.as_str());
                if same_base || reopened_from_committed {
                    allowed_hashes.push(record.committed_revision.clone());
                }
            }
        }

        let remote = match self.drive.get_object(bucket, &target.path).await {
            Ok(bytes) => bytes,
            Err(error) if is_missing_remote(&error) => return Ok(false),
            Err(error) => {
                log::warn!(
                    "sheet save-back: cannot read {} before writing: {error}",
                    target.path
                );
                return Err(SaveBackCode::StorageFailed);
            }
        };
        let remote_hash = hash_bytes(&remote);
        if remote_hash == candidate_hash {
            return Ok(true);
        }
        if allowed_hashes.iter().any(|hash| hash == &remote_hash) {
            return Ok(false);
        }
        log::warn!(
            "sheet save-back: remote target {} changed since it was opened; refusing overwrite",
            target.path
        );
        Err(SaveBackCode::Conflict)
    }
}
