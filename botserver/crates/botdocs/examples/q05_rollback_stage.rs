//! Q05 (#4721) process-level rollback harness — TEST ONLY.
//!
//! This example boots the real `botdocs` Axum route table over a real TCP
//! socket with the production `DocState` save/story-patch handlers, an on-disk
//! `DriveRepository` stand-in and a real PostgreSQL pool (only for the
//! `drive_public_links` and `resource_permissions` lookups used by Docs save
//! and export). It deliberately does NOT claim to be the full `botserver`
//! distribution, a deployed staging environment, OtterIO/S3 or browser UAT.
//!
//! The harness is loopback-only. It injects a verified `DocUser` from the
//! `x-q05-owner` header so the CI script can simulate two HTTP clients across
//! process restarts; this is not a production authentication path. It refuses
//! to start unless `Q05_HARNESS_ACK=1` is explicitly set.

use std::collections::BTreeSet;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::body::Body;
use axum::http::Request;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use botcore::shared::analytics::MetricsCollector;
use botdocs::state::DocState;
use botdocs::DocUser;
use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveListEntry, DriveListResult,
    DriveObjectInfo, DriveObjectMetadata, DriveRepository,
};
use diesel::r2d2::ConnectionManager;
use diesel::PgConnection;

#[derive(Debug, Clone)]
struct DiskDrive {
    root: PathBuf,
}

impl DiskDrive {
    fn new(root: impl Into<PathBuf>) -> Result<Self, String> {
        let root = root.into();
        fs::create_dir_all(&root).map_err(|error| format!("create {}: {error}", root.display()))?;
        Ok(Self { root })
    }

    fn object_path(&self, bucket: &str, key: &str) -> Result<PathBuf, String> {
        let mut path = self.root.clone();
        for (label, value) in [("bucket", bucket), ("key", key)] {
            if value.is_empty() {
                return Err(format!("invalid empty {label}"));
            }
            for segment in value.split('/') {
                if segment.is_empty() || segment == "." || segment == ".." || segment.contains('\\') {
                    return Err(format!("invalid {label} path segment"));
                }
                path.push(segment);
            }
        }
        Ok(path)
    }

    fn bucket_path(&self, bucket: &str) -> Result<PathBuf, String> {
        if bucket.is_empty()
            || bucket == "."
            || bucket == ".."
            || bucket.contains(['/', '\\'])
        {
            return Err("invalid bucket name".to_string());
        }
        Ok(self.root.join(bucket))
    }

