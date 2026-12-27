//! #4685 D07 — handler-level parity for the normal Docs save, autosave and
//! Drive source refusal contracts. No database or network is needed: version
//! and source conflicts are refused before any public-link revocation writes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use botcore::shared::analytics::MetricsCollector;
use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveListResult,
    DriveObjectMetadata,
};

use super::{handle_autosave, handle_docs_save};
use crate::auth::DocUser;
use crate::state::DocState;
use crate::storage_core::get_user_docs_path;
use crate::storage_save_back::SourceBinding;
use crate::types_core::{DocsSaveRequest, DriveSource};

const BUCKET: &str = "tenant-a";
const ALICE: &str = "alice";
const DOC: &str = "d07-save";
const SOURCE_KEY: &str = "users/alice/.gbdrive/report.docx";

#[derive(Debug, Default)]
struct MemoryDrive {
    objects: Mutex<HashMap<(String, String), Vec<u8>>>,
}

impl MemoryDrive {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<(String, String), Vec<u8>>> {
        self.objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn seed(&self, key: &str, bytes: &[u8]) {
        self.map()
            .insert((BUCKET.to_string(), key.to_string()), bytes.to_vec());
    }

    fn read(&self, bucket: &str, key: &str) -> Option<Vec<u8>> {
        self.map()
            .get(&(bucket.to_string(), key.to_string()))
            .cloned()
    }

