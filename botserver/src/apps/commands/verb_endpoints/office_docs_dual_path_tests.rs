//! Q03 (#4720) — executable dual-path proof for Docs: the chat/agent save
//! verbs and the direct editor save routes share the same revision refusal,
//! and the chat export resolver selects the registered direct export routes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use axum::Router;
use botcore::shared::analytics::MetricsCollector;
use botdocs::auth::DocUser;
use botdocs::state::DocState;
use botdocs::storage_core::get_user_docs_path;
use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveListResult,
};
use serde_json::{json, Map, Value};
use tower::ServiceExt;

use crate::apps::commands::verb_endpoint;

const BUCKET: &str = "tenant-q03";
const ALICE: &str = "alice";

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
        _bucket: &str,
        _key: &str,
    ) -> BoxFutureOptionDriveMeta {
        Box::pin(async { Ok(None) })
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
    Arc::new(DocState::with_in_memory_kb_index(
        Arc::new(pool),
        drive,
        BUCKET.to_string(),
        Arc::new(MetricsCollector::default()),
    ))
}

fn app(state: Arc<DocState>) -> Router {
    botdocs::configure_docs_routes().with_state(state)
}

fn request(method: &str, uri: &str, body: &Value) -> Request<Body> {
    let mut request = Request::builder()
        .method(Method::from_bytes(method.as_bytes()).expect("method"))
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("build request");
    request.extensions_mut().insert(
        DocUser::verified(ALICE, "Alice").expect("verified docs user"),
    );
    request
}

async fn response_json(response: axum::response::Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 16 * 1024 * 1024)
        .await
        .expect("response body");
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, body)
}

fn seed_doc(drive: &MemoryDrive, id: &str, body: &str, version: u64) {
    let base = get_user_docs_path(ALICE);
    drive.seed(&format!("{base}/{id}.html"), body.as_bytes());
    let meta = json!({
        "id": id,
        "title": "Report",
        "version": version,
        "created_at": "2026-01-01T00:00:00Z"
    });
    drive.seed(&format!("{base}/{id}.meta.json"), meta.to_string().as_bytes());
}

fn mapped_params(
    binding: &crate::apps::commands::VerbEndpoint,
    params: Map<String, Value>,
) -> Value {
    Value::Object(binding.map_params(&params))
}

#[tokio::test]
async fn docs_save_and_autosave_verbs_refuse_stale_revision_like_direct_routes() {
    let doc_id = "q03-doc";
    let chat_drive = Arc::new(MemoryDrive::default());
    let direct_drive = Arc::new(MemoryDrive::default());
    seed_doc(&chat_drive, doc_id, "<p>server body</p>", 2);
    seed_doc(&direct_drive, doc_id, "<p>server body</p>", 2);
    let chat_before = chat_drive.snapshot();
    let direct_before = direct_drive.snapshot();

    let save = verb_endpoint("docs.save").expect("docs.save is bound");
    assert_eq!(save.method, "POST");
    assert_eq!(save.path, "/api/docs/save");
    let autosave = verb_endpoint("docs.autosave").expect("docs.autosave is bound");
    assert_eq!(autosave.method, "POST");
    assert_eq!(autosave.path, "/api/docs/autosave");

    let mut params = Map::new();
    params.insert("file_id".to_string(), json!(doc_id));
    params.insert("content".to_string(), json!("<p>stale edit</p>"));
    params.insert("expected_version".to_string(), json!(1));
    let mut direct_body = Map::new();
    direct_body.insert("id".to_string(), json!(doc_id));
    direct_body.insert("content".to_string(), json!("<p>stale edit</p>"));
    direct_body.insert("expected_version".to_string(), json!(1));

    let chat_state = state(Arc::clone(&chat_drive));
    let direct_state = state(Arc::clone(&direct_drive));
    let chat_save = app(Arc::clone(&chat_state))
        .oneshot(request(
            save.method,
            save.path,
            &mapped_params(save, params.clone()),
        ))
        .await
        .expect("chat save response");
    let direct_save = app(Arc::clone(&direct_state))
        .oneshot(request(
            "POST",
            "/api/docs/save",
            &Value::Object(direct_body.clone()),
        ))
        .await
        .expect("direct save response");
    let chat_autosave = app(chat_state)
        .oneshot(request(
            autosave.method,
            autosave.path,
            &mapped_params(autosave, params),
        ))
        .await
        .expect("chat autosave response");
    let direct_autosave = app(direct_state)
        .oneshot(request(
            "POST",
            "/api/docs/autosave",
            &Value::Object(direct_body),
        ))
        .await
        .expect("direct autosave response");

    let (chat_save_status, chat_save_body) = response_json(chat_save).await;
    let (direct_save_status, direct_save_body) = response_json(direct_save).await;
    let (chat_auto_status, chat_auto_body) = response_json(chat_autosave).await;
    let (direct_auto_status, direct_auto_body) = response_json(direct_autosave).await;
    assert_eq!(chat_save_status, StatusCode::CONFLICT);
    assert_eq!(direct_save_status, chat_save_status);
    assert_eq!(chat_auto_status, chat_save_status);
    assert_eq!(direct_auto_status, chat_save_status);
    assert_eq!(chat_save_body["code"], json!("doc_save_version_conflict"));
    assert_eq!(chat_save_body["expected_version"], json!(1));
    assert_eq!(chat_save_body["current_version"], json!(2));
    assert_eq!(
        chat_save_body, direct_save_body,
        "chat and direct save refusals must match"
    );
    assert_eq!(
        chat_auto_body, direct_auto_body,
        "chat and direct autosave refusals must match"
    );
    assert_eq!(
        chat_save_body, chat_auto_body,
        "normal save and autosave share the refusal contract"
    );
    assert_eq!(
        chat_drive.snapshot(),
        chat_before,
        "refused chat saves must not write"
    );
    assert_eq!(
        direct_drive.snapshot(),
        direct_before,
        "refused direct saves must not write"
    );
}

#[test]
fn docs_export_chat_format_paths_match_registered_direct_routes() {
    let routes: Vec<(&str, &str)> = crate::core::bot::endpoint_inventory::all_routes()
        .map(|route| (route.method, route.path))
        .collect();
    for (format, expected) in [
        ("pdf", "/api/docs/export/pdf"),
        ("docx", "/api/docs/export/docx"),
        ("odt", "/api/docs/export/odt"),
        ("md", "/api/docs/export/md"),
        ("markdown", "/api/docs/export/md"),
        ("html", "/api/docs/export/html"),
        ("txt", "/api/docs/export/txt"),
        ("text", "/api/docs/export/txt"),
    ] {
        let path = crate::apps::commands::docs_export_path(format).expect("supported format");
        assert_eq!(path, expected, "{format} resolves to the wrong route");
        assert!(
            routes
                .iter()
                .any(|(method, route)| *method == "GET" && *route == path),
            "docs export chat format {format} maps to unregistered {path}"
        );
    }
    assert!(
        crate::apps::commands::docs_export_path("exe").is_err(),
        "unsupported formats must be refused by the chat resolver"
    );
}