    fn collect_keys(dir: &Path, base: &Path, out: &mut Vec<String>) -> Result<(), String> {
        if !dir.exists() {
            return Ok(());
        }
        let entries = fs::read_dir(dir).map_err(|error| format!("read {}: {error}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|error| format!("read entry: {error}"))?;
            let path = entry.path();
            if path.is_dir() {
                Self::collect_keys(&path, base, out)?;
            } else if path.is_file() {
                let relative = path
                    .strip_prefix(base)
                    .map_err(|error| format!("strip prefix: {error}"))?;
                let key = relative
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push(key);
            }
        }
        Ok(())
    }

    fn list_keys(&self, bucket: &str, prefix: Option<&str>) -> Result<Vec<String>, String> {
        let bucket_dir = self.bucket_path(bucket)?;
        let mut keys = Vec::new();
        Self::collect_keys(&bucket_dir, &bucket_dir, &mut keys)?;
        let prefix = prefix.unwrap_or("");
        keys.retain(|key| key.starts_with(prefix));
        keys.sort();
        Ok(keys)
    }
}

impl DriveRepository for DiskDrive {
    fn put_object(
        &self,
        bucket: &str,
        key: &str,
        data: Vec<u8>,
        _content_type: Option<&str>,
    ) -> BoxFutureUnit {
        let path = match self.object_path(bucket, key) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        Box::pin(async move {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("create {}: {error}", parent.display()))?;
            }
            fs::write(&path, data).map_err(|error| format!("write {}: {error}", path.display()))
        })
    }

    fn get_object(&self, bucket: &str, key: &str) -> BoxFutureVecU8 {
        let path = match self.object_path(bucket, key) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        let missing = format!("missing object: {bucket}/{key}");
        Box::pin(async move {
            fs::read(&path).map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    missing
                } else {
                    format!("read {}: {error}", path.display())
                }
            })
        })
    }

    fn delete_object(&self, bucket: &str, key: &str) -> BoxFutureUnit {
        let path = match self.object_path(bucket, key) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        Box::pin(async move {
            match fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(format!("delete {}: {error}", path.display())),
            }
        })
    }

    fn copy_object(&self, bucket: &str, from_key: &str, to_key: &str) -> BoxFutureUnit {
        let from = self.object_path(bucket, from_key);
        let to = self.object_path(bucket, to_key);
        Box::pin(async move {
            let from = from?;
            let to = to?;
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("create {}: {error}", parent.display()))?;
            }
            fs::copy(&from, &to)
                .map(|_| ())
                .map_err(|error| format!("copy {} to {}: {error}", from.display(), to.display()))
        })
    }

    fn list_objects(&self, bucket: &str, prefix: Option<&str>) -> BoxFutureVecString {
        let result = self.list_keys(bucket, prefix);
        Box::pin(async move { result })
    }

    fn list_objects_with_metadata(
        &self,
        bucket: &str,
        prefix: Option<&str>,
    ) -> BoxFutureVecDriveObject {
        let result = (|| -> Result<Vec<DriveObjectInfo>, String> {
            let mut objects = Vec::new();
            for key in self.list_keys(bucket, prefix)? {
                let path = self.object_path(bucket, &key)?;
                let size = fs::metadata(&path)
                    .map_err(|error| format!("metadata {}: {error}", path.display()))?
                    .len();
                objects.push(DriveObjectInfo {
                    key,
                    etag: None,
                    size,
                });
            }
            Ok(objects)
        })();
        Box::pin(async move { result })
    }

    fn list_common_prefixes(&self, _bucket: &str, _delimiter: &str) -> BoxFutureVecString {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn list_all_buckets(&self) -> BoxFutureVecString {
        let result = (|| -> Result<Vec<String>, String> {
            let mut buckets = BTreeSet::new();
            let entries = fs::read_dir(&self.root)
                .map_err(|error| format!("read {}: {error}", self.root.display()))?;
            for entry in entries {
                let entry = entry.map_err(|error| format!("read entry: {error}"))?;
                if entry.path().is_dir() {
                    buckets.insert(entry.file_name().to_string_lossy().into_owned());
                }
            }
            Ok(buckets.into_iter().collect())
        })();
        Box::pin(async move { result })
    }

    fn object_exists(&self, bucket: &str, key: &str) -> BoxFutureBool {
        let path = match self.object_path(bucket, key) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        Box::pin(async move { Ok(path.is_file()) })
    }

    fn get_object_metadata(
        &self,
        bucket: &str,
        key: &str,
    ) -> BoxFutureOptionDriveMeta {
        let path = match self.object_path(bucket, key) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        Box::pin(async move {
            match fs::metadata(&path) {
                Ok(metadata) => Ok(Some(DriveObjectMetadata {
                    size: metadata.len(),
                    content_type: None,
                    last_modified: None,
                    etag: None,
                })),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(error) => Err(format!("metadata {}: {error}", path.display())),
            }
        })
    }

    fn create_bucket_if_not_exists(&self, bucket: &str) -> BoxFutureUnit {
        let path = match self.bucket_path(bucket) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        Box::pin(async move {
            fs::create_dir_all(&path)
                .map_err(|error| format!("create {}: {error}", path.display()))
        })
    }

    fn delete_objects(&self, bucket: &str, keys: Vec<String>) -> BoxFutureUnit {
        let drive = self.clone();
        let bucket = bucket.to_owned();
        Box::pin(async move {
            for key in keys {
                let path = drive.object_path(&bucket, &key)?;
                match fs::remove_file(&path) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(format!("delete {}: {error}", path.display())),
                }
            }
            Ok(())
        })
    }

    fn head_bucket(&self, bucket: &str) -> BoxFutureBool {
        let path = match self.bucket_path(bucket) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        Box::pin(async move { Ok(path.is_dir()) })
    }

    fn list_objects_v2(
        &self,
        bucket: &str,
        prefix: &str,
        _delimiter: Option<&str>,
    ) -> BoxFutureDriveList {
        let result = (|| -> Result<DriveListResult, String> {
            let mut objects = Vec::new();
            for key in self.list_keys(bucket, Some(prefix))? {
                let path = self.object_path(bucket, &key)?;
                let size = fs::metadata(&path)
                    .map_err(|error| format!("metadata {}: {error}", path.display()))?
                    .len();
                objects.push(DriveListEntry { key, size });
            }
            Ok(DriveListResult {
                objects,
                common_prefixes: Vec::new(),
            })
        })();
        Box::pin(async move { result })
    }

    fn upload_file(
        &self,
        bucket: &str,
        key: &str,
        file_path: &str,
        _content_type: Option<&str>,
    ) -> BoxFutureUnit {
        let to = match self.object_path(bucket, key) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        let from = PathBuf::from(file_path);
        Box::pin(async move {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("create {}: {error}", parent.display()))?;
            }
            fs::copy(&from, &to)
                .map(|_| ())
                .map_err(|error| format!("upload {} to {}: {error}", from.display(), to.display()))
        })
    }

    fn download_file(&self, bucket: &str, key: &str, file_path: &str) -> BoxFutureUnit {
        let from = match self.object_path(bucket, key) {
            Ok(path) => path,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        let to = PathBuf::from(file_path);
        Box::pin(async move {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("create {}: {error}", parent.display()))?;
            }
            fs::copy(&from, &to)
                .map(|_| ())
                .map_err(|error| format!("download {} to {}: {error}", from.display(), to.display()))
        })
    }
}

