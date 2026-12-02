use super::*;
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Default)]
struct MemDrive(Mutex<HashMap<String, Vec<u8>>>);

#[async_trait]
impl DriveOps for MemDrive {
    async fn put_object(
        &self,
        _bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        self.0.lock().unwrap().insert(key.to_string(), body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.0
            .lock()
            .unwrap()
            .get(key)
            .cloned()
            .ok_or_else(|| format!("no such object {key}"))
    }

    async fn list_objects(&self, _bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        let map = self.0.lock().unwrap();
        let mut keys: Vec<String> = map
            .keys()
            .filter(|k| k.starts_with(prefix))
            .cloned()
            .collect();
        keys.sort();
        Ok(keys)
    }

    async fn delete_object(&self, _bucket: &str, key: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

fn sample_sheet(owner: &str) -> Spreadsheet {
    let mut acl = HashMap::new();
    acl.insert("alice".to_string(), "edit".to_string());
    Spreadsheet {
        id: "s1".to_string(),
        name: "Report".to_string(),
        owner_id: owner.to_string(),
        worksheets: vec![crate::types::Worksheet::default()],
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        named_ranges: None,
        external_links: None,
        source_bucket: None,
        source_path: None,
        source_bytes: None,
        acl,
    }
}

#[tokio::test]
async fn save_writes_sidecar_and_list_uses_it() {
    let drive = Arc::new(MemDrive::default());
    let state = SheetState {
        drive: Some(drive.clone()),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    };
    let sheet = sample_sheet("alice");
    save_sheet_to_drive(&state, "alice", &sheet).await.unwrap();

    {
        let map = drive.0.lock().unwrap();
        let meta_key: Vec<&String> = map.keys().filter(|k| k.ends_with(".meta.json")).collect();
        assert_eq!(meta_key.len(), 1, "save writes exactly one sidecar");
        let meta: SpreadsheetMetadata =
            serde_json::from_slice(&map[meta_key[0]]).expect("sidecar parses");
        assert_eq!(meta.id, "s1");
        assert_eq!(meta.worksheet_count, 1);
        assert_eq!(meta.acl.get("alice").map(String::as_str), Some("edit"));
    }

    let listed = list_sheets_from_drive(&state, "alice").await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "Report");
}

#[tokio::test]
async fn list_loads_legacy_documents_without_sidecar() {
    let drive = Arc::new(MemDrive::default());
    let state = SheetState {
        drive: Some(drive.clone()),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    };
    let sheet = sample_sheet("alice");
    let path = format!("{}/{}.json", get_user_sheets_path("alice"), sheet.id);
    let content = serde_json::to_string(&sheet).unwrap();
    drive
        .put_object("gbo", &path, content.into_bytes(), "application/json")
        .await
        .unwrap();

    let listed = list_sheets_from_drive(&state, "alice").await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "Report");
}

#[tokio::test]
async fn delete_removes_sidecar() {
    let drive = Arc::new(MemDrive::default());
    let state = SheetState {
        drive: Some(drive.clone()),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    };
    let sheet = sample_sheet("alice");
    save_sheet_to_drive(&state, "alice", &sheet).await.unwrap();
    delete_sheet_from_drive(&state, "alice", "s1")
        .await
        .unwrap();
    let map = drive.0.lock().unwrap();
    assert!(map.is_empty(), "delete clears json, sidecar and xlsx");
}

fn sheet_with(id: &str, name: &str, updated_at: chrono::DateTime<chrono::Utc>) -> Spreadsheet {
    let mut sheet = sample_sheet("alice");
    sheet.id = id.to_string();
    sheet.name = name.to_string();
    sheet.updated_at = updated_at;
    sheet
}

#[tokio::test]
async fn delete_reports_not_found_when_the_workbook_is_absent() {
    let drive = Arc::new(MemDrive::default());
    let state = SheetState {
        drive: Some(drive.clone()),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    };

    match delete_sheet_from_drive(&state, "alice", "missing").await {
        Ok(()) => panic!("a delete of a missing workbook must not report success"),
        Err(e) => assert_eq!(e, SHEET_NOT_FOUND),
    }
    assert!(drive.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_deleted_workbook_is_gone_for_reload_and_current() {
    let drive = Arc::new(MemDrive::default());
    let state = SheetState {
        drive: Some(drive.clone()),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    };
    let now = chrono::Utc::now();
    let older = sheet_with("s1", "Older", now - chrono::Duration::minutes(5));
    let newer = sheet_with("s2", "Newest", now);
    save_sheet_to_drive(&state, "alice", &older).await.unwrap();
    save_sheet_to_drive(&state, "alice", &newer).await.unwrap();
    assert_eq!(resolve_sheet_id(&state, "alice", "current").await, "s2");

    // A live, dirty session must not resurrect the workbook after the delete.
    let live = state
        .sessions
        .get_or_load(&state, "alice", "s2")
        .await
        .expect("s2 loads");
    live.sheet.write().await.name = "Edited in memory".to_string();
    state
        .sessions
        .record(&live, &state, "alice", "cell", serde_json::json!({}));
    assert!(
        live.is_dirty(),
        "the session is mid-save when delete arrives"
    );

    state.sessions.close("s2").await;
    delete_sheet_from_drive(&state, "alice", "s2")
        .await
        .unwrap();
    drop(live);

    assert!(
        load_sheet_by_id(&state, "alice", "s2").await.is_err(),
        "a deleted workbook must not load again"
    );
    assert_eq!(
        resolve_sheet_id(&state, "alice", "current").await,
        "s1",
        "current must skip the deleted workbook"
    );
    let listed = list_sheets_from_drive(&state, "alice").await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, "s1");

    delete_sheet_from_drive(&state, "alice", "s1")
        .await
        .unwrap();
    assert_eq!(
        resolve_sheet_id(&state, "alice", "current").await,
        "",
        "no workbook is left to resolve as current"
    );
}

/// A Drive whose objects never disappear (a save keeps resurrecting them) and
/// which counts delete requests, so the retry cap is observable.
#[derive(Default)]
struct StubbornDrive {
    inner: MemDrive,
    attempts: std::sync::atomic::AtomicUsize,
}

#[async_trait]
impl DriveOps for StubbornDrive {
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

    async fn delete_object(&self, _bucket: &str, _key: &str) -> Result<(), String> {
        self.attempts
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
}

/// A Drive that swallows the first delete of each key and honours the rest,
/// like a transient S3 failure the retry pass has to recover from.
#[derive(Default)]
struct FlakyDrive {
    inner: MemDrive,
    swallowed: Mutex<Vec<String>>,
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
        let first = {
            let mut swallowed = self.swallowed.lock().unwrap();
            if swallowed.iter().any(|seen| seen == key) {
                false
            } else {
                swallowed.push(key.to_string());
                true
            }
        };
        if first {
            return Ok(());
        }
        self.inner.delete_object(bucket, key).await
    }
}

fn test_state(drive: Arc<dyn DriveOps>) -> SheetState {
    SheetState {
        drive: Some(drive),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    }
}

#[tokio::test]
async fn delete_retries_are_capped_and_never_report_success() {
    let drive = Arc::new(StubbornDrive::default());
    let state = test_state(drive.clone());
    save_sheet_to_drive(&state, "alice", &sample_sheet("alice"))
        .await
        .unwrap();

    match delete_sheet_from_drive(&state, "alice", "s1").await {
        Ok(()) => panic!("a workbook that survives the delete must not report success"),
        Err(e) => assert!(e.contains("still present"), "unexpected error: {e}"),
    }

    // Two passes over the three canonical keys: bounded, not an endless loop.
    let attempts = drive.attempts.load(std::sync::atomic::Ordering::SeqCst);
    assert!(
        attempts <= 2 * 3,
        "delete issued {attempts} requests for 3 objects; retries must be capped"
    );
    assert_eq!(
        list_sheets_from_drive(&state, "alice").await.unwrap().len(),
        1,
        "the surviving workbook stays listed"
    );
}

#[tokio::test]
async fn delete_recovers_when_the_retry_pass_removes_the_object() {
    let drive = Arc::new(FlakyDrive::default());
    let state = test_state(drive.clone());
    save_sheet_to_drive(&state, "alice", &sample_sheet("alice"))
        .await
        .unwrap();

    delete_sheet_from_drive(&state, "alice", "s1")
        .await
        .expect("the retry pass removes what the first delete swallowed");
    assert!(
        drive.inner.0.lock().unwrap().is_empty(),
        "the verification pass ran after the retry deleted the objects"
    );
}

/// A Drive with Drive-like latency on the delete round-trip, so a sequential
/// implementation shows up as the sum of every object instead of one batch.
struct SlowDrive {
    inner: MemDrive,
}

#[async_trait]
impl DriveOps for SlowDrive {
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
        tokio::time::sleep(SLOW_DELETE).await;
        self.inner.delete_object(bucket, key).await
    }
}

/// One slow delete round-trip. Six of them sequentially (the pre-#3052 two
/// passes over three keys) would take six times this; the batch takes one.
const SLOW_DELETE: std::time::Duration = std::time::Duration::from_millis(150);

#[tokio::test]
async fn delete_issues_the_object_deletes_concurrently() {
    let drive = Arc::new(SlowDrive {
        inner: MemDrive::default(),
    });
    let state = test_state(drive.clone());
    save_sheet_to_drive(&state, "alice", &sample_sheet("alice"))
        .await
        .unwrap();

    let started = std::time::Instant::now();
    delete_sheet_from_drive(&state, "alice", "s1")
        .await
        .expect("the workbook is gone");
    let elapsed = started.elapsed();

    assert!(
        elapsed < SLOW_DELETE * 3,
        "delete took {elapsed:?}; the objects were not deleted in parallel"
    );
}

#[tokio::test]
async fn listing_skips_objects_that_are_not_workbooks() {
    let drive = Arc::new(MemDrive::default());
    let state = SheetState {
        drive: Some(drive.clone()),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    };
    save_sheet_to_drive(&state, "alice", &sample_sheet("alice"))
        .await
        .unwrap();
    let stray = format!("{}/notes.json", get_user_sheets_path("alice"));
    drive
        .put_object(
            "gbo",
            &stray,
            br#"{"kind":"note"}"#.to_vec(),
            "application/json",
        )
        .await
        .unwrap();

    let listed = list_sheets_from_drive(&state, "alice").await.unwrap();
    assert_eq!(listed.len(), 1, "only the real workbook is listed");
    assert_eq!(listed[0].id, "s1");
}