    fn snapshot(&self) -> HashMap<(String, String), Vec<u8>> {
        self.map().clone()
    }
}

fn object_etag(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("\"{hash:016x}\"")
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

    fn get_object_metadata(
        &self,
        bucket: &str,
        key: &str,
    ) -> BoxFutureOptionDriveMeta {
        let found = self.read(bucket, key).map(|bytes| DriveObjectMetadata {
            size: bytes.len() as u64,
            content_type: Some("application/octet-stream".to_string()),
            last_modified: None,
            etag: Some(object_etag(&bytes)),
        });
        Box::pin(async move { Ok(found) })
    }

    fn create_bucket_if_not_exists(&self, _bucket: &str) -> BoxFutureUnit {
        Box::pin(async { Ok(()) })
    }

    fn delete_objects(&self, bucket: &str, keys: Vec<String>) -> BoxFutureUnit {
        let mut objects = self.map();
        for key in keys {
            objects.remove(&(bucket.to_string(), key));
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

fn state(drive: Arc<MemoryDrive>) -> Arc<DocState> {
    let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
        "postgres://unused:unused@127.0.0.1:1/unused",
    );
    let pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .connection_timeout(std::time::Duration::from_millis(50))
        .build_unchecked(manager);
    let mut state = DocState::with_in_memory_kb_index(
        Arc::new(pool),
        drive,
        BUCKET.to_string(),
        Arc::new(MetricsCollector::default()),
    );
    state.skip_public_link_revocation = true;
    Arc::new(state)
}

fn user() -> DocUser {
    DocUser::test_user(ALICE)
}

fn seed_doc(drive: &MemoryDrive, body: &str, version: u64) {
    let base = get_user_docs_path(ALICE);
    drive.seed(&format!("{base}/{DOC}.html"), body.as_bytes());
    let meta = serde_json::json!({
        "id": DOC,
        "title": "Report",
        "version": version,
        "created_at": "2026-01-01T00:00:00Z"
    });
    drive.seed(
        &format!("{base}/{DOC}.meta.json"),
        meta.to_string().as_bytes(),
    );
}

fn save_request(content: &str, expected_version: Option<u64>) -> DocsSaveRequest {
    DocsSaveRequest {
        id: Some(DOC.to_string()),
        title: "Report".to_string(),
        content: content.to_string(),
        block_patch: None,
        mode: None,
        expected_version,
        drive_source: None,
        overwrite: false,
        classification: None,
        allow_regenerate: false,
    }
}

fn sample_docx(text: &str) -> Result<Vec<u8>, String> {
    use docx_rs::{Docx, Paragraph, Run};
    let mut buffer = std::io::Cursor::new(Vec::new());
    Docx::new()
        .add_paragraph(Paragraph::new().add_run(Run::new().add_text(text)))
        .build()
        .pack(&mut buffer)
        .map_err(|error| format!("pack the D07 source fixture: {error}"))?;
    Ok(buffer.into_inner())
}

fn seeded_source_drive(source: &[u8]) -> Arc<MemoryDrive> {
    let drive = Arc::new(MemoryDrive::default());
    seed_doc(&drive, "<p>server body</p>", 1);
    drive.seed(SOURCE_KEY, source);
    let binding = serde_json::json!({
        "bucket": BUCKET,
        "key": SOURCE_KEY,
        "version": object_etag(source),
        "size": source.len() as u64
    });
    drive.seed(
        &SourceBinding::sidecar_key(ALICE, DOC),
        binding.to_string().as_bytes(),
    );
    drive
}

#[tokio::test]
async fn normal_save_and_autosave_report_the_same_docs_revision_conflict() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    seed_doc(&drive, "<p>server body</p>", 2);
    let state = state(Arc::clone(&drive));
    let before = drive.snapshot();

    let (save_status, Json(save_body)) = handle_docs_save(
        State(Arc::clone(&state)),
        user(),
        Json(save_request("<p>stale local edit</p>", Some(1))),
    )
    .await
    .expect_err("normal save must refuse a stale revision");
    let (auto_status, Json(auto_body)) = handle_autosave(
        State(Arc::clone(&state)),
        user(),
        Json(save_request("<p>stale local edit</p>", Some(1))),
    )
    .await
    .expect_err("autosave must refuse a stale revision");

    assert_eq!(save_status, StatusCode::CONFLICT);
    assert_eq!(auto_status, StatusCode::CONFLICT);
    assert_eq!(save_body["code"], "doc_save_version_conflict");
    assert_eq!(auto_body["code"], "doc_save_version_conflict");
    assert_eq!(save_body, auto_body, "normal save and autosave share the refusal contract");
    assert_eq!(save_body["expected_version"].as_u64(), Some(1));
    assert_eq!(save_body["current_version"].as_u64(), Some(2));
    assert_eq!(save_body["current_content"], "<p>server body</p>");
    assert_eq!(drive.snapshot(), before, "a stale refusal must write nothing");
    Ok(())
}

#[tokio::test]
async fn normal_save_and_autosave_report_the_same_drive_source_conflict() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    seed_doc(&drive, "<p>server body</p>", 1);
    let source = b"stale-source-placeholder";
    drive.seed(SOURCE_KEY, source);
    let current_version = object_etag(source);
    let stale_version = "\"stale-etag\"".to_string();
    let binding = serde_json::json!({
        "bucket": BUCKET,
        "key": SOURCE_KEY,
        "version": stale_version,
        "size": source.len() as u64
    });
    drive.seed(
        &SourceBinding::sidecar_key(ALICE, DOC),
        binding.to_string().as_bytes(),
    );
    let state = state(Arc::clone(&drive));
    let before = drive.snapshot();

    let mut request = save_request("<p>stale source edit</p>", Some(1));
    request.drive_source = Some(DriveSource {
        bucket: BUCKET.to_string(),
        path: SOURCE_KEY.to_string(),
    });

    let (save_status, Json(save_body)) = handle_docs_save(
        State(Arc::clone(&state)),
        user(),
        Json(request),
    )
    .await
    .expect_err("normal save must refuse a changed Drive source");
    let mut auto_request = save_request("<p>stale source edit</p>", Some(1));
    auto_request.drive_source = Some(DriveSource {
        bucket: BUCKET.to_string(),
        path: SOURCE_KEY.to_string(),
    });
    let (auto_status, Json(auto_body)) = handle_autosave(
        State(Arc::clone(&state)),
        user(),
        Json(auto_request),
    )
    .await
    .expect_err("autosave must refuse a changed Drive source");

    assert_eq!(save_status, StatusCode::CONFLICT);
    assert_eq!(auto_status, StatusCode::CONFLICT);
    assert_eq!(save_body["code"], "doc_save_conflict");
    assert_eq!(auto_body["code"], "doc_save_conflict");
    assert_eq!(save_body, auto_body, "normal save and autosave share the source refusal");
    assert_eq!(save_body["expected_version"].as_str(), Some(stale_version.as_str()));
    assert_eq!(save_body["current_version"].as_str(), Some(current_version.as_str()));
    assert_eq!(drive.snapshot(), before, "a source conflict must write nothing");
    Ok(())
}

#[tokio::test]
async fn normal_save_and_autosave_report_the_same_docx_fidelity_refusal() -> Result<(), String> {
    let source = sample_docx("Only paragraph")?;
    let edit = "<p>First</p><p>Second</p>";
    let request = || {
        let mut req = save_request(edit, Some(1));
        req.drive_source = Some(DriveSource {
            bucket: BUCKET.to_string(),
            path: SOURCE_KEY.to_string(),
        });
        req
    };

    let save_drive = seeded_source_drive(&source);
    let save_state = state(Arc::clone(&save_drive));
    let Json(save_response) = handle_docs_save(
        State(Arc::clone(&save_state)),
        user(),
        Json(request()),
    )
    .await
    .map_err(|(status, Json(body))| format!("normal save refused: {status}: {body}"))?;
    let save_body = serde_json::to_value(&save_response).map_err(|error| error.to_string())?;
    let auto_drive = seeded_source_drive(&source);
    let auto_state = state(Arc::clone(&auto_drive));
    let Json(auto_response) = handle_autosave(
        State(Arc::clone(&auto_state)),
        user(),
        Json(request()),
    )
    .await
    .map_err(|(status, Json(body))| format!("autosave refused: {status}: {body}"))?;
    let auto_body = serde_json::to_value(&auto_response).map_err(|error| error.to_string())?;

    assert_eq!(save_body["success"].as_bool(), Some(true));
    assert_eq!(
        save_body, auto_body,
        "normal save and autosave share the fidelity refusal contract"
    );
    assert_eq!(save_body["fidelity"].as_str(), Some("model_only"));
    assert_eq!(
        save_body["fidelity_reason"].as_str(),
        Some("doc_save_fidelity_refused")
    );
    assert_eq!(save_body["target"]["in_place"].as_bool(), Some(false));
    assert_eq!(save_body["untouched_source"]["path"].as_str(), Some(SOURCE_KEY));
    assert_eq!(
        save_body["untouched_source"]["in_place"].as_bool(),
        Some(false)
    );
    assert_eq!(
        save_body["docx_patch"]["warnings"][0]["code"].as_str(),
        Some("paragraph_count_drift")
    );
    let docs_path = format!("{}/{DOC}.html", get_user_docs_path(ALICE));
    for (drive, label) in [(&save_drive, "save"), (&auto_drive, "autosave")] {
        assert_eq!(
            drive.read(BUCKET, SOURCE_KEY),
            Some(source.clone()),
            "{label} must leave the opened DOCX byte-identical"
        );
        assert_eq!(
            drive.read(BUCKET, &docs_path).as_deref(),
            Some(edit.as_bytes()),
            "{label} must keep the editable edit in the Docs copy"
        );
    }
    Ok(())
}
