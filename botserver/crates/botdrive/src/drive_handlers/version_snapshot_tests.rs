//! Snapshot failure/success paths for the replace contract (#3762).
//!
//! `snapshot_before_write` is exercised against an in-memory Drive so the
//! failure modes are real: an existing file is only replaced when its previous
//! revision reached history, and a transient storage error is never mistaken
//! for a new object.

use super::*;
use botlib::traits::{
    BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
    BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveListResult, DriveObjectInfo,
    DriveRepository,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

const BUCKET: &str = "acme.gbai";
const KEY: &str = "users/u-1/docs/a.txt";
const UID: &str = "u-1";

fn scope() -> FileScope {
    FileScope::User
}

fn missing_key_error() -> String {
    format!("S3 GET failed with status 404 Not Found for {BUCKET}/{KEY}: NoSuchKey")
}

fn transient_error() -> String {
    format!("S3 GET failed with status 503 Service Unavailable for {BUCKET}/{KEY}: busy")
}

/// In-memory `DriveRepository` that can fail a read or a history copy on
/// demand. Every mutation is recorded, so a test can prove that a refused
/// replace never reached the live key.
#[derive(Debug, Clone, Default)]
struct FakeDrive {
    objects: std::sync::Arc<Mutex<HashMap<String, Vec<u8>>>>,
    read_fails: std::sync::Arc<AtomicBool>,
    copy_fails: std::sync::Arc<AtomicBool>,
}

impl FakeDrive {
    fn with_object(key: &str, bytes: &[u8]) -> Self {
        let drive = Self::default();
        if let Ok(mut objects) = drive.objects.lock() {
            objects.insert(key.to_string(), bytes.to_vec());
        }
        drive
    }

    fn fail_reads(&self) {
        self.read_fails.store(true, Ordering::SeqCst);
    }

    fn fail_copies(&self) {
        self.copy_fails.store(true, Ordering::SeqCst);
    }

    fn allow_copies(&self) {
        self.copy_fails.store(false, Ordering::SeqCst);
    }

    fn object(&self, key: &str) -> Option<Vec<u8>> {
        let Ok(objects) = self.objects.lock() else {
            return None;
        };
        objects.get(key).cloned()
    }

    fn version_keys(&self) -> Vec<String> {
        let Ok(objects) = self.objects.lock() else {
            return Vec::new();
        };
        let mut keys: Vec<String> = objects
            .keys()
            .filter(|key| key.starts_with(".versions/"))
            .cloned()
            .collect();
        keys.sort();
        keys
    }
}

impl DriveRepository for FakeDrive {
    fn put_object(
        &self,
        _bucket: &str,
        key: &str,
        data: Vec<u8>,
        _content_type: Option<&str>,
    ) -> BoxFutureUnit {
        let drive = self.clone();
        let key = key.to_string();
        Box::pin(async move {
            let Ok(mut objects) = drive.objects.lock() else {
                return Err("fake drive poisoned".to_string());
            };
            objects.insert(key, data);
            Ok(())
        })
    }

    fn get_object(&self, _bucket: &str, key: &str) -> BoxFutureVecU8 {
        let drive = self.clone();
        let key = key.to_string();
        Box::pin(async move {
            if drive.read_fails.load(Ordering::SeqCst) {
                return Err(transient_error());
            }
            let Ok(objects) = drive.objects.lock() else {
                return Err("fake drive poisoned".to_string());
            };
            objects.get(&key).cloned().ok_or_else(missing_key_error)
        })
    }

    fn delete_object(&self, _bucket: &str, key: &str) -> BoxFutureUnit {
        let drive = self.clone();
        let key = key.to_string();
        Box::pin(async move {
            let Ok(mut objects) = drive.objects.lock() else {
                return Err("fake drive poisoned".to_string());
            };
            objects.remove(&key);
            Ok(())
        })
    }

    fn copy_object(&self, _bucket: &str, from_key: &str, to_key: &str) -> BoxFutureUnit {
        let drive = self.clone();
        let from_key = from_key.to_string();
        let to_key = to_key.to_string();
        Box::pin(async move {
            if drive.copy_fails.load(Ordering::SeqCst) {
                return Err("S3 PUT failed with status 503 Service Unavailable: busy".to_string());
            }
            let Ok(mut objects) = drive.objects.lock() else {
                return Err("fake drive poisoned".to_string());
            };
            let Some(bytes) = objects.get(&from_key).cloned() else {
                return Err(missing_key_error());
            };
            objects.insert(to_key, bytes);
            Ok(())
        })
    }

    fn list_objects(&self, _bucket: &str, prefix: Option<&str>) -> BoxFutureVecString {
        let drive = self.clone();
        let prefix = prefix.map(String::from);
        Box::pin(async move {
            let Ok(objects) = drive.objects.lock() else {
                return Err("fake drive poisoned".to_string());
            };
            let mut keys: Vec<String> = objects
                .keys()
                .filter(|key| match &prefix {
                    Some(prefix) => key.starts_with(prefix),
                    None => true,
                })
                .cloned()
                .collect();
            keys.sort();
            Ok(keys)
        })
    }

    fn list_objects_with_metadata(
        &self,
        _bucket: &str,
        prefix: Option<&str>,
    ) -> BoxFutureVecDriveObject {
        let drive = self.clone();
        let prefix = prefix.map(String::from);
        Box::pin(async move {
            let Ok(objects) = drive.objects.lock() else {
                return Err("fake drive poisoned".to_string());
            };
            let mut infos: Vec<DriveObjectInfo> = objects
                .iter()
                .filter(|(key, _)| match &prefix {
                    Some(prefix) => key.starts_with(prefix),
                    None => true,
                })
                .map(|(key, bytes)| DriveObjectInfo {
                    key: key.clone(),
                    etag: None,
                    size: bytes.len() as u64,
                })
                .collect();
            infos.sort_by(|a, b| a.key.cmp(&b.key));
            Ok(infos)
        })
    }

    fn list_common_prefixes(&self, _bucket: &str, _delimiter: &str) -> BoxFutureVecString {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn list_all_buckets(&self) -> BoxFutureVecString {
        Box::pin(async { Ok(vec![BUCKET.to_string()]) })
    }

    fn object_exists(&self, _bucket: &str, key: &str) -> BoxFutureBool {
        let drive = self.clone();
        let key = key.to_string();
        Box::pin(async move {
            let Ok(objects) = drive.objects.lock() else {
                return Err("fake drive poisoned".to_string());
            };
            Ok(objects.contains_key(&key))
        })
    }

    fn get_object_metadata(&self, _bucket: &str, _key: &str) -> BoxFutureOptionDriveMeta {
        Box::pin(async { Ok(None) })
    }

    fn create_bucket_if_not_exists(&self, _bucket: &str) -> BoxFutureUnit {
        Box::pin(async { Ok(()) })
    }

    fn delete_objects(&self, _bucket: &str, keys: Vec<String>) -> BoxFutureUnit {
        let drive = self.clone();
        Box::pin(async move {
            let Ok(mut objects) = drive.objects.lock() else {
                return Err("fake drive poisoned".to_string());
            };
            for key in keys {
                objects.remove(&key);
            }
            Ok(())
        })
    }

    fn head_bucket(&self, _bucket: &str) -> BoxFutureBool {
        Box::pin(async { Ok(true) })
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
        Box::pin(async { Err("fake drive upload_file unused".to_string()) })
    }

    fn download_file(&self, _bucket: &str, _key: &str, _file_path: &str) -> BoxFutureUnit {
        Box::pin(async { Err("fake drive download_file unused".to_string()) })
    }
}

async fn snapshot(drive: &FakeDrive) -> SnapshotOutcome {
    let repo: Arc<dyn DriveRepository> = Arc::new(drive.clone());
    snapshot_before_write(&repo, BUCKET, KEY, &scope(), UID).await
}

#[tokio::test]
async fn a_successful_snapshot_preserves_the_previous_revision() {
    let drive = FakeDrive::with_object(KEY, b"previous A");
    let outcome = snapshot(&drive).await;
    assert!(
        matches!(&outcome, SnapshotOutcome::Preserved { .. }),
        "expected a preserved revision, got {outcome:?}"
    );
    let SnapshotOutcome::Preserved { version_key, size } = outcome else {
        return;
    };
    assert_eq!(size, 10);
    let prefix = versions_prefix(&scope(), UID, KEY);
    assert!(
        version_key.starts_with(&prefix) && version_key.len() > prefix.len(),
        "revision {version_key:?} must live under {prefix:?}"
    );
    assert_eq!(
        drive.object(&version_key).as_deref(),
        Some(b"previous A".as_slice()),
        "history keeps the exact previous bytes"
    );
    assert_eq!(
        drive.object(KEY).as_deref(),
        Some(b"previous A".as_slice()),
        "the live object keeps its bytes until the caller replaces it"
    );
}

#[tokio::test]
async fn an_empty_previous_revision_is_still_preserved() {
    let drive = FakeDrive::with_object(KEY, b"");
    let outcome = snapshot(&drive).await;
    assert!(
        matches!(&outcome, SnapshotOutcome::Preserved { size: 0, .. }),
        "a zero-byte file is a revision too, got {outcome:?}"
    );
    let versions = drive.version_keys();
    assert_eq!(versions.len(), 1, "the empty revision must reach history");
    assert_eq!(
        drive.object(&versions[0]).as_deref(),
        Some(b"".as_slice()),
        "the preserved revision is empty but present"
    );
}

#[tokio::test]
async fn a_genuine_first_creation_needs_no_revision() {
    let drive = FakeDrive::default();
    let outcome = snapshot(&drive).await;
    assert!(
        matches!(&outcome, SnapshotOutcome::NewObject),
        "a confirmed 404 is a first creation, got {outcome:?}"
    );
    assert!(
        drive.version_keys().is_empty(),
        "a new object writes no history"
    );
}

#[tokio::test]
async fn a_failed_history_copy_returns_unavailable_and_keeps_the_current_bytes() {
    let drive = FakeDrive::with_object(KEY, b"A");
    drive.fail_copies();
    let outcome = snapshot(&drive).await;
    assert!(
        matches!(&outcome, SnapshotOutcome::Unavailable(_)),
        "a failed copy must never look like a new object, got {outcome:?}"
    );
    assert!(
        drive.version_keys().is_empty(),
        "no history entry was promised, so none may be reported"
    );
    assert_eq!(
        drive.object(KEY).as_deref(),
        Some(b"A".as_slice()),
        "the current revision must remain in place"
    );
}

#[tokio::test]
async fn a_transient_read_failure_is_not_a_new_object() {
    let drive = FakeDrive::with_object(KEY, b"A");
    drive.fail_reads();
    let outcome = snapshot(&drive).await;
    assert!(
        matches!(
            &outcome,
            SnapshotOutcome::Unavailable(SnapshotFailure {
                retriable: true,
                ..
            })
        ),
        "a transient read failure is unavailable, not absent, got {outcome:?}"
    );
    assert_eq!(
        drive.object(KEY).as_deref(),
        Some(b"A".as_slice()),
        "a failed read must never clear the live bytes"
    );
}

#[tokio::test]
async fn a_retry_after_the_store_recovers_preserves_the_revision_once() {
    let drive = FakeDrive::with_object(KEY, b"A");
    drive.fail_copies();
    assert!(matches!(
        snapshot(&drive).await,
        SnapshotOutcome::Unavailable(_)
    ));
    drive.allow_copies();
    let outcome = snapshot(&drive).await;
    assert!(
        matches!(&outcome, SnapshotOutcome::Preserved { .. }),
        "the retry must preserve the revision, got {outcome:?}"
    );
    let SnapshotOutcome::Preserved { version_key, .. } = outcome else {
        return;
    };
    assert_eq!(drive.version_keys(), vec![version_key.clone()]);
    assert_eq!(drive.object(&version_key).as_deref(), Some(b"A".as_slice()));
}

#[tokio::test]
async fn a_refused_replace_never_writes_the_new_revision() {
    let drive = FakeDrive::with_object(KEY, b"A");
    drive.fail_copies();
    let repo: Arc<dyn DriveRepository> = Arc::new(drive.clone());
    let guarded =
        require_previous_revision(snapshot_before_write(&repo, BUCKET, KEY, &scope(), UID).await);
    assert!(
        guarded.is_err(),
        "the replace must be refused when history is unavailable"
    );
    // Mirrors the handler contract: the live write only runs after the guard.
    if guarded.is_ok() {
        if let Ok(mut objects) = drive.objects.lock() {
            objects.insert(KEY.to_string(), b"B".to_vec());
        }
    }
    assert_eq!(
        drive.object(KEY).as_deref(),
        Some(b"A".as_slice()),
        "A remains current and B is not saved"
    );
}
