use super::*;
use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveRepository,
};
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Debug, Default)]
struct FixtureDrive {
    buckets: Mutex<Vec<String>>,
    objects: Mutex<BTreeMap<(String, String), Vec<u8>>>,
    mimes: Mutex<BTreeMap<(String, String), String>>,
    fail_once: Mutex<Option<(String, String)>>,
}

impl DriveRepository for FixtureDrive {
    fn create_bucket_if_not_exists(&self, bucket: &str) -> BoxFutureUnit {
        if let Ok(mut buckets) = self.buckets.lock() {
            if !buckets.iter().any(|entry| entry == bucket) {
                buckets.push(bucket.to_owned());
            }
        }
        Box::pin(async { Ok(()) })
    }

    fn object_exists(&self, bucket: &str, key: &str) -> BoxFutureBool {
        let exists = self
            .objects
            .lock()
            .map(|objects| objects.contains_key(&(bucket.to_owned(), key.to_owned())))
            .map_err(|error| error.to_string());
        Box::pin(async move { exists })
    }

    fn put_object(
        &self,
        bucket: &str,
        key: &str,
        data: Vec<u8>,
        mime: Option<&str>,
    ) -> BoxFutureUnit {
        let target = (bucket.to_owned(), key.to_owned());
        let fail = self
            .fail_once
            .lock()
            .map(|mut fail| {
                if fail.as_ref() == Some(&target) {
                    *fail = None;
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
        if fail {
            return Box::pin(async { Err("fixture write failed".to_string()) });
        }
        if let Ok(mut mimes) = self.mimes.lock() {
            mimes.insert(target.clone(), mime.unwrap_or_default().to_owned());
        }
        let saved = self
            .objects
            .lock()
            .map(|mut objects| {
                objects.insert(target, data);
            })
            .map_err(|error| error.to_string());
        Box::pin(async move { saved })
    }

    fn get_object(&self, _: &str, _: &str) -> BoxFutureVecU8 {
        unreachable!()
    }
    fn delete_object(&self, _: &str, _: &str) -> BoxFutureUnit {
        unreachable!()
    }
    fn copy_object(&self, _: &str, _: &str, _: &str) -> BoxFutureUnit {
        unreachable!()
    }
    fn list_objects(&self, _: &str, _: Option<&str>) -> BoxFutureVecString {
        unreachable!()
    }
    fn list_objects_with_metadata(&self, _: &str, _: Option<&str>) -> BoxFutureVecDriveObject {
        unreachable!()
    }
    fn list_common_prefixes(&self, _: &str, _: &str) -> BoxFutureVecString {
        unreachable!()
    }
    fn list_all_buckets(&self) -> BoxFutureVecString {
        unreachable!()
    }
    fn get_object_metadata(&self, _: &str, _: &str) -> BoxFutureOptionDriveMeta {
        unreachable!()
    }
    fn delete_objects(&self, _: &str, _: Vec<String>) -> BoxFutureUnit {
        unreachable!()
    }
    fn head_bucket(&self, _: &str) -> BoxFutureBool {
        unreachable!()
    }
    fn list_objects_v2(&self, _: &str, _: &str, _: Option<&str>) -> BoxFutureDriveList {
        unreachable!()
    }
    fn upload_file(&self, _: &str, _: &str, _: &str, _: Option<&str>) -> BoxFutureUnit {
        unreachable!()
    }
    fn download_file(&self, _: &str, _: &str, _: &str) -> BoxFutureUnit {
        unreachable!()
    }
}

fn scope(branch_id: Uuid) -> PackScope {
    PackScope {
        branch_id,
        org_id: Uuid::from_u128(2),
        bot_id: Uuid::from_u128(3),
        user_id: crate::sample::SAMPLE_USER_ID,
        org_str: "test-org".into(),
        bot_str: "test-bot".into(),
        user_str: "test-user".into(),
    }
}

fn bucket(scope: &PackScope) -> String {
    crate::photos::user_bucket(scope.user_id)
}

fn key(scope: &PackScope, path: &str) -> String {
    crate::photos::object_key(scope.user_id, path)
}

fn office_manifest() -> [(&'static str, &'static str); 9] {
    [
        ("docs/Sample Project Brief.md", "text/markdown"),
        (
            "sheets/Sample Tracker.xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        (
            "slides/Sample Recap.pptx",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        ),
        ("papers/Sample Meeting Note.md", "text/markdown"),
        ("docs/GB-COLLAB-DOCS-001.md", "text/markdown"),
        (
            "sheets/GB-COLLAB-SHEET-001.xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        (
            "slides/GB-COLLAB-SLIDES-001.pptx",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        ),
        ("drive/GB-COLLAB-DRIVE-001.txt", "text/plain"),
        ("drive/GB-COLLAB-DRIVE-EDIT-001.txt", "text/plain"),
    ]
}

#[tokio::test]
async fn partial_object_failure_is_completed_by_retry() {
    let scope = scope(crate::sample::SAMPLE_BRANCH_ID);
    let drive = FixtureDrive::default();
    let target_bucket = bucket(&scope);
    let target_key = key(&scope, "/sheets/Sample Tracker.xlsx");
    *drive.fail_once.lock().expect("lock failure") =
        Some((target_bucket.clone(), target_key.clone()));

    assert!(seed_objects(&scope, &drive).await.is_err());
    seed_objects(&scope, &drive)
        .await
        .expect("retry fills missing objects");
    let objects = drive.objects.lock().expect("lock objects");
    assert_eq!(objects.len(), 9);
    assert!(objects.contains_key(&(target_bucket, target_key)));
}

#[tokio::test]
async fn existing_objects_are_not_overwritten() {
    let scope = scope(crate::sample::SAMPLE_BRANCH_ID);
    let drive = FixtureDrive::default();
    let target_bucket = bucket(&scope);
    let target_key = key(&scope, "/docs/Sample Project Brief.md");
    drive
        .objects
        .lock()
        .expect("lock objects")
        .insert((target_bucket.clone(), target_key.clone()), b"edited by a user".to_vec());

    seed_objects(&scope, &drive)
        .await
        .expect("seed Office objects");
    assert_eq!(
        drive.objects.lock().expect("lock objects")[&(target_bucket, target_key)],
        b"edited by a user",
    );
}

#[tokio::test]
async fn only_the_dedicated_sample_branch_can_receive_office_objects() {
    let sample = scope(crate::sample::SAMPLE_BRANCH_ID);
    let other = scope(Uuid::from_u128(14));
    let drive = FixtureDrive::default();
    assert!(seed_objects(&other, &drive).await.is_err());
    assert!(drive.objects.lock().expect("lock objects").is_empty());
    assert!(drive.buckets.lock().expect("lock buckets").is_empty());
    seed_objects(&sample, &drive)
        .await
        .expect("seed sample branch");
    let objects = drive.objects.lock().expect("lock objects");
    assert_eq!(objects.len(), 9);
    let user_id = sample.user_id;
    assert!(objects.keys().any(|(bucket, key)| {
        bucket == &format!("user-{user_id}")
            && key.starts_with(&format!("users/{user_id}/"))
    }));
}

#[tokio::test]
async fn only_the_dedicated_sample_user_can_receive_office_objects() {
    let mut wrong_owner = scope(crate::sample::SAMPLE_BRANCH_ID);
    wrong_owner.user_id = Uuid::from_u128(4);
    wrong_owner.user_str = wrong_owner.user_id.to_string();
    let drive = FixtureDrive::default();
    let error = seed_objects(&wrong_owner, &drive)
        .await
        .expect_err("wrong owner must be refused");
    assert!(error.contains("dedicated sample branch user"), "{error}");
    assert!(drive.objects.lock().expect("lock objects").is_empty());
    assert!(drive.buckets.lock().expect("lock buckets").is_empty());
}

#[tokio::test]
async fn office_manifest_covers_every_file_row_with_real_office_bytes() {
    let sample = scope(crate::sample::SAMPLE_BRANCH_ID);
    let drive = FixtureDrive::default();
    seed_objects(&sample, &drive)
        .await
        .expect("seed sample branch");
    let expected_bucket = bucket(&sample);
    let objects = drive.objects.lock().expect("lock objects");
    let mimes = drive.mimes.lock().expect("lock mimes");
    assert_eq!(objects.len(), 9, "exactly nine Office fixture objects");
    let expected_keys: std::collections::BTreeSet<String> = office_manifest()
        .iter()
        .map(|(path, _)| (expected_bucket.clone(), key(&sample, &format!("/{path}"))))
        .collect::<Vec<_>>()
        .into_iter()
        .map(|(_, key)| key)
        .collect();
    let actual_keys: std::collections::BTreeSet<String> = objects
        .keys()
        .map(|(bucket, key)| {
            assert_eq!(bucket, &expected_bucket, "fixture must use the personal bucket");
            assert!(
                key.starts_with(&format!("users/{}/", sample.user_id)),
                "fixture key must stay under the sample user prefix: {key}"
            );
            assert!(!bucket.starts_with("sample-"), "no branch bucket fixture writes");
            key.clone()
        })
        .collect();
    assert_eq!(actual_keys, expected_keys, "all nine fixture paths are present");
    for (path, expected_mime) in office_manifest() {
        let object_key = (expected_bucket.clone(), key(&sample, &format!("/{path}")));
        let bytes = objects.get(&object_key).expect("missing sample file");
        assert_eq!(super::fixture_size(&format!("/{path}")), Some(bytes.len() as i64));
        assert_eq!(
            mimes.get(&object_key).map(String::as_str),
            Some(expected_mime),
            "MIME type for {path}"
        );
        if path.ends_with(".xlsx") || path.ends_with(".pptx") {
            assert!(
                bytes.starts_with(b"PK\x03\x04"),
                "OOXML package signature for {path}"
            );
        } else if path.ends_with(".md") {
            assert!(bytes.starts_with(b"# "), "markdown heading for {path}");
            assert!(!std::str::from_utf8(bytes)
                .expect("fixture text")
                .trim()
                .is_empty());
        } else {
            assert!(std::str::from_utf8(bytes)
                .expect("fixture text")
                .contains("GB-COLLAB-"), "fixture marker for {path}");
        }
    }
}

#[test]
fn office_metadata_rows_share_the_personal_bucket_and_key_layout() {
    let source = include_str!("office.rs");
    assert!(
        source.contains("scope.branch_id != super::super::SAMPLE_BRANCH_ID || scope.user_id != SAMPLE_USER_ID"),
        "object seeding is restricted to the sample branch and owner"
    );
    assert!(
        source.contains("let file_path = object_key(scope.user_id, spec.path);"),
        "drive_files rows use the personal object key"
    );
    assert!(
        source.matches("let bucket = user_bucket(scope.user_id);").count() >= 3,
        "object, share and star writers all select the personal bucket"
    );
    assert!(
        source.matches("let path = object_key(scope.user_id, spec.path);").count() >= 2,
        "share and star writers use the personal object key"
    );
    assert!(
        !source.contains("sample-{}.gborg") && !source.contains("sample-{suffix}.gborg"),
        "Office fixtures never write to a branch bucket"
    );
    assert!(source.contains("\"INSERT INTO drive_shares"));
    assert!(source.contains("\"INSERT INTO drive_starred"));
}
