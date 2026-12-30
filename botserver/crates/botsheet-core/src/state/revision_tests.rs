//! #3705 — revision-guarded full-snapshot saves over a shared Drive.
//!
//! Two independent `SheetState`s over the same `MemDrive` model two workers (or
//! two editors) opening one saved workbook. A stale full snapshot must be
//! refused with a typed conflict before any PUT, leaving the newer bytes and
//! revision untouched; a failed write leaves the original recoverable so a
//! retry with the same expected revision succeeds.

use super::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

#[derive(Default)]
struct MemDrive(Mutex<HashMap<String, Vec<u8>>>);

impl MemDrive {
    fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        self.0.lock().ok()?.get(key).cloned()
    }
}

#[async_trait]
impl DriveOps for MemDrive {
    async fn put_object(
        &self,
        _bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| "poisoned".to_string())?
            .insert(key.to_string(), body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.0
            .lock()
            .map_err(|_| "poisoned".to_string())?
            .get(key)
            .cloned()
            .ok_or_else(|| format!("404 no such object {key}"))
    }

    async fn list_objects(&self, _bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        let map = self.0.lock().map_err(|_| "poisoned".to_string())?;
        Ok(map
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect())
    }

    async fn delete_object(&self, _bucket: &str, key: &str) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| "poisoned".to_string())?
            .remove(key);
        Ok(())
    }

    async fn get_object_versioned(
        &self,
        _bucket: &str,
        key: &str,
    ) -> Result<StoredSheetObject, String> {
        let bytes = self.get_object(_bucket, key).await?;
        let digest = sheet_content_digest(&bytes);
        Ok(StoredSheetObject {
            bytes,
            version: SheetObjectVersion {
                digest: Some(digest),
                ..Default::default()
            },
        })
    }

    async fn put_object_if_match(
        &self,
        _bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
        expected: Option<&SheetObjectVersion>,
    ) -> Result<SheetObjectVersion, ConditionalSheetWriteError> {
        let mut map = self.0.lock().map_err(|_| "poisoned".to_string())?;
        let current = map.get(key).map(|bytes| SheetObjectVersion {
            digest: Some(sheet_content_digest(bytes)),
            ..Default::default()
        });
        match expected {
            None => {
                if let Some(current) = current {
                    return Err(ConditionalSheetWriteError::Conflict { current });
                }
            }
            Some(expected) if !expected.is_known() => {
                return Err(ConditionalSheetWriteError::MissingPrecondition);
            }
            Some(expected) => match &current {
                Some(current) if expected.matches(current) => {}
                Some(current) => {
                    return Err(ConditionalSheetWriteError::Conflict {
                        current: current.clone(),
                    });
                }
                None => {
                    return Err(ConditionalSheetWriteError::Conflict {
                        current: SheetObjectVersion::default(),
                    });
                }
            },
        }
        let digest = sheet_content_digest(&body);
        map.insert(key.to_string(), body);
        Ok(SheetObjectVersion {
            digest: Some(digest),
            ..Default::default()
        })
    }
}

fn state_for(drive: Arc<dyn DriveOps>) -> SheetState {
    SheetState {
        drive: Some(drive),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    }
}

fn sample_sheet() -> Spreadsheet {
    Spreadsheet {
        id: "s1".to_string(),
        name: "Base".to_string(),
        owner_id: "alice".to_string(),
        worksheets: vec![crate::types::Worksheet::default()],
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        named_ranges: None,
        external_links: None,
        source_bucket: None,
        source_path: None,
        source_bytes: None,
        acl: HashMap::new(),
    }
}

fn workbook_key() -> String {
    format!("{}/s1.json", get_user_sheets_path("alice"))
}

