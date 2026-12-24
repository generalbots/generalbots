//! Remote revision checks for the save-back (#4693).
//!
//! A retry must replay the source revision it was scheduled for. Before an
//! upload the writer compares the remote file with the base snapshot, the last
//! candidate committed by this process and the candidate it is about to write:
//! an unrelated remote revision is refused instead of overwritten, and a
//! candidate that already landed (a timed-out response) finishes without an
//! extra write.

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

    /// Compares the remote file with the base snapshot, our last committed
    /// bytes and the candidate. Returns `Ok(true)` when the candidate is
    /// already present (idempotent retry after a lost response), `Ok(false)`
    /// when the upload must proceed, and `Conflict` when the remote changed
    /// since it was opened.
    pub(super) async fn precheck_upload(
        &self,
        key: &str,
        bucket: &str,
        target: &SaveBackTarget,
        sheet: &Spreadsheet,
        candidate_hash: &str,
    ) -> Result<bool, SaveBackCode> {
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
            if self.committed_hash(key).as_deref() == Some(candidate_hash) {
                return Ok(false);
            }
            return Ok(true);
        }
        if target.in_place {
            let mut allowed: Vec<String> = Vec::new();
            if let Some(source) = sheet.source_bytes.as_deref() {
                allowed.push(hash_bytes(source));
            }
            if let Some(last) = self.committed_hash(key) {
                allowed.push(last);
            }
            if !allowed.iter().any(|hash| hash == &remote_hash) {
                log::warn!(
                    "sheet save-back: remote source {} changed since it was opened; refusing overwrite",
                    target.path
                );
                return Err(SaveBackCode::Conflict);
            }
        }
        Ok(false)
    }
}
