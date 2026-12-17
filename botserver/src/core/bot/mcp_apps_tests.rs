use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveListResult, DriveRepository,
};
use serde_json::json;

use super::{
    authorize_resource_read, authorize_tenant, hash_from_uri, ResourceAccessError, URI_PREFIX,
};
use crate::core::bot::sandbox::sign::{hash_of, sign_resource};

const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const BUCKET: &str = "acme_default";

#[test]
fn accepts_only_generated_app_uris() {
    let hash = "a".repeat(64);
    assert_eq!(
        hash_from_uri(&format!("{URI_PREFIX}{hash}")),
        Some(hash.as_str())
    );
    assert_eq!(hash_from_uri("ui://generated/short"), None);
    assert_eq!(hash_from_uri("https://example.com/app"), None);
    assert_eq!(
        hash_from_uri(&format!("{URI_PREFIX}{}", "z".repeat(64))),
        None
    );
}

/// #2661 — an unsigned read (no `?t=`) is refused with 401, even for an
/// otherwise authenticated caller on the correct tenant.
#[test]
fn unsigned_read_is_unauthorized() {
    let error = authorize_resource_read(true, None, BUCKET, HASH, None).unwrap_err();
    assert_eq!(error, ResourceAccessError::MissingToken);
    assert_eq!(error.status_code(), StatusCode::UNAUTHORIZED);
}

/// #2661 — a caller that tries to redirect the read to another tenant's
/// bucket is refused with 403, even with a valid signature.
#[test]
fn cross_tenant_bucket_is_forbidden() {
    let token = sign_resource("thread-1", HASH, 60);
    let error =
        authorize_resource_read(true, Some("other-org_default"), BUCKET, HASH, Some(&token))
            .unwrap_err();
    assert_eq!(error, ResourceAccessError::TenantMismatch);
    assert_eq!(error.status_code(), StatusCode::FORBIDDEN);
}

/// #2661 — a signed, same-tenant read succeeds, whether or not the caller
/// repeats its own bucket in the query string.
#[test]
fn signed_same_tenant_read_is_allowed() {
    let token = sign_resource("thread-1", HASH, 60);
    assert_eq!(
        authorize_resource_read(true, None, BUCKET, HASH, Some(&token)),
        Ok(())
    );
    assert_eq!(
        authorize_resource_read(true, Some(BUCKET), BUCKET, HASH, Some(&token)),
        Ok(())
    );
}

/// #2661 — fail closed: anonymous callers, malformed tokens and tokens
/// minted for a different resource are all refused.
#[test]
fn authorization_fails_closed() {
    let token = sign_resource("thread-1", HASH, 60);
    assert_eq!(
        authorize_resource_read(false, None, BUCKET, HASH, Some(&token)).unwrap_err(),
        ResourceAccessError::Unauthenticated
    );
    assert_eq!(
        authorize_resource_read(true, None, BUCKET, HASH, Some("garbage")).unwrap_err(),
        ResourceAccessError::InvalidToken
    );
    let other = sign_resource("thread-1", &"b".repeat(64), 60);
    assert_eq!(
        authorize_resource_read(true, None, BUCKET, HASH, Some(&other)).unwrap_err(),
        ResourceAccessError::InvalidToken
    );
    assert_eq!(
        authorize_tenant(true, Some("other-org_default"), BUCKET).unwrap_err(),
        ResourceAccessError::TenantMismatch
    );
    assert_eq!(authorize_tenant(true, None, BUCKET), Ok(()));
}

#[tokio::test]
async fn generated_app_discovery_document_stays_available() {
    use axum::response::IntoResponse;

    let response = super::info().await.into_response();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .expect("info response body");
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).expect("info response json");
    assert_eq!(value["name"], "gb-generated-apps");
    assert_eq!(value["endpoint"], "/api/mcp/apps");
    assert_eq!(value["resources"], "ui://generated/{hash}");
}

#[test]
fn access_error_status_codes_are_fail_closed() {
    assert_eq!(
        ResourceAccessError::Unauthenticated.status_code(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        ResourceAccessError::MissingToken.status_code(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        ResourceAccessError::InvalidToken.status_code(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        ResourceAccessError::TenantMismatch.status_code(),
        StatusCode::FORBIDDEN
    );
}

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

    fn seed(&self, bucket: &str, key: &str, bytes: &[u8]) {
        self.map()
            .insert((bucket.to_string(), key.to_string()), bytes.to_vec());
    }

    fn read(&self, bucket: &str, key: &str) -> Option<Vec<u8>> {
        self.map()
            .get(&(bucket.to_string(), key.to_string()))
            .cloned()
    }
}

impl DriveRepository for MemoryDrive {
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
        self.map()
            .remove(&(bucket.to_string(), key.to_string()));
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
        for key in keys {
            self.map()
                .remove(&(bucket.to_string(), key));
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

#[tokio::test]
async fn generated_app_resources_list_and_read_round_trip() {
    let html = "<!doctype html><html><body><h1>Generated app</h1></body></html>";
    let hash = hash_of(html);
    let bucket = "acme_default";
    let memory = Arc::new(MemoryDrive::default());
    memory.seed(
        bucket,
        &format!("_sandbox/ui/{hash}.html"),
        html.as_bytes(),
    );
    memory.seed(
        bucket,
        &format!("_sandbox/ui/{hash}.json"),
        br#"{"connectDomains":["https://api.example.com"]}"#,
    );
    memory.seed(
        bucket,
        &format!("_sandbox/ui/{hash}.meta.json"),
        br#"{"title":"Demo App","thread_id":"thread-1"}"#,
    );
    let drive: Arc<dyn DriveRepository> = memory;

    let listed = super::list_resources_from_drive(&drive, bucket)
        .await
        .expect("resources/list payload");
    let resources = listed["resources"]
        .as_array()
        .expect("resources array");
    assert_eq!(resources.len(), 1);
    assert_eq!(resources[0]["uri"], format!("ui://generated/{hash}"));
    assert_eq!(resources[0]["name"], "Demo App");
    assert_eq!(resources[0]["description"], "Generated app for thread thread-1");
    assert_eq!(resources[0]["mimeType"], "text/html;profile=mcp-app");
    assert_eq!(resources[0]["_meta"]["ui"]["domain"], bucket);
    assert_eq!(
        resources[0]["_meta"]["ui"]["csp"]["connectDomains"][0],
        "https://api.example.com"
    );

    let request = json!({"params": {"uri": format!("ui://generated/{hash}")}});
    let read = super::read_resource_with_drive(&drive, bucket, &request)
        .await
        .expect("resources/read payload");
    assert_eq!(read["contents"][0]["uri"], format!("ui://generated/{hash}"));
    assert_eq!(read["contents"][0]["mimeType"], "text/html;profile=mcp-app");
    assert_eq!(read["contents"][0]["text"], html);

    let missing = json!({"params": {"uri": format!("ui://generated/{}", "0".repeat(64))}});
    assert!(
        super::read_resource_with_drive(&drive, bucket, &missing)
            .await
            .is_err(),
        "absent resource must fail closed, never return false success"
    );
    let malformed = json!({"params": {"uri": "https://example.com/app"}});
    assert!(
        super::read_resource_with_drive(&drive, bucket, &malformed)
            .await
            .is_err(),
        "non-generated-app URI must be refused"
    );
}
