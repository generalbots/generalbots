//! #4255 — the whole Docs save path on a cold DOCX source read failure:
//! the Docs copy holds the edit (recoverable work), the stored package and its
//! fingerprint stay byte-identical with zero writes, the report says
//! `NotWritten`, and a version conflict leaves source and local data intact.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use botcore::shared::analytics::MetricsCollector;
use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveListResult,
};

use super::{
    DocsSaveError, DocState, DocxPackage, DocxRegenerate, get_user_docs_path, save_document_with_extras,
};
use crate::storage_docx_source::DocxFidelity;

const BUCKET: &str = "alice.gbai";
const USER: &str = "alice";
const DOC: &str = "quarterly";

#[derive(Debug, Default)]
pub(super) struct FaultDrive {
    objects: Mutex<HashMap<(String, String), Vec<u8>>>,
    read_faults: Mutex<HashMap<String, String>>,
    writes: Mutex<Vec<String>>,
}

impl FaultDrive {
    pub(super) fn new() -> Self {
        Self::default()
    }

    fn seed(&self, key: &str, bytes: &[u8]) {
        if let Ok(mut objects) = self.objects.lock() {
            objects.insert((BUCKET.to_string(), key.to_string()), bytes.to_vec());
        }
    }

    fn read(&self, bucket: &str, key: &str) -> Option<Vec<u8>> {
        self.objects
            .lock()
            .ok()
            .and_then(|objects| objects.get(&(bucket.to_string(), key.to_string())).cloned())
    }

    pub(super) fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        self.read(BUCKET, key)
    }

    fn fail_read(&self, key: &str, error: &str) {
        if let Ok(mut faults) = self.read_faults.lock() {
            faults.insert(key.to_string(), error.to_string());
        }
    }

    fn clear_read(&self, key: &str) {
        if let Ok(mut faults) = self.read_faults.lock() {
            faults.remove(key);
        }
    }

    pub(super) fn clear_writes(&self) {
        if let Ok(mut writes) = self.writes.lock() {
            writes.clear();
        }
    }

    pub(super) fn write_log(&self) -> Vec<String> {
        self.writes.lock().map(|writes| writes.clone()).unwrap_or_default()
    }
}

impl botlib::traits::DriveRepository for FaultDrive {
    fn put_object(
        &self,
        bucket: &str,
        key: &str,
        data: Vec<u8>,
        _content_type: Option<&str>,
    ) -> BoxFutureUnit {
        if let Ok(mut writes) = self.writes.lock() {
            writes.push(key.to_string());
        }
        if let Ok(mut objects) = self.objects.lock() {
            objects.insert((bucket.to_string(), key.to_string()), data);
        }
        Box::pin(async { Ok(()) })
    }

    fn get_object(&self, bucket: &str, key: &str) -> BoxFutureVecU8 {
        let fault = self
            .read_faults
            .lock()
            .ok()
            .and_then(|faults| faults.get(key).cloned());
        if let Some(error) = fault {
            return Box::pin(async move { Err(error) });
        }
        let found = self.read(bucket, key);
        let missing = format!("missing object: {bucket}/{key}");
        Box::pin(async move { found.ok_or(missing) })
    }

    fn delete_object(&self, bucket: &str, key: &str) -> BoxFutureUnit {
        if let Ok(mut objects) = self.objects.lock() {
            objects.remove(&(bucket.to_string(), key.to_string()));
        }
        Box::pin(async { Ok(()) })
    }

    fn copy_object(&self, bucket: &str, from_key: &str, to_key: &str) -> BoxFutureUnit {
        let Some(bytes) = self.read(bucket, from_key) else {
            return Box::pin(async { Err::<(), String>("missing source object".to_string()) });
        };
        let _ = self
            .objects
            .lock()
            .map(|mut objects| objects.insert((bucket.to_string(), to_key.to_string()), bytes));
        Box::pin(async { Ok(()) })
    }

