//! #3272 — the save-back state machine: awaited success, typed failure with a
//! durable model and a scheduled retry, retry success, exhausted budget, and no
//! stale write when two saves race.

#![cfg(feature = "xlsx")]

use super::*;
use botsheet_core::sessions::SessionStore;
use botsheet_core::state::{DriveOps, SaveBackCode, SaveBackState, SheetState};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const TARGET: &str = "users/alice/drive/budget.xlsx";
const WORKING_COPY: &str = "users/alice/sheets/s1.json";
const MARKER: &str = "users/alice/sheets/s1.pending-write";

#[derive(Default)]
struct TestDrive {
    objects: Mutex<HashMap<String, Vec<u8>>>,
    /// Keys that `put_object` touched, in order.
    puts: Mutex<Vec<String>>,
    /// Remaining forced failures per key.
    failures: Mutex<HashMap<String, u32>>,
    in_flight: AtomicUsize,
    max_in_flight: AtomicUsize,
}

impl TestDrive {
    fn fail(&self, key: &str, times: u32) {
        lock(&self.failures).insert(key.to_string(), times);
    }

    fn puts_of(&self, key: &str) -> usize {
        lock(&self.puts).iter().filter(|seen| *seen == key).count()
    }

    fn has(&self, key: &str) -> bool {
        lock(&self.objects).contains_key(key)
    }

    fn max_parallel_puts(&self) -> usize {
        self.max_in_flight.load(Ordering::SeqCst)
    }
}