#[tokio::test]
async fn stale_full_snapshot_is_refused_and_the_newer_revision_stays_intact() {
    let drive = Arc::new(MemDrive::default());
    let state_a = state_for(drive.clone());
    let state_b = state_for(drive.clone());
    save_sheet_to_drive_guarded(
        &state_a,
        "alice",
        &sample_sheet(),
        SheetWritePrecondition::CreateOnly,
    )
    .await
    .expect("initial workbook is created");

    let (mut editor_a, version_a) = load_sheet_by_id_versioned(&state_a, "alice", "s1")
        .await
        .expect("editor A loads the base revision");
    let (mut editor_b, version_b) = load_sheet_by_id_versioned(&state_b, "alice", "s1")
        .await
        .expect("editor B loads the same base revision");
    assert_eq!(version_a, version_b, "both editors opened the same revision");

    editor_b.name = "Newer".to_string();
    let (_, newer_version) = save_sheet_to_drive_guarded(
        &state_b,
        "alice",
        &editor_b,
        SheetWritePrecondition::Match(version_b),
    )
    .await
    .expect("the first save wins");
    let newer_bytes = drive.bytes(&workbook_key()).expect("newer bytes are stored");

    editor_a.name = "Stale".to_string();
    let error = save_sheet_to_drive_guarded(
        &state_a,
        "alice",
        &editor_a,
        SheetWritePrecondition::Match(version_a),
    )
    .await
    .expect_err("a stale snapshot must be refused");
    assert!(
        matches!(error, SheetWriteError::Conflict { .. }),
        "expected a typed conflict, got {error:?}"
    );
    assert_eq!(
        drive.bytes(&workbook_key()),
        Some(newer_bytes),
        "the stale save must not alter the newer bytes"
    );
    let (stored, stored_version) = load_sheet_by_id_versioned(&state_a, "alice", "s1")
        .await
        .expect("the newer workbook still loads");
    assert_eq!(stored.name, "Newer");
    assert_eq!(
        stored_version, newer_version,
        "the stale save must not change the stored revision"
    );

    // A client that reloads the newer revision can retry successfully.
    let (mut retry, retry_version) = load_sheet_by_id_versioned(&state_a, "alice", "s1")
        .await
        .expect("reloaded");
    retry.name = "Retried".to_string();
    save_sheet_to_drive_guarded(
        &state_a,
        "alice",
        &retry,
        SheetWritePrecondition::Match(retry_version),
    )
    .await
    .expect("retrying against the current revision succeeds");
    let (stored, _) = load_sheet_by_id_versioned(&state_a, "alice", "s1")
        .await
        .expect("retry persisted");
    assert_eq!(stored.name, "Retried");
}

#[derive(Default)]
struct FlakyDrive {
    inner: MemDrive,
    fail_next_put: AtomicBool,
}

#[async_trait]
impl DriveOps for FlakyDrive {
    async fn put_object(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        content_type: &str,
    ) -> Result<(), String> {
        self.inner.put_object(bucket, key, body, content_type).await
    }

    async fn get_object(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.inner.get_object(bucket, key).await
    }

    async fn list_objects(&self, bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        self.inner.list_objects(bucket, prefix).await
    }

    async fn delete_object(&self, bucket: &str, key: &str) -> Result<(), String> {
        self.inner.delete_object(bucket, key).await
    }

    async fn get_object_versioned(
        &self,
        bucket: &str,
        key: &str,
    ) -> Result<StoredSheetObject, String> {
        self.inner.get_object_versioned(bucket, key).await
    }

    async fn put_object_if_match(
        &self,
        bucket: &str,
        key: &str,
        body: Vec<u8>,
        content_type: &str,
        expected: Option<&SheetObjectVersion>,
    ) -> Result<SheetObjectVersion, ConditionalSheetWriteError> {
        if self.fail_next_put.swap(false, Ordering::SeqCst) {
            return Err(ConditionalSheetWriteError::Failed(
                "simulated storage timeout".to_string(),
            ));
        }
        self.inner
            .put_object_if_match(bucket, key, body, content_type, expected)
            .await
    }
}

#[tokio::test]
async fn persist_failure_keeps_the_original_and_same_revision_retry_succeeds() {
    let drive = Arc::new(FlakyDrive::default());
    let state = state_for(drive.clone());
    save_sheet_to_drive_guarded(
        &state,
        "alice",
        &sample_sheet(),
        SheetWritePrecondition::CreateOnly,
    )
    .await
    .expect("initial workbook is created");
    let original_bytes = drive
        .inner
        .bytes(&workbook_key())
        .expect("initial bytes are stored");
    let (mut sheet, version) = load_sheet_by_id_versioned(&state, "alice", "s1")
        .await
        .expect("loaded");
    sheet.name = "Edited".to_string();

    drive.fail_next_put.store(true, Ordering::SeqCst);
    let error = save_sheet_to_drive_guarded(
        &state,
        "alice",
        &sheet,
        SheetWritePrecondition::Match(version.clone()),
    )
    .await
    .expect_err("the failed PUT must surface");
    assert!(
        matches!(error, SheetWriteError::Storage(_)),
        "a storage failure is not a conflict: {error:?}"
    );
    assert_eq!(
        drive.inner.bytes(&workbook_key()),
        Some(original_bytes),
        "a failed write must leave the original workbook intact"
    );
    let (_, unchanged_version) = load_sheet_by_id_versioned(&state, "alice", "s1")
        .await
        .expect("original still loads");
    assert_eq!(
        unchanged_version, version,
        "a failed write must not advance the stored revision"
    );

    save_sheet_to_drive_guarded(
        &state,
        "alice",
        &sheet,
        SheetWritePrecondition::Match(version),
    )
    .await
    .expect("retrying with the same expected revision succeeds after no write landed");
    let (stored, _) = load_sheet_by_id_versioned(&state, "alice", "s1")
        .await
        .expect("retry persisted");
    assert_eq!(stored.name, "Edited");
}
