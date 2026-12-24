//! Q01 (#4716) — conditional publication harness over the in-memory Drive.
//!
//! The package and its content fingerprint advance together only when the
//! caller's base revision still matches the durable sidecar. Faults are owned
//! by `MemoryDrive`; production storage code is untouched.

use botlib::traits::DriveRepository;
use serde_json::json;

use super::isolation::{doc_key, fingerprint_key, BUCKET};
use super::memory_drive::MemoryDrive;
use crate::part_hash;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PublishResult {
    pub(super) previous_revision: u64,
    pub(super) committed: bool,
    pub(super) acknowledged: bool,
    pub(super) revision_after: u64,
    pub(super) error: Option<String>,
}

pub(super) fn stored_revision(drive: &MemoryDrive, owner: &str, id: &str) -> u64 {
    drive
        .bytes(BUCKET, &fingerprint_key(owner, id))
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|value| value.get("revision").and_then(serde_json::Value::as_u64))
        .unwrap_or(0)
}

/// Publish package bytes and their fingerprint only if the stored revision
/// still matches `expected_revision`. A post-commit write fault on the
/// fingerprint leaves both objects at the new revision while returning an
/// error, which is the ambiguous lost-acknowledgement case.
pub(super) async fn conditional_publish(
    drive: &MemoryDrive,
    owner: &str,
    id: &str,
    expected_revision: u64,
    draft: &[u8],
    html: &str,
) -> PublishResult {
    let previous_revision = stored_revision(drive, owner, id);
    if previous_revision != expected_revision {
        return PublishResult {
            previous_revision,
            committed: false,
            acknowledged: false,
            revision_after: previous_revision,
            error: Some("stale revision".to_string()),
        };
    }
    let new_revision = previous_revision.saturating_add(1);
    let package_key = doc_key(owner, id);
    let fingerprint = json!({
        "content_hash": part_hash(html.as_bytes()),
        "docx_source": true,
        "revision": new_revision,
    });

    if let Err(error) = drive
        .put_object(BUCKET, &package_key, draft.to_vec(), None)
        .await
    {
        let revision_after = stored_revision(drive, owner, id);
        let committed = revision_after == new_revision
            && drive.bytes(BUCKET, &package_key).as_deref() == Some(draft);
        return PublishResult {
            previous_revision,
            committed,
            acknowledged: false,
            revision_after,
            error: Some(error),
        };
    }

    let fingerprint_result = drive
        .put_object(
            BUCKET,
            &fingerprint_key(owner, id),
            fingerprint.to_string().into_bytes(),
            Some("application/json"),
        )
        .await;
    let revision_after = stored_revision(drive, owner, id);
    let committed = revision_after == new_revision
        && drive.bytes(BUCKET, &package_key).as_deref() == Some(draft);
    match fingerprint_result {
        Ok(()) => PublishResult {
            previous_revision,
            committed,
            acknowledged: true,
            revision_after,
            error: None,
        },
        Err(error) => PublishResult {
            previous_revision,
            committed,
            acknowledged: false,
            revision_after,
            error: Some(error),
        },
    }
}
