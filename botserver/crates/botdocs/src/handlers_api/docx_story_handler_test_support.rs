//! Shared in-memory Drive + DocState harness for the story-patch handler tests
//! (#4681/#4792).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use botcore::shared::analytics::MetricsCollector;
use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveListResult,
};

use super::DocxStoryPatchRequest;
use crate::auth::DocUser;
use crate::state::DocState;
use crate::storage_docx_source::DocxSourceStore;
use crate::storage_docx_story::{doc_path, fingerprint_path, meta_path, package_path};

pub(crate) const BUCKET: &str = "tenant-a";
pub(crate) const ALICE: &str = "alice";
pub(crate) const DOC: &str = "story-doc";

#[derive(Debug, Default)]
pub(crate) struct MemoryDrive {
    objects: Mutex<HashMap<(String, String), Vec<u8>>>,
}

impl MemoryDrive {
    pub(crate) fn map(&self) -> std::sync::MutexGuard<'_, HashMap<(String, String), Vec<u8>>> {
        self.objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn seed(&self, key: &str, bytes: &[u8]) {
        self.map()
            .insert((BUCKET.to_string(), key.to_string()), bytes.to_vec());
    }

    pub(crate) fn read(&self, bucket: &str, key: &str) -> Option<Vec<u8>> {
        self.map()
            .get(&(bucket.to_string(), key.to_string()))
            .cloned()
    }

    pub(crate) fn snapshot(&self) -> HashMap<(String, String), Vec<u8>> {
        self.map().clone()
    }
}

impl botlib::traits::DriveRepository for MemoryDrive {
    fn put_object(
        &self,
        bucket: &str,
        key: &str,
        data: Vec<u8>,
        _content_type: Option<&str>,
    ) -> BoxFutureUnit {
        self.map()
            .insert((bucket.to_string(), key.to_string()), data);
        Box::pin(async { Ok(()) })
    }

    fn get_object(&self, bucket: &str, key: &str) -> BoxFutureVecU8 {
        let found = self.read(bucket, key);
        let missing = format!("missing object: {bucket}/{key}");
        Box::pin(async move { found.ok_or(missing) })
    }

    fn delete_object(&self, bucket: &str, key: &str) -> BoxFutureUnit {
        self.map().remove(&(bucket.to_string(), key.to_string()));
        Box::pin(async { Ok(()) })
    }

    fn copy_object(&self, bucket: &str, from_key: &str, to_key: &str) -> BoxFutureUnit {
        let Some(bytes) = self.read(bucket, from_key) else {
            return Box::pin(async { Err::<(), String>("missing source object".to_string()) });
        };
        self.map()
            .insert((bucket.to_string(), to_key.to_string()), bytes);
        Box::pin(async { Ok(()) })
    }

    fn list_objects(&self, bucket: &str, prefix: Option<&str>) -> BoxFutureVecString {
        let prefix = prefix.unwrap_or("").to_string();
        let keys = self
            .map()
            .keys()
            .filter(|(object_bucket, key)| object_bucket == bucket && key.starts_with(&prefix))
            .map(|(_, key)| key.clone())
            .collect();
        Box::pin(async move { Ok(keys) })
    }

