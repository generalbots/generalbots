//! #3209 — where a [`CollabRecord`] is stored.
//!
//! Production writes one JSON sidecar per document beside the body, in the
//! tenant's Drive bucket (`users/{owner}/docs/{doc_id}.collab.json`), following
//! the `storage_docx_source` pattern. The bucket is the branch boundary; the
//! key additionally carries `branch_id` and the Drive implementation refuses a
//! key from another branch, so a routing mistake fails closed instead of
//! reading a neighbour tenant's record.
//!
//! The trait exists so the versioning, transition and permission rules can be
//! tested without a live bucket or database — `MemoryCollabStateStore` is the
//! test double and enforces the same key isolation.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use botlib::traits::DriveRepository;

use crate::state::{DbPool, DocState};
use crate::storage_core::get_user_docs_path;

use super::model::{CollabKey, CollabRecord};

/// Read result of one record: `Ok(None)` means "never written".
pub type BoxFutureRead = Pin<Box<dyn Future<Output = Result<Option<Vec<u8>>, String>> + Send>>;

/// Write result for one record.
pub type BoxFutureWrite = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;

/// Storage seam for the co-editing record.
pub trait CollabStateStore: Send + Sync + std::fmt::Debug {
    /// The stored bytes, or `None` when the document has no state yet.
    fn read(&self, key: &CollabKey) -> BoxFutureRead;
    /// Replaces the stored bytes.
    fn write(&self, key: &CollabKey, bytes: Vec<u8>) -> BoxFutureWrite;
}

/// Object path of the sidecar inside the tenant bucket.
#[must_use]
pub fn record_path(key: &CollabKey) -> String {
    format!(
        "{}/{}.collab.json",
        get_user_docs_path(&key.owner),
        key.document_id
    )
}

/// `true` only for a genuine "no such object" answer. Anything else (auth,
/// network, server error) must stay an error: treating a transient outage as
/// "empty state" would erase a document's model on the next save.
fn is_missing_object(error: &str) -> bool {
    let lowered = error.to_ascii_lowercase();
    lowered.contains("not found")
        || lowered.contains("no such key")
        || lowered.contains("nosuchkey")
        || lowered.contains("404")
}

/// Sidecar store over the bot's Drive bucket.
#[derive(Debug)]
pub struct DriveCollabStateStore {
    drive: Arc<dyn DriveRepository>,
    bucket: String,
    branch_id: String,
    /// GHSA-7g4m-qrx4-c49j — the sidecar is a Drive object, so a rewrite has to
    /// revoke its public links first. The pool is the one the Docs handlers use.
    pool: Arc<DbPool>,
}

impl DriveCollabStateStore {
    /// Builds the production store from the Docs state: bucket = branch scope.
    #[must_use]
    pub fn from_state(state: &DocState) -> Self {
        Self {
            drive: Arc::clone(&state.drive),
            bucket: state.bucket_name.clone(),
            branch_id: DocState::tenant_uuid(&state.bucket_name).to_string(),
            pool: Arc::clone(&state.pool),
        }
    }
}

impl CollabStateStore for DriveCollabStateStore {
    fn read(&self, key: &CollabKey) -> BoxFutureRead {
        if key.branch_id != self.branch_id {
            return Box::pin(async { Err("collab key belongs to another branch".to_string()) });
        }
        let drive = Arc::clone(&self.drive);
        let bucket = self.bucket.clone();
        let path = record_path(key);
        Box::pin(async move {
            match drive.get_object(&bucket, &path).await {
                Ok(bytes) => Ok(Some(bytes)),
                Err(error) => {
                    if is_missing_object(&error) {
                        Ok(None)
                    } else {
                        Err(format!("read {path}: {error}"))
                    }
                }
            }
        })
    }

    fn write(&self, key: &CollabKey, bytes: Vec<u8>) -> BoxFutureWrite {
        if key.branch_id != self.branch_id {
            return Box::pin(async { Err("collab key belongs to another branch".to_string()) });
        }
        let drive = Arc::clone(&self.drive);
        let bucket = self.bucket.clone();
        let pool = Arc::clone(&self.pool);
        let path = record_path(key);
        Box::pin(async move {
            // GHSA-7g4m-qrx4-c49j — this rewrite replaces the bytes a public
            // link would resolve, so the link must go first. Fail closed: a
            // failed revocation means nothing is written.
            botdrive::drive_handlers::revoke_links_for_pool(&pool, &bucket, &path)
                .map_err(|e| format!("revoke public links: {e}"))?;
            drive
                .put_object(&bucket, &path, bytes, Some("application/json"))
                .await
                .map_err(|error| format!("write {path}: {error}"))
        })
    }
}

/// In-process store for tests. The map key is the full
/// `(branch, owner, document)` triple, precisely so a test can prove two
/// branches do not collide even when the document id is identical.
#[derive(Debug, Default)]
pub struct MemoryCollabStateStore {
    objects: Mutex<std::collections::BTreeMap<String, Vec<u8>>>,
}

impl MemoryCollabStateStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of stored records (used by tests to prove nothing was written).
    #[must_use]
    pub fn len(&self) -> usize {
        match self.objects.lock() {
            Ok(map) => map.len(),
            Err(poisoned) => poisoned.into_inner().len(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl CollabStateStore for MemoryCollabStateStore {
    fn read(&self, key: &CollabKey) -> BoxFutureRead {
        let storage_key = key.storage_key();
        let map = match self.objects.lock() {
            Ok(map) => map,
            Err(poisoned) => poisoned.into_inner(),
        };
        let bytes = map.get(&storage_key).cloned();
        Box::pin(async move { Ok(bytes) })
    }

    fn write(&self, key: &CollabKey, bytes: Vec<u8>) -> BoxFutureWrite {
        let storage_key = key.storage_key();
        let mut map = match self.objects.lock() {
            Ok(map) => map,
            Err(poisoned) => poisoned.into_inner(),
        };
        map.insert(storage_key, bytes);
        Box::pin(async { Ok(()) })
    }
}

/// Convenience for the pure helpers: reads and decodes, or starts a fresh
/// record when the document has no state yet.
pub async fn read_record(
    store: &dyn CollabStateStore,
    key: &CollabKey,
) -> Result<CollabRecord, super::model::CollabError> {
    match store.read(key).await.map_err(super::model::CollabError::Store)? {
        Some(bytes) => CollabRecord::decode(&bytes, key),
        None => Ok(CollabRecord::new(key)),
    }
}
