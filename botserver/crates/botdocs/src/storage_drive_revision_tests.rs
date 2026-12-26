//! #3716 — the durable Docs revision across a reconnect and a restart.
//!
//! The save path is exercised against an in-memory bucket: a body and sidecar
//! written by one `DocState` are read back by a second one (the same bytes a
//! new replica or a restarted process would see). The link-revoke seam is a
//! no-op here because this test owns the revision contract, not sharing.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use botcore::shared::analytics::MetricsCollector;
use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveListResult,
};

use super::{
    DocsSaveError, DocState, DocxPackage, DocxRegenerate, DriveSaveReport, get_user_docs_path,
    load_document_from_drive, save_document_with_extras,
};

const BUCKET: &str = "alice.gbai";
const USER: &str = "alice";
const DOC: &str = "quarterly";

#[derive(Debug, Default)]
struct MemoryDrive {
    objects: Mutex<HashMap<(String, String), Vec<u8>>>,
}

impl MemoryDrive {
    fn new() -> Self {
        Self::default()
    }

    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<(String, String), Vec<u8>>> {
        self.objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn seed(&self, key: &str, bytes: &[u8]) {
        let _ = self
            .map()
            .insert((BUCKET.to_string(), key.to_string()), bytes.to_vec());
    }

    fn read(&self, bucket: &str, key: &str) -> Option<Vec<u8>> {
        self.map()
            .get(&(bucket.to_string(), key.to_string()))
            .cloned()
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
        let _ = self
            .map()
            .insert((bucket.to_string(), key.to_string()), data);
        Box::pin(async { Ok(()) })
    }

    fn get_object(&self, bucket: &str, key: &str) -> BoxFutureVecU8 {
        let found = self.read(bucket, key);
        let missing = format!("missing object: {bucket}/{key}");
        Box::pin(async move { found.ok_or(missing) })
    }

    fn delete_object(&self, bucket: &str, key: &str) -> BoxFutureUnit {
        let _ = self
            .map()
            .remove(&(bucket.to_string(), key.to_string()));
        Box::pin(async { Ok(()) })
    }

    fn copy_object(&self, bucket: &str, from_key: &str, to_key: &str) -> BoxFutureUnit {
        let Some(bytes) = self.read(bucket, from_key) else {
            return Box::pin(async { Err::<(), String>("missing source object".to_string()) });
        };
        let _ = self
            .map()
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
            let _ = objects.remove(&(bucket.to_string(), key));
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

    fn download_file(&self, _bucket: &str, _key: &str, _file_path: &str) -> BoxFutureUnit {
        Box::pin(async { Ok(()) })
    }
}

fn state(drive: Arc<MemoryDrive>) -> Arc<DocState> {
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
        "postgres://unused:unused@127.0.0.1:1/unused",
    );
    let pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build_unchecked(manager);
    let mut state = DocState::with_in_memory_kb_index(
        Arc::new(pool),
        drive,
        BUCKET.to_string(),
        Arc::new(MetricsCollector::default()),
    );
    // The in-memory Drive has no live public links or PostgreSQL service.
    state.skip_public_link_revocation = true;
    Arc::new(state)
}

fn no_revoke(_state: &DocState, _key: &str) -> Result<(), String> {
    Ok(())
}

async fn save(
    state: &DocState,
    expected_version: Option<u64>,
    content: &str,
) -> Result<DriveSaveReport, DocsSaveError> {
    save_as(state, DOC, expected_version, content).await
}

async fn save_as(
    state: &DocState,
    id: &str,
    expected_version: Option<u64>,
    content: &str,
) -> Result<DriveSaveReport, DocsSaveError> {
    save_document_with_extras(
        state,
        USER,
        id,
        "Quarterly report",
        content,
        None,
        DocxRegenerate::Refuse,
        expected_version,
        no_revoke,
    )
    .await
}

fn saved(report: Result<DriveSaveReport, DocsSaveError>) -> DriveSaveReport {
    match report {
        Ok(report) => report,
        Err(error) => panic!("the save must succeed: {error:?}"),
    }
}

fn body_path() -> String {
    format!("{}/{}.html", get_user_docs_path(USER), DOC)
}

#[tokio::test]
async fn a_reconnecting_editor_with_a_stale_revision_is_refused_then_retries() {
    let drive = Arc::new(MemoryDrive::new());
    let first_replica = state(Arc::clone(&drive));

    let first = saved(save(&first_replica, None, "<p>first</p>").await);
    assert_eq!((first.previous_version, first.version), (0, 1));

    // The second replica loaded revision 1 before the first replica saved.
    let reconnecting = state(Arc::clone(&drive));
    let loaded = load_document_from_drive(&reconnecting, USER, DOC)
        .await
        .ok()
        .flatten()
        .expect("the stored document must load");
    assert_eq!(loaded.version, 1);

    let second = saved(save(&first_replica, Some(1), "<p>second</p>").await);
    assert_eq!((second.previous_version, second.version), (1, 2));

    // A queued edit from the reconnecting editor carries its old base
    // revision. It is refused, names the revision and body it would replace,
    // and writes nothing.
    match save(&reconnecting, Some(loaded.version), "<p>offline</p>").await {
        Err(DocsSaveError::VersionConflict(conflict)) => {
            assert_eq!(conflict.expected_version, 1);
            assert_eq!(conflict.current_version, 2);
            assert_eq!(conflict.current_content.as_deref(), Some("<p>second</p>"));
        }
        Ok(report) => panic!("a stale reconnect must be refused, got {:?}", report.version),
        Err(error) => panic!("expected a version conflict, got {error:?}"),
    }

    let unchanged = load_document_from_drive(&reconnecting, USER, DOC)
        .await
        .ok()
        .flatten()
        .expect("the refused save must leave the document in place");
    assert_eq!(unchanged.version, 2);
    assert_eq!(unchanged.content, "<p>second</p>");

    // Retrying from the revision the refusal returned converges.
    let retried = saved(save(&reconnecting, Some(2), "<p>merged</p>").await);
    assert_eq!((retried.previous_version, retried.version), (2, 3));
}

#[tokio::test]
async fn a_restart_reloads_the_last_revision_from_storage() {
    let drive = Arc::new(MemoryDrive::new());
    {
        let before_restart = state(Arc::clone(&drive));
        saved(save(&before_restart, None, "<p>first</p>").await);
        saved(save(&before_restart, Some(1), "<p>second</p>").await);
    }

    // A fresh state has empty process-local save locks: only the bucket can
    // carry the revision forward.
    let after_restart = state(Arc::clone(&drive));
    let reloaded = load_document_from_drive(&after_restart, USER, DOC)
        .await
        .ok()
        .flatten()
        .expect("the restarted server must reload the body and sidecar");
    assert_eq!(reloaded.version, 2);
    assert_eq!(reloaded.content, "<p>second</p>");

    let next = saved(save(&after_restart, Some(reloaded.version), "<p>third</p>").await);
    assert_eq!((next.previous_version, next.version), (2, 3));
}

#[tokio::test]
async fn a_new_document_saves_a_docx_package_by_default() {
    // The process-wide source cache survives individual in-memory Drive instances.
    let id = "fresh-package-revision-test";
    let drive = Arc::new(MemoryDrive::new());
    let state = state(Arc::clone(&drive));
    let report = saved(save_as(&state, id, None, "<p>Fresh document</p>").await);
    let docx_path = format!("{}/{}.docx", get_user_docs_path(USER), id);
    let fingerprint_path = format!("{}/{}.docx.source.json", get_user_docs_path(USER), id);

    let package = drive
        .read(BUCKET, &docx_path)
        .expect("a new Docs save must persist a DOCX package by default");
    assert!(package.starts_with(b"PK\x03\x04"), "the package is a real ZIP");
    assert!(
        drive.read(BUCKET, &fingerprint_path).is_some(),
        "the package fingerprint is persisted beside it"
    );
    let html = crate::storage_docx::convert_docx_to_html(&package)
        .expect("the default DOCX package reopens");
    assert!(html.contains("Fresh document"), "{html}");
    match report.docx.as_ref() {
        Some(DocxPackage::Regenerated {
            key,
            source_key: None,
            reason: None,
            ..
        }) => assert_eq!(key, &docx_path),
        other => panic!("expected the default package creation, got {other:?}"),
    }

    let mut response = crate::types_core::DocsSaveResponse {
        id: id.to_string(),
        success: true,
        ..Default::default()
    };
    crate::storage_save_back::describe_namespace_target(&mut response, BUCKET, &report);
    crate::storage_save_back::apply_package_refusal(&mut response, BUCKET, &report);
    assert_eq!(response.fidelity.as_deref(), Some("regenerated"));
    let target = response.target.as_ref().expect("the DOCX target is named");
    assert_eq!(target.path, docx_path);
    assert!(target.in_place);
    assert!(response.untouched_source.is_none());

    let edited = saved(save_as(&state, id, Some(report.version), "<p>Fresh document EDITED</p>").await);
    match edited.docx.as_ref() {
        Some(DocxPackage::Preserved(_)) => {}
        other => panic!("the next edit must patch the default package, got {other:?}"),
    }
    let edited_html = crate::storage_docx::convert_docx_to_html(
        &drive.read(BUCKET, &docx_path).expect("the edited package exists"),
    )
    .expect("the edited package reopens");
    assert!(edited_html.contains("Fresh document EDITED"), "{edited_html}");
}

#[tokio::test]
async fn a_body_without_a_sidecar_keeps_the_revision_load_reports() {
    let drive = Arc::new(MemoryDrive::new());
    drive.seed(&body_path(), b"<p>legacy body</p>");

    let state = state(Arc::clone(&drive));
    let loaded = load_document_from_drive(&state, USER, DOC)
        .await
        .ok()
        .flatten()
        .expect("a body without a sidecar is still a document");
    assert_eq!(loaded.version, 1);

    let migrated = saved(save(&state, Some(loaded.version), "<p>saved</p>").await);
    assert_eq!((migrated.previous_version, migrated.version), (1, 2));
    assert!(migrated.overwrote);
}