    fn list_objects_with_metadata(
        &self,
        _bucket: &str,
        _prefix: Option<&str>,
    ) -> BoxFutureVecDriveObject {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn list_common_prefixes(&self, _bucket: &str, _delimiter: &str) -> BoxFutureVecString {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn list_all_buckets(&self) -> BoxFutureVecString {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn object_exists(&self, bucket: &str, key: &str) -> BoxFutureBool {
        let exists = self.read(bucket, key).is_some();
        Box::pin(async move { Ok(exists) })
    }

    fn get_object_metadata(&self, _bucket: &str, _key: &str) -> BoxFutureOptionDriveMeta {
        Box::pin(async { Ok(None) })
    }

    fn create_bucket_if_not_exists(&self, _bucket: &str) -> BoxFutureUnit {
        Box::pin(async { Ok(()) })
    }

    fn delete_objects(&self, bucket: &str, keys: Vec<String>) -> BoxFutureUnit {
        let mut objects = self.map();
        for key in keys {
            objects.remove(&(bucket.to_string(), key.to_string()));
        }
        Box::pin(async { Ok(()) })
    }

    fn head_bucket(&self, _bucket: &str) -> BoxFutureBool {
        Box::pin(async { Ok(false) })
    }

    fn list_objects_v2(
        &self,
        _bucket: &str,
        _prefix: &str,
        _delimiter: Option<&str>,
    ) -> BoxFutureDriveList {
        Box::pin(async {
            Ok(DriveListResult {
                objects: Vec::new(),
                common_prefixes: Vec::new(),
            })
        })
    }

    fn upload_file(
        &self,
        _bucket: &str,
        _key: &str,
        _file_path: &str,
        _content_type: Option<&str>,
    ) -> BoxFutureUnit {
        Box::pin(async { Ok(()) })
    }

    fn download_file(
        &self,
        _bucket: &str,
        _key: &str,
        _file_path: &str,
    ) -> BoxFutureUnit {
        Box::pin(async { Ok(()) })
    }
}

fn base_state(drive: Arc<MemoryDrive>) -> DocState {
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
        "postgres://unused:unused@127.0.0.1:1/unused",
    );
    let pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .connection_timeout(std::time::Duration::from_millis(50))
        .build_unchecked(manager);
    DocState::with_in_memory_kb_index(
        Arc::new(pool),
        drive,
        BUCKET.to_string(),
        Arc::new(MetricsCollector::default()),
    )
}

pub(crate) fn state(drive: Arc<MemoryDrive>) -> Arc<DocState> {
    Arc::new(base_state(drive))
}

pub(crate) fn state_with_story_store(drive: Arc<MemoryDrive>) -> Arc<DocState> {
    let store: Arc<dyn DocxSourceStore> = Arc::new(DriveSourceStore(Arc::clone(&drive)));
    Arc::new(base_state(drive).with_story_store(store))
}

pub(crate) fn opted_in_release_rollout(
    tenant: &str,
) -> botsecurity_core::office_release_rollout::ResolvedRolloutPolicy {
    botsecurity_core::office_release_rollout::ResolvedRolloutPolicy::from_pairs(vec![
        ("GB_OFFICE_RELEASE_DOCS_SAVE".to_string(), "true".to_string()),
        (
            "GB_OFFICE_RELEASE_DOCS_SAVE_TEST_TENANTS".to_string(),
            "1".to_string(),
        ),
        ("GB_OFFICE_RELEASE_OPT_IN_TENANTS".to_string(), tenant.to_string()),
    ])
}

pub(crate) fn state_with_story_store_and_rollout(
    drive: Arc<MemoryDrive>,
    rollout: botsecurity_core::office_release_rollout::ResolvedRolloutPolicy,
) -> Arc<DocState> {
    let store: Arc<dyn DocxSourceStore> = Arc::new(DriveSourceStore(Arc::clone(&drive)));
    let mut state = base_state(drive).with_story_store(store);
    state.release_rollout_override = Some(rollout);
    Arc::new(state)
}

/// In-memory router state for the rollback proof: also skips the DB-only
/// public-link revocation hook so a legacy save can succeed without PostgreSQL.
pub(crate) fn state_with_story_store_and_rollout_for_router_proof(
    drive: Arc<MemoryDrive>,
    rollout: botsecurity_core::office_release_rollout::ResolvedRolloutPolicy,
) -> Arc<DocState> {
    let store: Arc<dyn DocxSourceStore> = Arc::new(DriveSourceStore(Arc::clone(&drive)));
    let mut state = base_state(drive).with_story_store(store);
    state.skip_public_link_revocation = true;
    state.release_rollout_override = Some(rollout);
    Arc::new(state)
}

pub(crate) fn user(id: &str) -> DocUser {
    DocUser::test_user(id)
}

pub(crate) fn request(doc_id: &str, part: &str, para_id: &str, text: &str) -> DocxStoryPatchRequest {
    DocxStoryPatchRequest {
        id: doc_id.to_string(),
        part: part.to_string(),
        para_id: para_id.to_string(),
        text: text.to_string(),
        expected_version: None,
    }
}

pub(crate) fn seed_document(drive: &MemoryDrive, doc_id: &str, package: Option<&[u8]>) {
    drive.seed(
        &doc_path(ALICE, doc_id),
        b"<p>Repeated </p><p>Second</p>",
    );
    if let Some(package) = package {
        drive.seed(&package_path(ALICE, doc_id), package);
    }
}

/// In-memory `DocxSourceStore` over the same Drive bucket, so the handler core
/// can run the real storage service without a database-backed link revocation.
#[derive(Debug)]
pub(crate) struct DriveSourceStore(pub(crate) Arc<MemoryDrive>);

impl DocxSourceStore for DriveSourceStore {
    fn read(&self, key: &str) -> BoxFutureVecU8 {
        let found = self.0.read(BUCKET, key);
        let missing = format!("missing object: {BUCKET}/{key}");
        Box::pin(async move { found.ok_or(missing) })
    }

    fn write(&self, key: &str, bytes: Vec<u8>, _content_type: &str) -> BoxFutureUnit {
        self.0.seed(key, &bytes);
        Box::pin(async { Ok(()) })
    }
}

pub(crate) fn seed_story_document(
    drive: &MemoryDrive,
    doc_id: &str,
    package: &[u8],
    content: &str,
    version: u64,
) {
    seed_document(drive, doc_id, Some(package));
    let meta = serde_json::json!({
        "id": doc_id,
        "title": "Story Report",
        "version": version,
        "created_at": "2026-01-01T00:00:00Z",
        "classification": { "level": "internal", "label": "Internal" },
        "collaborators": ["bob"]
    });
    drive.seed(&meta_path(ALICE, doc_id), meta.to_string().as_bytes());
    let fingerprint = serde_json::json!({
        "content_hash": crate::storage_docx_source::content_fingerprint(content),
        "docx_source": true,
    });
    drive.seed(
        &fingerprint_path(ALICE, doc_id),
        fingerprint.to_string().as_bytes(),
    );
}
