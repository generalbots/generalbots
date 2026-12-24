//! #4681/#4792 — handler-level authorization and typed refusal tests for the
//! story-scoped DOCX save route.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use botcore::shared::analytics::MetricsCollector;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveListResult,
};

use super::{handle_patch_docx_story, DocxStoryPatchRequest};
use crate::auth::DocUser;
use crate::state::DocState;
use crate::storage_docx_story::test_support::{
    story_package, story_package_with_body,
};
use crate::storage_docx_story::{doc_path, package_path};

const BUCKET: &str = "tenant-a";
const ALICE: &str = "alice";
const DOC: &str = "story-doc";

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

fn user(id: &str) -> DocUser {
    DocUser::verified(id, id).expect("verified test user")
}

fn request(doc_id: &str, part: &str, para_id: &str, text: &str) -> DocxStoryPatchRequest {
    DocxStoryPatchRequest {
        id: doc_id.to_string(),
        part: part.to_string(),
        para_id: para_id.to_string(),
        text: text.to_string(),
        expected_version: None,
    }
}

fn seed_document(drive: &MemoryDrive, doc_id: &str, package: Option<&[u8]>) {
    drive.seed(
        &doc_path(ALICE, doc_id),
        b"<p>Repeated </p><p>Second</p>",
    );
    if let Some(package) = package {
        drive.seed(&package_path(ALICE, doc_id), package);
    }
}

#[tokio::test]
async fn unauthorized_caller_cannot_patch_another_users_story_package() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    seed_document(&drive, DOC, Some(&package));
    let state = state(Arc::clone(&drive));
    let outcome = handle_patch_docx_story(
        State(Arc::clone(&state)),
        user("bob"),
        Json(request(DOC, "word/document.xml", "BODY_B", "Hijacked")),
    )
    .await
    .expect_err("another user's document must be denied");
    assert_eq!(outcome.0, StatusCode::FORBIDDEN);
    assert_eq!(outcome.1 .0["code"], "docs_acl_denied");
    assert_eq!(
        drive.read(BUCKET, &package_path(ALICE, DOC)),
        Some(package),
        "denied request must not write the owner's package"
    );
    Ok(())
}

#[tokio::test]
async fn authorized_owner_gets_typed_missing_and_ambiguous_refusals() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    let package = story_package()?;
    seed_document(&drive, "doc-missing", Some(&package));
    let state = state(Arc::clone(&drive));
    let missing = handle_patch_docx_story(
        State(Arc::clone(&state)),
        user(ALICE),
        Json(request("doc-missing", "word/document.xml", "NOPE", "Edited")),
    )
    .await
    .expect_err("unknown paraId must be a typed refusal");
    assert_eq!(missing.0, StatusCode::NOT_FOUND);
    assert_eq!(missing.1 .0["code"], "docx_story_target_not_found");

    let duplicate = story_package_with_body(concat!(
        r#"<w:p w14:paraId="DUP"><w:r><w:t>One</w:t></w:r></w:p>"#,
        r#"<w:p w14:paraId="DUP"><w:r><w:t>Two</w:t></w:r></w:p>"#
    ))?;
    seed_document(&drive, "doc-dup", Some(&duplicate));
    let ambiguous = handle_patch_docx_story(
        State(Arc::clone(&state)),
        user(ALICE),
        Json(request("doc-dup", "word/document.xml", "DUP", "Edited")),
    )
    .await
    .expect_err("reused paraId must be a typed refusal");
    assert_eq!(ambiguous.0, StatusCode::CONFLICT);
    assert_eq!(ambiguous.1 .0["code"], "docx_story_target_ambiguous");
    assert_eq!(
        drive.read(BUCKET, &package_path(ALICE, "doc-dup")),
        Some(duplicate),
        "ambiguous target must leave the package untouched"
    );
    Ok(())
}

#[tokio::test]
async fn authorized_owner_without_a_package_gets_missing_package_refusal() -> Result<(), String> {
    let drive = Arc::new(MemoryDrive::default());
    seed_document(&drive, "doc-no-package", None);
    let state = state(Arc::clone(&drive));
    let outcome = handle_patch_docx_story(
        State(Arc::clone(&state)),
        user(ALICE),
        Json(request("doc-no-package", "word/document.xml", "BODY_B", "Edited")),
    )
    .await
    .expect_err("missing source package must be refused");
    assert_eq!(outcome.0, StatusCode::NOT_FOUND);
    assert_eq!(outcome.1 .0["code"], "docx_story_package_missing");
    Ok(())
}

#[tokio::test]
async fn invalid_targets_are_rejected_before_storage_is_read() {
    let drive = Arc::new(MemoryDrive::default());
    let state = state(drive);
    for (doc_id, part, para_id, expected_code) in [
        ("current", "word/document.xml", "BODY_B", None),
        (
            "../escape",
            "word/document.xml",
            "BODY_B",
            Some("docx_story_invalid_document_id"),
        ),
        (
            "doc",
            "",
            "BODY_B",
            Some("docx_story_target_required"),
        ),
        (
            "doc",
            "word/document.xml",
            "",
            Some("docx_story_target_required"),
        ),
    ] {
        let outcome = handle_patch_docx_story(
            State(Arc::clone(&state)),
            user(ALICE),
            Json(request(doc_id, part, para_id, "Edited")),
        )
        .await
        .expect_err("invalid target must be rejected");
        assert_eq!(outcome.0, StatusCode::BAD_REQUEST);
        if let Some(code) = expected_code {
            assert_eq!(outcome.1 .0["code"], code);
        }
    }
}