#[async_trait::async_trait]
impl DriveOps for TestDrive {
    async fn put_object(
        &self,
        _bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        // Only the opened file is tracked: the JSON/meta writes are not the
        // write-back under test.
        let tracked = key == TARGET;
        if tracked {
            let now = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_in_flight.fetch_max(now, Ordering::SeqCst);
        }
        // Yield so two concurrent callers can actually overlap.
        tokio::task::yield_now().await;
        lock(&self.puts).push(key.to_string());
        let forced = {
            let mut failures = lock(&self.failures);
            match failures.get_mut(key) {
                Some(remaining) if *remaining > 0 => {
                    *remaining -= 1;
                    true
                }
                _ => false,
            }
        };
        if tracked {
            self.in_flight.fetch_sub(1, Ordering::SeqCst);
        }
        if forced {
            return Err("simulated storage failure".to_string());
        }
        lock(&self.objects).insert(key.to_string(), body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        lock(&self.objects)
            .get(key)
            .cloned()
            .ok_or_else(|| format!("no such object {key}"))
    }

    async fn list_objects(&self, _bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        let mut keys: Vec<String> = lock(&self.objects)
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect();
        keys.sort();
        Ok(keys)
    }

    async fn delete_object(&self, _bucket: &str, key: &str) -> Result<(), String> {
        lock(&self.objects).remove(key);
        Ok(())
    }
}

/// Public-link revocation needs the database; the state machine does not.
struct NoopLinks;

impl PublicLinks for NoopLinks {
    fn revoke(&self, _bucket: &str, _key: &str) -> Result<(), String> {
        Ok(())
    }
}

fn fast_policy(max_attempts: u32, base_delay_ms: u64) -> SaveBackPolicy {
    SaveBackPolicy {
        max_attempts,
        base_delay_ms,
        max_delay_ms: base_delay_ms.max(2),
        attempt_timeout: Duration::from_millis(500),
    }
}

fn writer(drive: &Arc<TestDrive>, policy: SaveBackPolicy) -> Arc<DurableSaveBack> {
    let drive: Arc<dyn DriveOps> = drive.clone();
    Arc::new(DurableSaveBack::with_parts(
        drive,
        policy,
        Arc::new(NoopLinks),
    ))
}

fn state_with(drive: &Arc<TestDrive>, writer: &Arc<DurableSaveBack>) -> SheetState {
    let hook: SheetSaveHook = writer.clone();
    let drive_ops: Arc<dyn DriveOps> = drive.clone();
    SheetState {
        drive: Some(drive_ops),
        on_save: Some(hook),
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    }
}

/// A workbook that can be patched in place: a real package retained as the
/// source snapshot, addressed by the opened Drive file.
fn workbook() -> Spreadsheet {
    let mut book = rust_xlsxwriter::Workbook::new();
    book.add_worksheet()
        .write_string(0, 0, "Item")
        .expect("write the fixture cell");
    let bytes = book.save_to_buffer().expect("build the fixture package");
    let mut sheet =
        crate::storage::import::import_spreadsheet_bytes(&bytes, "budget.xlsx", "alice")
            .expect("import the fixture");
    sheet.id = "s1".to_string();
    sheet.source_bucket = Some("gbo".to_string());
    sheet.source_path = Some(TARGET.to_string());
    sheet
}

async fn settled(
    writer: &Arc<DurableSaveBack>,
    until: impl Fn(&SaveBackState) -> bool,
) -> SaveBackState {
    for _ in 0..400 {
        let state = writer.status("alice", "s1").await;
        if until(&state) {
            return state;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    writer.status("alice", "s1").await
}

#[tokio::test(flavor = "current_thread")]
async fn a_successful_save_awaits_the_upload() {
    let drive = Arc::new(TestDrive::default());
    let writer = writer(&drive, fast_policy(4, 1));
    let state = state_with(&drive, &writer);
    let sheet = workbook();

    let outcome = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("the model save succeeds");

    assert_eq!(outcome.write_back.state_string(), "ok");
    assert_eq!(
        drive.puts_of(TARGET),
        1,
        "the upload completed before the save returned"
    );
    assert!(
        drive.has(TARGET),
        "the opened file holds the produced package"
    );
    assert!(!drive.has(MARKER), "a clean save leaves no pending marker");
    assert!(drive.has(WORKING_COPY), "the working copy is durable");
}

#[tokio::test(flavor = "current_thread")]
async fn a_failed_write_keeps_the_model_and_retries_until_it_lands() {
    let drive = Arc::new(TestDrive::default());
    drive.fail(TARGET, 1);
    let writer = writer(&drive, fast_policy(4, 1));
    let state = state_with(&drive, &writer);
    let sheet = workbook();

    let outcome = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("the model save succeeds even when the file write fails");

    assert!(
        outcome.write_back.is_pending(),
        "the failure is typed, not silent"
    );
    assert_eq!(outcome.write_back.code(), Some(SaveBackCode::StorageFailed));
    assert_eq!(outcome.write_back.attempts(), 1);
    assert!(
        drive.has(WORKING_COPY),
        "the edits stay durable in the working copy"
    );
    assert!(
        drive.has(MARKER),
        "the owed write is recorded next to the workbook"
    );

    let settled_state = settled(&writer, SaveBackState::is_ok).await;
    assert!(
        settled_state.is_ok(),
        "the retry finished: {settled_state:?}"
    );
    assert_eq!(
        drive.puts_of(TARGET),
        2,
        "one failed attempt plus one retry"
    );
    assert!(drive.has(TARGET), "the retry wrote the file");
    assert!(!drive.has(MARKER), "the retry cleared the pending marker");
}

#[tokio::test(flavor = "current_thread")]
async fn exhausted_retries_end_in_a_typed_terminal_state() {
    let drive = Arc::new(TestDrive::default());
    drive.fail(TARGET, u32::MAX);
    let writer = writer(&drive, fast_policy(2, 1));
    let state = state_with(&drive, &writer);
    let sheet = workbook();

    let outcome = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("the model save succeeds");
    assert!(outcome.write_back.is_pending());

    let settled_state = settled(&writer, SaveBackState::is_failed).await;
    assert_eq!(settled_state.code(), Some(SaveBackCode::RetryExhausted));
    assert_eq!(settled_state.attempts(), 2, "the budget is bounded");
    assert_eq!(drive.puts_of(TARGET), 2);
    assert!(
        drive.has(MARKER),
        "the terminal tombstone survives a restart"
    );

    let record = botsheet_core::state::SaveBackJournal::new(drive.clone())
        .load("alice", "s1")
        .await
        .expect("marker read")
        .expect("marker present");
    assert!(record.terminal, "the marker records the terminal state");
}

#[tokio::test(flavor = "current_thread")]
async fn a_newer_save_supersedes_the_pending_retry_without_a_stale_write() {
    let drive = Arc::new(TestDrive::default());
    drive.fail(TARGET, 1);
    let writer = writer(&drive, fast_policy(4, 60));
    let state = state_with(&drive, &writer);
    let sheet = workbook();

    let first = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("first save");
    assert!(first.write_back.is_pending());

    let second = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("second save");
    assert!(second.write_back.is_ok(), "the newer save wrote the file");
    assert_eq!(drive.puts_of(TARGET), 2);

    // Give the superseded retry more than its 60 ms backoff to misbehave.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        drive.puts_of(TARGET),
        2,
        "the stale retry must not upload after the newer save"
    );
    assert!(!drive.has(MARKER), "the newer save cleared the owed write");
    assert!(writer.status("alice", "s1").await.is_ok());
}

#[tokio::test(flavor = "current_thread")]
async fn concurrent_saves_never_upload_the_same_file_together() {
    let drive = Arc::new(TestDrive::default());
    let writer = writer(&drive, fast_policy(4, 1));
    let state = state_with(&drive, &writer);
    let sheet = workbook();

    let (first, second) = tokio::join!(
        botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet),
        botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet),
    );
    assert!(first.expect("first save").write_back.is_ok());
    assert!(second.expect("second save").write_back.is_ok());
    assert_eq!(
        drive.max_parallel_puts(),
        1,
        "the per-workbook lock serialises the uploads"
    );
    assert_eq!(
        drive.puts_of(TARGET),
        1,
        "an identical concurrent duplicate operation is uploaded once"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn status_finishes_a_write_recorded_before_a_restart() {
    let drive = Arc::new(TestDrive::default());
    drive.fail(TARGET, 1);
    // The first writer's retry is far away: it stands in for a restart.
    let before = writer(&drive, fast_policy(4, 60_000));
    let state = state_with(&drive, &before);
    let sheet = workbook();
    let outcome = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("save");
    assert!(outcome.write_back.is_pending());
    assert!(drive.has(MARKER));
    let record = botsheet_core::state::SaveBackJournal::new(drive.clone())
        .load("alice", "s1")
        .await
        .expect("marker read")
        .expect("marker present");
    let expected_revision = sheet.source_bytes.as_deref().map(hash_bytes);
    assert_eq!(
        record.source_revision.as_deref(),
        expected_revision.as_deref(),
        "the pending marker carries the opened source revision"
    );
    assert!(
        record
            .operation_id
            .as_deref()
            .is_some_and(|id| id.starts_with("s1:")),
        "the pending marker carries the operation identity: {:?}",
        record.operation_id
    );
    assert!(record.target_in_place);

    let after = writer(&drive, fast_policy(4, 1));
    let recovered = after.status("alice", "s1").await;
    assert!(recovered.is_ok(), "the restart reconciled the owed write");
    assert!(drive.has(TARGET));
    assert!(!drive.has(MARKER));
    assert_eq!(drive.puts_of(TARGET), 2);
}

#[tokio::test(flavor = "current_thread")]
async fn changed_remote_revision_is_refused_without_overwriting_the_source() {
    let drive = Arc::new(TestDrive::default());
    let writer = writer(&drive, fast_policy(4, 1));
    let state = state_with(&drive, &writer);
    let sheet = workbook();
    lock(&drive.objects).insert(TARGET.to_string(), b"external edit".to_vec());

    let outcome = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("the model save succeeds");
    assert!(outcome.write_back.is_failed());
    assert_eq!(outcome.write_back.code(), Some(SaveBackCode::Conflict));
    assert_eq!(drive.puts_of(TARGET), 0, "the source must not be overwritten");
    assert_eq!(
        lock(&drive.objects).get(TARGET).map(Vec::as_slice),
        Some(&b"external edit"[..])
    );
    assert!(drive.has(WORKING_COPY), "the working model stays durable");
    let record = botsheet_core::state::SaveBackJournal::new(drive.clone())
        .load("alice", "s1")
        .await
        .expect("marker read")
        .expect("marker present");
    assert!(record.terminal);
    assert_eq!(record.code, SaveBackCode::Conflict);
}

#[tokio::test(flavor = "current_thread")]
async fn retry_after_restart_finishes_without_rewriting_a_candidate_that_landed() {
    let drive = Arc::new(TestDrive::default());
    let first = writer(&drive, fast_policy(4, 1));
    let state = state_with(&drive, &first);
    let sheet = workbook();
    let saved = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("first save");
    assert!(saved.write_back.is_ok());
    assert_eq!(drive.puts_of(TARGET), 1);

    // A fresh writer stands in for a process that restarted after the upload
    // landed but before the response reached the caller.
    let restarted = writer(&drive, fast_policy(4, 1));
    let recovered = restarted.status("alice", "s1").await;
    assert!(recovered.is_ok());
    let second_state = state_with(&drive, &restarted);
    let outcome = botsheet_core::state::save_sheet_to_drive(&second_state, "alice", &sheet)
        .await
        .expect("retryable save");
    assert!(outcome.write_back.is_ok());
    assert_eq!(
        drive.puts_of(TARGET),
        1,
        "an identical candidate already on the server is not uploaded again"
    );
    assert!(drive.has(TARGET));
}
