//! #3705 — session-level revision and single-flight coverage.
//!
//! * concurrent cold `get_or_load` calls coalesce into one Drive read;
//! * two sessions (or workers) over one shared Drive cannot overwrite a newer
//!   revision, and the stale persist returns a typed conflict before PUT;
//! * closing a workbook while a persist is in flight leaves the stored
//!   workbook recoverable (no write lands after the close check).

use super::*;
use crate::state::{
    load_sheet_by_id_versioned, save_sheet_to_drive_guarded, sheet_content_digest,
    ConditionalSheetWriteError, DriveOps, SheetObjectVersion, SheetState, SheetWriteError,
    SheetWritePrecondition, StoredSheetObject,
};
use crate::types::{Spreadsheet, Worksheet};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

#[derive(Default)]
struct MemDrive(Mutex<HashMap<String, Vec<u8>>>);

impl MemDrive {
    fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        self.0.lock().ok()?.get(key).cloned()
    }
}

#[async_trait::async_trait]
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

/// Wraps a `MemDrive`, counting workbook reads and optionally pausing the
/// first read of one chosen key until the test releases it.
struct GatedDrive {
    inner: MemDrive,
    gated_key: Mutex<Option<String>>,
    entered: tokio::sync::Notify,
    release: tokio::sync::Notify,
    workbook_reads: AtomicUsize,
}

impl Default for GatedDrive {
    fn default() -> Self {
        Self {
            inner: MemDrive::default(),
            gated_key: Mutex::new(None),
            entered: tokio::sync::Notify::new(),
            release: tokio::sync::Notify::new(),
            workbook_reads: AtomicUsize::new(0),
        }
    }
}

impl GatedDrive {
    fn gate(&self, key: &str) {
        if let Ok(mut slot) = self.gated_key.lock() {
            *slot = Some(key.to_string());
        }
    }

    async fn maybe_block(&self, key: &str) {
        let should_block = match self.gated_key.lock() {
            Ok(mut slot) if slot.as_deref() == Some(key) => {
                *slot = None;
                true
            }
            _ => false,
        };
        if should_block {
            self.entered.notify_one();
            self.release.notified().await;
        }
    }
}

#[async_trait::async_trait]
impl DriveOps for GatedDrive {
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
        self.maybe_block(key).await;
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
        if key.ends_with(".json") && !key.ends_with(".ops.json") && !key.ends_with(".meta.json") {
            self.workbook_reads.fetch_add(1, Ordering::SeqCst);
        }
        self.maybe_block(key).await;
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
        self.inner
            .put_object_if_match(bucket, key, body, content_type, expected)
            .await
    }
}