    fn list_objects(&self, bucket: &str, prefix: Option<&str>) -> BoxFutureVecString {
        let prefix = prefix.unwrap_or("").to_string();
        let keys = self
            .objects
            .lock()
            .map(|objects| {
                objects
                    .keys()
                    .filter(|(object_bucket, key)| object_bucket == bucket && key.starts_with(&prefix))
                    .map(|(_, key)| key.clone())
                    .collect()
            })
            .unwrap_or_default();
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
        // Existence probes are not the package read itself: a cold read fault
        // must still see that the package object exists.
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
        if let Ok(mut objects) = self.objects.lock() {
            for key in keys {
                objects.remove(&(bucket.to_string(), key));
            }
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

fn state(drive: Arc<FaultDrive>) -> Arc<DocState> {
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
        "postgres://unused:unused@127.0.0.1:1/unused",
    );
    let pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build_unchecked(manager);
    Arc::new(DocState::with_in_memory_kb_index(
        Arc::new(pool),
        drive,
        BUCKET.to_string(),
        Arc::new(MetricsCollector::default()),
    ))
}

pub(super) fn no_revoke(_state: &DocState, _key: &str) -> Result<(), String> {
    Ok(())
}

pub(super) fn sample_docx(text: &str) -> Vec<u8> {
    use docx_rs::{Docx, Paragraph, Run};
    let docx = Docx::new().add_paragraph(Paragraph::new().add_run(Run::new().add_text(text)));
    let mut buffer = std::io::Cursor::new(Vec::new());
    match docx.build().pack(&mut buffer) {
        Ok(()) => buffer.into_inner(),
        Err(error) => panic!("pack the sample DOCX: {error}"),
    }
}

fn content_fingerprint(content: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in content.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub(super) struct Paths {
    pub(super) body: String,
    meta: String,
    pub(super) package: String,
    pub(super) fingerprint: String,
}

pub(super) fn paths() -> Paths {
    let base = get_user_docs_path(USER);
    Paths {
        body: format!("{base}/{DOC}.html"),
        meta: format!("{base}/{DOC}.meta.json"),
        package: format!("{base}/{DOC}.docx"),
        fingerprint: format!("{base}/{DOC}.docx.source.json"),
    }
}

pub(super) fn seed_imported_document(
    drive: &FaultDrive,
    paths: &Paths,
    title: &str,
    html: &str,
    package: &[u8],
    version: u64,
) {
    drive.seed(&paths.body, html.as_bytes());
    let meta = serde_json::json!({
        "id": DOC,
        "title": title,
        "version": version,
        "docx_origin": "imported"
    });
    drive.seed(&paths.meta, meta.to_string().as_bytes());
    drive.seed(&paths.package, package);
    let fingerprint = serde_json::json!({
        "content_hash": content_fingerprint(html),
        "docx_source": true
    });
    drive.seed(&paths.fingerprint, fingerprint.to_string().as_bytes());
}
#[tokio::test]
async fn a_cold_package_read_failure_saves_the_docs_copy_and_keeps_package_and_fingerprint() {
    let drive = Arc::new(FaultDrive::new());
    let state = state(Arc::clone(&drive));
    let paths = paths();
    let original = sample_docx("Quarterly report");
    let Ok(html) = crate::storage_docx::convert_docx_to_html(&original) else {
        return;
    };
    seed_imported_document(&drive, &paths, "Report", &html, &original, 1);
    let fingerprint_before = drive.bytes(&paths.fingerprint).expect("fingerprint");
    crate::storage_core::remove_from_cache(DOC).await;
    drive.clear_writes();
    drive.fail_read(&paths.package, "connection timed out");

    let edited = html.replace("Quarterly report", "Quarterly report EDITED");
    assert_ne!(edited, html);
    let report = save_document_with_extras(
        &state,
        USER,
        DOC,
        "Report",
        &edited,
        None,
        DocxRegenerate::Allow,
        Some(1),
        no_revoke,
    )
    .await
    .expect("the Docs copy must still be saved");
    assert_eq!((report.previous_version, report.version), (1, 2));
    assert_eq!(
        drive.bytes(&paths.body).as_deref(),
        Some(edited.as_bytes()),
        "the edited Docs copy is the recoverable work"
    );
    let meta: serde_json::Value = serde_json::from_slice(
        &drive.bytes(&paths.meta).expect("meta written"),
    )
    .expect("meta json");
    assert_eq!(meta["version"].as_u64(), Some(2));
    match report.docx.as_ref() {
        Some(DocxPackage::NotWritten { key, code, report: patch }) => {
            assert_eq!(key.as_str(), paths.package.as_str());
            assert_eq!(code.as_str(), "docx_patch_refused");
            assert_eq!(patch.warning_codes(), "docx_source_read_failed");
        }
        other => panic!("expected NotWritten, got {other:?}"),
    }
    assert_eq!(
        drive.bytes(&paths.package),
        Some(original.clone()),
        "the stored package must stay byte-identical"
    );
    assert_eq!(
        drive.bytes(&paths.fingerprint),
        Some(fingerprint_before),
        "the fingerprint must not advance"
    );
    let writes = drive.write_log();
    assert!(
        !writes.iter().any(|key| key == &paths.package || key == &paths.fingerprint),
        "no write may target the package or fingerprint: {writes:?}"
    );
    assert_eq!(
        writes,
        vec![paths.body.clone(), paths.meta.clone()],
        "only the Docs copy and its sidecar are written"
    );

    // The payload gives the local save an honest model_only status and names
    // the untouched package instead of reporting a native package save.
    let mut response = crate::types_core::DocsSaveResponse {
        id: DOC.to_string(),
        success: true,
        ..Default::default()
    };
    crate::storage_save_back::describe_unbound_source(&mut response, BUCKET, &report);
    assert_eq!(response.fidelity.as_deref(), Some("model_only"));
    assert_eq!(response.fidelity_reason.as_deref(), Some("docx_patch_refused"));
    let untouched = response.untouched_source.as_ref().expect("untouched source");
    assert_eq!(untouched.path, paths.package);
    assert!(!untouched.in_place);

    // After the outage clears the verified source still patches the edit, so
    // recovery is possible without a regenerated overwrite.
    drive.clear_read(&paths.package);
    let retried = crate::storage_docx_source::docx_bytes_with_fidelity(
        &state,
        USER,
        DOC,
        "Report",
        &edited,
        DocxRegenerate::Refuse,
    )
    .await
    .expect("the verified source patches after recovery");
    assert_eq!(retried.fidelity, DocxFidelity::Preserved);
    let recovered = crate::storage::convert_docx_to_html(&retried.bytes)
        .expect("the recovered package reopens");
    assert_eq!(
        recovered.matches("EDITED").count(),
        1,
        "the recovered package contains the single retried edit: {recovered}"
    );
}

#[tokio::test]
async fn a_version_conflict_leaves_the_docs_copy_source_package_and_fingerprint_intact() {
    let drive = Arc::new(FaultDrive::new());
    let state = state(Arc::clone(&drive));
    let paths = paths();
    let original = sample_docx("Server copy");
    let Ok(html) = crate::storage_docx::convert_docx_to_html(&original) else {
        return;
    };
    seed_imported_document(&drive, &paths, "Report", &html, &original, 2);
    let body_before = drive.bytes(&paths.body).expect("body");
    let meta_before = drive.bytes(&paths.meta).expect("meta");
    let package_before = drive.bytes(&paths.package).expect("package");
    let fingerprint_before = drive.bytes(&paths.fingerprint).expect("fingerprint");
    crate::storage_core::remove_from_cache(DOC).await;
    drive.clear_writes();

    match save_document_with_extras(
        &state,
        USER,
        DOC,
        "Report",
        "<p>Offline draft</p>",
        None,
        DocxRegenerate::Allow,
        Some(1),
        no_revoke,
    )
    .await
    {
        Err(DocsSaveError::VersionConflict(conflict)) => {
            assert_eq!(conflict.expected_version, 1);
            assert_eq!(conflict.current_version, 2);
            assert_eq!(conflict.current_content.as_deref(), Some(html.as_str()));
        }
        other => panic!("expected a version conflict, got {other:?}"),
    }
    assert!(
        drive.write_log().is_empty(),
        "a version conflict must write nothing: {:?}",
        drive.write_log()
    );
    assert_eq!(drive.bytes(&paths.body), Some(body_before));
    assert_eq!(drive.bytes(&paths.meta), Some(meta_before));
    assert_eq!(drive.bytes(&paths.package), Some(package_before));
    assert_eq!(drive.bytes(&paths.fingerprint), Some(fingerprint_before));
}
