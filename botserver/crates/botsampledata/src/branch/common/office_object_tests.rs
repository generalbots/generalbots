use super::*;
use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveRepository,
};
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Debug, Default)]
struct FixtureDrive {
    objects: Mutex<BTreeMap<(String, String), Vec<u8>>>,
    fail_once: Mutex<Option<(String, String)>>,
}

impl DriveRepository for FixtureDrive {
    fn create_bucket_if_not_exists(&self, _: &str) -> BoxFutureUnit {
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
        _: Option<&str>,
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
    assert!(seed_objects(&wrong_owner, &drive).await.is_err());
    assert!(drive.objects.lock().expect("lock objects").is_empty());
}

#[tokio::test]
async fn office_manifest_covers_every_file_row_with_real_office_bytes() {
    let sample = scope(crate::sample::SAMPLE_BRANCH_ID);
    let drive = FixtureDrive::default();
    seed_objects(&sample, &drive)
        .await
        .expect("seed sample branch");
    let objects = drive.objects.lock().expect("lock objects");
    for path in [
        "docs/GB-COLLAB-DOCS-001.md",
        "sheets/GB-COLLAB-SHEET-001.xlsx",
        "slides/GB-COLLAB-SLIDES-001.pptx",
        "drive/GB-COLLAB-DRIVE-001.txt",
        "drive/GB-COLLAB-DRIVE-EDIT-001.txt",
        "docs/Sample Project Brief.md",
        "sheets/Sample Tracker.xlsx",
        "slides/Sample Recap.pptx",
        "papers/Sample Meeting Note.md",
    ] {
        let object_key = (bucket(&sample), key(&sample, &format!("/{path}")));
        let bytes = objects.get(&object_key).expect("missing sample file");
        if path.ends_with(".xlsx") || path.ends_with(".pptx") {
            assert!(bytes.starts_with(b"PK"), "{path}");
        } else {
            assert!(!std::str::from_utf8(bytes)
                .expect("fixture text")
                .trim()
                .is_empty());
        }
    }
}