fn sheet(owner: &str) -> Spreadsheet {
    Spreadsheet {
        id: "s1".to_string(),
        name: "Report".to_string(),
        owner_id: owner.to_string(),
        worksheets: vec![Worksheet::default()],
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

fn state_for(drive: Arc<dyn DriveOps>) -> SheetState {
    SheetState {
        drive: Some(drive),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    }
}

fn workbook_key() -> String {
    format!("{}/s1.json", crate::state::get_user_sheets_path("u-alice"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn simultaneous_cold_opens_load_once_and_share_one_session() {
    let drive = Arc::new(GatedDrive::default());
    let state = Arc::new(state_for(drive.clone()));
    let initial = sheet("u-alice");
    drive
        .put_object(
            "gbo",
            &workbook_key(),
            serde_json::to_vec(&initial).expect("serializes"),
            "application/json",
        )
        .await
        .expect("seed workbook");
    drive.gate(&workbook_key());

    let state_a = state.clone();
    let first = tokio::spawn(async move {
        state_a
            .sessions
            .get_or_load(&state_a, "u-alice", "s1")
            .await
    });
    drive.entered.notified().await;

    let state_b = state.clone();
    let second = tokio::spawn(async move {
        state_b
            .sessions
            .get_or_load(&state_b, "u-alice", "s1")
            .await
    });
    tokio::time::sleep(std::time::Duration::from_millis(60)).await;
    assert_eq!(
        drive.workbook_reads.load(Ordering::SeqCst),
        1,
        "the second cold open must wait instead of loading a second copy"
    );
    drive.release.notify_one();

    let first = first.await.expect("task joins").expect("first load");
    let second = second.await.expect("task joins").expect("second load");
    assert!(Arc::ptr_eq(&first, &second), "both callers share one session");
    assert_eq!(
        drive.workbook_reads.load(Ordering::SeqCst),
        1,
        "one workbook read/materialisation served both callers"
    );
}

#[tokio::test]
async fn stale_session_persist_returns_typed_conflict_and_keeps_newer_workbook() {
    let drive = Arc::new(MemDrive::default());
    let writer = state_for(drive.clone());
    let stale_state = state_for(drive.clone());
    save_sheet_to_drive_guarded(
        &writer,
        "u-alice",
        &sheet("u-alice"),
        SheetWritePrecondition::CreateOnly,
    )
    .await
    .expect("seed workbook");

    let stale = stale_state
        .sessions
        .get_or_load(&stale_state, "u-alice", "s1")
        .await
        .expect("stale worker opens the workbook");
    let live_writer = writer
        .sessions
        .get_or_load(&writer, "u-alice", "s1")
        .await
        .expect("writer opens the same workbook");
    // Both sessions accept one operation (same seq, same base revision).
    stale.record_op("u-alice", "sheet_mutation", serde_json::json!({}));
    live_writer.record_op("u-alice", "sheet_mutation", serde_json::json!({}));
    {
        let mut newer = live_writer.sheet.write().await;
        newer.name = "Newer".to_string();
    }
    live_writer
        .persist_now(&writer)
        .await
        .expect("first session persist wins");
    let newer_bytes = drive.bytes(&workbook_key()).expect("newer bytes stored");

    {
        let mut stale_sheet = stale.sheet.write().await;
        stale_sheet.name = "Stale session".to_string();
    }
    let error = stale
        .persist_now_typed(&stale_state)
        .await
        .expect_err("the stale session must be refused");
    assert!(
        matches!(error, SheetWriteError::Conflict { .. }),
        "expected a typed conflict, got {error:?}"
    );
    assert_eq!(
        drive.bytes(&workbook_key()),
        Some(newer_bytes),
        "the refused session persist must not alter newer bytes"
    );
    let (stored, _) = load_sheet_by_id_versioned(&writer, "u-alice", "s1")
        .await
        .expect("newer workbook still loads");
    assert_eq!(stored.name, "Newer");
}

#[tokio::test]
async fn close_during_in_flight_persist_leaves_the_original_workbook_intact() {
    let drive = Arc::new(GatedDrive::default());
    let state = state_for(drive.clone());
    let initial = sheet("u-alice");
    drive
        .put_object(
            "gbo",
            &workbook_key(),
            serde_json::to_vec(&initial).expect("serializes"),
            "application/json",
        )
        .await
        .expect("seed workbook");
    let original = drive.bytes(&workbook_key()).expect("seeded");
    let session = state
        .sessions
        .get_or_load(&state, "u-alice", "s1")
        .await
        .expect("loaded");
    {
        let mut sheet = session.sheet.write().await;
        sheet.name = "Should not persist ".to_string();
    }
    let ops_key = format!(
        "{}/s1.ops.json",
        crate::state::get_user_sheets_path("u-alice")
    );
    drive.gate(&ops_key);

    let persist_state = state.clone();
    let persist_session = Arc::clone(&session);
    let task = tokio::spawn(async move {
        persist_session.persist_now_typed(&persist_state).await
    });
    drive.entered.notified().await;
    state.sessions.close("s1").await;
    drive.release.notify_one();

    let result = task.await.expect("task joins");
    assert!(
        result.is_ok(),
        "closing must skip the in-flight persist cleanly: {result:?}"
    );
    assert_eq!(
        drive.bytes(&workbook_key()),
        Some(original),
        "a persist closed before its write must leave the original workbook intact"
    );
}