/// Test-only bridge from the loopback header to the verified `DocUser` the
/// real Docs handlers extract. Never use this authentication model in a server.
async fn inject_test_owner(mut request: Request<Body>, next: Next) -> Response {
    let owner = request
        .headers()
        .get("x-q05-owner")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    if let Some(user) = DocUser::verified(owner, owner) {
        request.extensions_mut().insert(user);
    }
    next.run(request).await
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "ok": true }))
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::var("Q05_HARNESS_ACK").as_deref() != Ok("1") {
        eprintln!(
            "q05_rollback_stage is a TEST-ONLY process harness; set Q05_HARNESS_ACK=1 to start"
        );
        std::process::exit(2);
    }
    let storage_dir = std::env::var("Q05_STORAGE_DIR")
        .map_err(|_| "Q05_STORAGE_DIR is required (persistent on-disk Drive root)")?;
    let database_url =
        std::env::var("DATABASE_URL").map_err(|_| "DATABASE_URL is required (PostgreSQL)")?;
    let fixture_path = std::env::var("Q05_FIXTURE")
        .map_err(|_| "Q05_FIXTURE is required (synthetic DOCX accepted by the test-only scanner)")?;
    let fixture_bytes = fs::read(&fixture_path)
        .map_err(|error| format!("read fixture {fixture_path}: {error}"))?;
    let bucket = std::env::var("Q05_BUCKET").unwrap_or_else(|_| "q05-tenant".to_string());
    let bind = std::env::var("Q05_BIND").unwrap_or_else(|_| "127.0.0.1:18085".to_string());
    let address: SocketAddr = bind
        .parse()
        .map_err(|error| format!("invalid Q05_BIND {bind:?}: {error}"))?;
    if !address.ip().is_loopback() {
        return Err("q05 harness must bind a loopback address".into());
    }

    let manager = ConnectionManager::<PgConnection>::new(&database_url);
    let pool = diesel::r2d2::Pool::builder()
        .max_size(4)
        .build(manager)
        .map_err(|error| format!("connect PostgreSQL: {error}"))?;
    let pool = Arc::new(pool);
    let drive = Arc::new(DiskDrive::new(storage_dir)?);
    let state = Arc::new(DocState::with_in_memory_kb_index(
        pool,
        drive,
        bucket.clone(),
        Arc::new(MetricsCollector::new()),
    ));

    let rollout = botsecurity_core::office_release_rollout::ResolvedRolloutPolicy::from_env();
    eprintln!(
        "Q05_HARNESS_CONFIG bucket={bucket} configured={} config_valid={} rollback_active={} refusal={:?}",
        rollout.configured,
        rollout.config_valid,
        rollout.rollback_active,
        rollout.preflight_refusal_code()
    );
    eprintln!(
        "Q05_HARNESS_BUILD_SHA={}",
        std::env::var("Q05_BUILD_SHA").unwrap_or_else(|_| "unknown".to_string())
    );

    // The production import gate fails closed without a registered scanner.
    // This loopback test-only harness registers a deterministic scanner that
    // accepts only the bundled synthetic fixture bytes, so it cannot be used
    // to admit arbitrary uploads even if someone runs the example locally.
    let scanner: Box<botsecurity_core::upload_policy::MalwareScanner> =
        Box::new(move |data: &[u8], _filename: &str| {
            if data == fixture_bytes.as_slice() {
                botsecurity_core::upload_policy::MalwareScanDecision::Clean {
                    scanner: "q05-synthetic-fixture-scanner".to_string(),
                }
            } else {
                botsecurity_core::upload_policy::MalwareScanDecision::Failed {
                    detail: "q05 harness scanner only accepts the bundled synthetic fixture"
                        .to_string(),
                }
            }
        });
    if !botsecurity_core::upload_policy::set_malware_scanner(scanner) {
        return Err(
            "upload malware scanner hook already occupied; refusing Q05 harness startup".into(),
        );
    }
    eprintln!("Q05_HARNESS_SCANNER=fixture-only:{fixture_path}");

    let app: Router = botdocs::configure_docs_routes()
        .route("/__q05/health", get(health))
        .layer(middleware::from_fn(inject_test_owner))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(address).await?;
    let local = listener.local_addr()?;
    eprintln!("Q05_HARNESS_LISTENING=http://{local}");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}
