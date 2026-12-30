//! #4684 D06 — handler/router coverage for Docs history restore/undo/redo,
//! revision validation, process-local cold reload, and the no-op save
//! response/revision contract through the HTTP save route.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use axum::Router;
use botcore::shared::analytics::MetricsCollector;
use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveListResult,
    DriveObjectMetadata,
};
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::auth::DocUser;
use crate::state::DocState;
use crate::storage_core::get_user_docs_path;
use crate::storage_docx_source::content_fingerprint;

const BUCKET: &str = "tenant-a";
pub(crate) const ALICE: &str = "alice";

#[derive(Debug, Default)]
pub(crate) struct TestDrive {
    objects: Mutex<HashMap<(String, String), Vec<u8>>>,
    writes: Mutex<Vec<String>>,
}

impl TestDrive {
    pub(crate) fn seed(&self, key: &str, bytes: &[u8]) {
        self.objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert((BUCKET.to_string(), key.to_string()), bytes.to_vec());
    }

    pub(crate) fn read(&self, key: &str) -> Option<Vec<u8>> {
        self.objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&(BUCKET.to_string(), key.to_string()))
            .cloned()
    }

    pub(crate) fn clear_writes(&self) {
        self.writes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }

    pub(crate) fn write_log(&self) -> Vec<String> {
        self.writes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

fn etag(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("\"{hash:016x}\"")
}

impl botlib::traits::DriveRepository for TestDrive {
    fn put_object(
        &self,
        bucket: &str,
        key: &str,
        data: Vec<u8>,
        _content_type: Option<&str>,
    ) -> BoxFutureUnit {
        self.writes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(key.to_string());
        self.objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert((bucket.to_string(), key.to_string()), data);
        Box::pin(async { Ok(()) })
    }

    fn get_object(&self, bucket: &str, key: &str) -> BoxFutureVecU8 {
        let found = self
            .objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&(bucket.to_string(), key.to_string()))
            .cloned();
        let missing = format!("missing object: {bucket}/{key}");
        Box::pin(async move { found.ok_or(missing) })
    }

    fn delete_object(&self, bucket: &str, key: &str) -> BoxFutureUnit {
        self.objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&(bucket.to_string(), key.to_string()));
        Box::pin(async { Ok(()) })
    }

    fn copy_object(&self, bucket: &str, from_key: &str, to_key: &str) -> BoxFutureUnit {
        let bytes = self
            .objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&(bucket.to_string(), from_key.to_string()))
            .cloned();
        let Some(bytes) = bytes else {
            return Box::pin(async { Err::<(), String>("missing source object".to_string()) });
        };
        self.objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert((bucket.to_string(), to_key.to_string()), bytes);
        Box::pin(async { Ok(()) })
    }

    fn list_objects(&self, bucket: &str, prefix: Option<&str>) -> BoxFutureVecString {
        let prefix = prefix.unwrap_or("").to_string();
        let keys = self
            .objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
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
        let exists = self
            .objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains_key(&(bucket.to_string(), key.to_string()));
        Box::pin(async move { Ok(exists) })
    }

    fn get_object_metadata(
        &self,
        bucket: &str,
        key: &str,
    ) -> BoxFutureOptionDriveMeta {
        let bytes = self
            .objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&(bucket.to_string(), key.to_string()))
            .cloned();
        let meta = bytes.map(|bytes| DriveObjectMetadata {
            size: bytes.len() as u64,
            content_type: Some("application/octet-stream".to_string()),
            last_modified: None,
            etag: Some(etag(&bytes)),
        });
        Box::pin(async move { Ok(meta) })
    }

    fn create_bucket_if_not_exists(&self, _bucket: &str) -> BoxFutureUnit {
        Box::pin(async { Ok(()) })
    }

    fn delete_objects(&self, bucket: &str, keys: Vec<String>) -> BoxFutureUnit {
        let mut objects = self
            .objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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

pub(crate) fn state_with_drive(drive: Arc<TestDrive>) -> Arc<DocState> {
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

pub(crate) fn app(state: Arc<DocState>) -> Router {
    crate::configure_docs_routes().with_state(state)
}

pub(crate) fn user(id: &str) -> DocUser {
    DocUser::test_user(id)
}

pub(crate) fn request(method: Method, path: &str, body: Option<Value>, who: Option<DocUser>) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(path);
    let body = match body {
        Some(value) => {
            builder = builder.header("content-type", "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let mut built = builder.body(body).expect("build request");
    if let Some(who) = who {
        built.extensions_mut().insert(who);
    }
    built
}

pub(crate) fn post_json(path: &str, body: Value, who: Option<DocUser>) -> Request<Body> {
    request(Method::POST, path, Some(body), who)
}

pub(crate) fn get(path: &str, who: Option<DocUser>) -> Request<Body> {
    request(Method::GET, path, None, who)
}

pub(crate) async fn response_json(response: axum::response::Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("read response body");
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

pub(crate) fn seed_doc(drive: &TestDrive, doc_id: &str, content: &str, version: u64) {
    let base = get_user_docs_path(ALICE);
    drive.seed(&format!("{base}/{doc_id}.html"), content.as_bytes());
    let meta = json!({
        "id": doc_id,
        "title": "Report",
        "version": version,
        "created_at": "2026-01-01T00:00:00Z"
    });
    drive.seed(&format!("{base}/{doc_id}.meta.json"), meta.to_string().as_bytes());
}

pub(crate) fn save_body(doc_id: &str, content: &str, expected: Option<u64>) -> Value {
    let mut body = json!({
        "id": doc_id,
        "title": "Report",
        "content": content,
        "overwrite": false,
        "allow_regenerate": false
    });
    if let Some(expected) = expected {
        body["expected_version"] = json!(expected);
    }
    body
}

pub(crate) async fn load_doc(app: &Router, doc_id: &str) -> Value {
    let response = app
        .clone()
        .oneshot(get(
            &format!("/api/docs/load?id={doc_id}"),
            Some(user(ALICE)),
        ))
        .await
        .expect("load request");
    let (status, body) = response_json(response).await;
    assert_eq!(status, StatusCode::OK, "load body: {body}");
    body
}

pub(crate) async fn save(app: &Router, doc_id: &str, content: &str, expected: Option<u64>) -> Value {
    let response = app
        .clone()
        .oneshot(post_json(
            "/api/docs/save",
            save_body(doc_id, content, expected),
            Some(user(ALICE)),
        ))
        .await
        .expect("save request");
    let (status, body) = response_json(response).await;
    assert_eq!(status, StatusCode::OK, "save body: {body}");
    body
}

pub(crate) async fn history(app: &Router, body: Value) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(post_json(
            "/api/docs/history",
            body,
            Some(user(ALICE)),
        ))
        .await
        .expect("history request");
    response_json(response).await
}

pub(crate) fn sample_docx(text: &str) -> Result<Vec<u8>, String> {
    use docx_rs::{Docx, Paragraph, Run};
    let mut buffer = std::io::Cursor::new(Vec::new());
    Docx::new()
        .add_paragraph(Paragraph::new().add_run(Run::new().add_text(text)))
        .build()
        .pack(&mut buffer)
        .map_err(|error| format!("pack the D06 source fixture: {error}"))?;
    Ok(buffer.into_inner())
}

pub(crate) fn seed_imported_doc(drive: &TestDrive, doc_id: &str, html: &str, package: &[u8]) {
    let base = get_user_docs_path(ALICE);
    drive.seed(&format!("{base}/{doc_id}.html"), html.as_bytes());
    let meta = json!({
        "id": doc_id,
        "title": "Report",
        "version": 1,
        "docx_origin": "imported",
        "created_at": "2026-01-01T00:00:00Z"
    });
    drive.seed(&format!("{base}/{doc_id}.meta.json"), meta.to_string().as_bytes());
    drive.seed(&format!("{base}/{doc_id}.docx"), package);
    let fingerprint = json!({
        "content_hash": content_fingerprint(html),
        "docx_source": true
    });
    drive.seed(
        &format!("{base}/{doc_id}.docx.source.json"),
        fingerprint.to_string().as_bytes(),
    );
}
