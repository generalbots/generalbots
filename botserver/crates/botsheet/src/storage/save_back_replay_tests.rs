//! #4693 — save-back replay identity, conflict preconditions and durable
//! committed-revision behavior across restarts.

#![cfg(feature = "xlsx")]

use super::save_back::{DurableSaveBack, PublicLinks};
use botsheet_core::engine::value::CellValue;
use botsheet_core::sessions::SessionStore;
use botsheet_core::state::{
    DriveOps, SaveBackCode, SaveBackJournal, SaveBackLedger, SaveBackPolicy, SaveBackState,
    SaveBackWriter, SheetState,
};
use botsheet_core::types::{CellData, Spreadsheet};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use sha2::{Digest, Sha256};
use std::time::Duration;

const TARGET: &str = "users/alice/drive/budget.xlsx";
const SIBLING: &str = "users/alice/drive/budget.gbsheet.xlsx";
const WORKING_COPY: &str = "users/alice/sheets/s1.json";
const MARKER: &str = "users/alice/sheets/s1.pending-write";

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

#[derive(Default)]
struct TestDrive {
    objects: Mutex<HashMap<String, Vec<u8>>>,
    puts: Mutex<Vec<String>>,
    failures: Mutex<HashMap<String, u32>>,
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

    fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        lock(&self.objects).get(key).cloned()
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
        if forced {
            return Err("simulated storage failure".to_string());
        }
        lock(&self.objects).insert(key.to_string(), body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.bytes(key)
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

struct NoopLinks;

impl PublicLinks for NoopLinks {
    fn revoke(&self, _bucket: &str, _key: &str) -> Result<(), String> {
        Ok(())
    }
}

fn policy() -> SaveBackPolicy {
    SaveBackPolicy {
        max_attempts: 2,
        base_delay_ms: 1,
        max_delay_ms: 2,
        attempt_timeout: Duration::from_millis(500),
    }
}

fn slow_policy() -> SaveBackPolicy {
    SaveBackPolicy {
        max_attempts: 4,
        base_delay_ms: 60_000,
        max_delay_ms: 60_000,
        attempt_timeout: Duration::from_millis(500),
    }
}

fn hash_bytes(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn writer_with(drive: &Arc<TestDrive>, policy: SaveBackPolicy) -> Arc<DurableSaveBack> {
    let drive_ops: Arc<dyn DriveOps> = drive.clone();
    Arc::new(DurableSaveBack::with_parts(
        drive_ops,
        policy,
        Arc::new(NoopLinks),
    ))
}

fn writer(drive: &Arc<TestDrive>) -> Arc<DurableSaveBack> {
    writer_with(drive, policy())
}

fn state_with(drive: &Arc<TestDrive>, writer: &Arc<DurableSaveBack>) -> SheetState {
    let drive_ops: Arc<dyn DriveOps> = drive.clone();
    let hook: botsheet_core::state::SheetSaveHook = writer.clone();
    SheetState {
        drive: Some(drive_ops),
        on_save: Some(hook),
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    }
}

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

fn edit_cell(sheet: &mut Spreadsheet) {
    let mut cell = CellData::default();
    cell.value = Some("7".to_string());
    cell.typed = Some(CellValue::Number(7.0));
    sheet.worksheets[0].data.insert("0,1".to_string(), cell);
}

fn edit_and_advance(sheet: &mut Spreadsheet) {
    edit_cell(sheet);
    sheet.updated_at = sheet.updated_at + chrono::Duration::seconds(5);
}

#[tokio::test(flavor = "current_thread")]
async fn restart_patches_over_our_own_committed_revision() {
    let drive = Arc::new(TestDrive::default());
    let first_writer = writer(&drive);
    let state = state_with(&drive, &first_writer);
    let mut sheet = workbook();
    let first = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("first save");
    assert!(first.write_back.is_ok());
    assert_eq!(drive.puts_of(TARGET), 1);
    let committed = SaveBackLedger::new(drive.clone())
        .load("alice", "s1")
        .await
        .expect("ledger read")
        .expect("committed ledger");
    assert_eq!(committed.operation_time, sheet.updated_at);
    assert!(committed.operation_id.starts_with("s1:"));
    let remote_hash = drive.bytes(TARGET).map(|bytes| hash_bytes(&bytes));
    assert_eq!(Some(committed.committed_revision.clone()), remote_hash);

    edit_and_advance(&mut sheet);
    let restarted = writer(&drive);
    let restarted_state = state_with(&drive, &restarted);
    let second = botsheet_core::state::save_sheet_to_drive(&restarted_state, "alice", &sheet)
        .await
        .expect("second save");
    assert!(second.write_back.is_ok(), "{:?}", second.write_back);
    assert_eq!(
        drive.puts_of(TARGET),
        2,
        "the restarted process writes over its own committed revision"
    );
    assert!(!drive.has(MARKER));
    let updated = SaveBackLedger::new(drive.clone())
        .load("alice", "s1")
        .await
        .expect("ledger read")
        .expect("committed ledger");
    assert_ne!(updated.committed_revision, committed.committed_revision);
    assert_ne!(updated.operation_id, committed.operation_id);
}

#[tokio::test(flavor = "current_thread")]
async fn stale_operation_replay_after_commit_is_refused() {
    let drive = Arc::new(TestDrive::default());
    let writer = writer(&drive);
    let state = state_with(&drive, &writer);
    let sheet = workbook();
    let first = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("first save");
    assert!(first.write_back.is_ok());
    let committed_bytes = drive.bytes(TARGET).expect("remote bytes");

    let mut stale = sheet.clone();
    stale.updated_at = stale.updated_at - chrono::Duration::seconds(5);
    let replay = SaveBackWriter::write_back(&*writer, &stale).await;
    assert!(replay.write_back.is_failed());
    assert_eq!(replay.write_back.code(), Some(SaveBackCode::Conflict));
    assert_eq!(drive.puts_of(TARGET), 1, "no stale overwrite upload");
    assert_eq!(drive.bytes(TARGET), Some(committed_bytes));
}

#[tokio::test(flavor = "current_thread")]
async fn duplicate_operation_with_different_payload_is_refused() {
    let drive = Arc::new(TestDrive::default());
    let writer = writer(&drive);
    let state = state_with(&drive, &writer);
    let sheet = workbook();
    let first = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("first save");
    assert!(first.write_back.is_ok());
    let committed_bytes = drive.bytes(TARGET).expect("remote bytes");

    let mut duplicate = sheet.clone();
    edit_cell(&mut duplicate);
    let reply = SaveBackWriter::write_back(&*writer, &duplicate).await;
    assert!(reply.write_back.is_failed());
    assert_eq!(reply.write_back.code(), Some(SaveBackCode::Conflict));
    assert_eq!(drive.puts_of(TARGET), 1);
    assert_eq!(drive.bytes(TARGET), Some(committed_bytes));
}

#[tokio::test(flavor = "current_thread")]
async fn identical_duplicate_operation_is_idempotent() {
    let drive = Arc::new(TestDrive::default());
    let writer = writer(&drive);
    let state = state_with(&drive, &writer);
    let sheet = workbook();
    let first = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("first save");
    assert!(first.write_back.is_ok());
    let replay = SaveBackWriter::write_back(&*writer, &sheet).await;
    assert!(replay.write_back.is_ok());
    assert_eq!(drive.puts_of(TARGET), 1);
    assert!(!drive.has(MARKER));
}

#[tokio::test(flavor = "current_thread")]
async fn restart_rejects_a_marker_with_a_changed_source_revision() {
    let drive = Arc::new(TestDrive::default());
    drive.fail(TARGET, 1);
    let first_writer = writer_with(&drive, slow_policy());
    let state = state_with(&drive, &first_writer);
    let sheet = workbook();
    let pending = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("save");
    assert!(pending.write_back.is_pending());
    let journal = SaveBackJournal::new(drive.clone());
    let mut record = journal
        .load("alice", "s1")
        .await
        .expect("marker read")
        .expect("marker present");
    let original_operation = record.operation_id.clone();
    record.source_revision = Some("stale-source-revision".to_string());
    journal.record(&record).await.expect("marker rewrite");

    let restarted = writer(&drive);
    let recovered = restarted.status("alice", "s1").await;
    assert!(recovered.is_failed());
    assert_eq!(recovered.code(), Some(SaveBackCode::Conflict));
    assert_eq!(drive.puts_of(TARGET), 1, "the failed first attempt only");
    let terminal = journal
        .load("alice", "s1")
        .await
        .expect("marker read")
        .expect("marker present");
    assert!(terminal.terminal);
    assert_eq!(terminal.code, SaveBackCode::Conflict);
    assert_eq!(terminal.source_revision.as_deref(), Some("stale-source-revision"));
    assert_eq!(terminal.operation_id, original_operation);
    assert!(!drive.has(TARGET));
}

#[tokio::test(flavor = "current_thread")]
async fn restart_rejects_a_marker_whose_operation_no_longer_matches() {
    let drive = Arc::new(TestDrive::default());
    drive.fail(TARGET, 1);
    let first_writer = writer_with(&drive, slow_policy());
    let state = state_with(&drive, &first_writer);
    let sheet = workbook();
    let pending = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("save");
    assert!(pending.write_back.is_pending());
    let journal = SaveBackJournal::new(drive.clone());
    let mut record = journal
        .load("alice", "s1")
        .await
        .expect("marker read")
        .expect("marker present");
    record.operation_id = Some(format!("s1:0:{}:stale-candidate", TARGET));
    journal.record(&record).await.expect("marker rewrite");

    let restarted = writer(&drive);
    let recovered = restarted.status("alice", "s1").await;
    assert!(recovered.is_failed());
    assert_eq!(recovered.code(), Some(SaveBackCode::Conflict));
    assert_eq!(drive.puts_of(TARGET), 1);
    assert!(!drive.has(TARGET));
}

#[tokio::test(flavor = "current_thread")]
async fn externally_changed_sibling_target_is_not_overwritten() {
    let drive = Arc::new(TestDrive::default());
    lock(&drive.objects).insert(SIBLING.to_string(), b"external sibling".to_vec());
    let writer = writer(&drive);
    let state = state_with(&drive, &writer);
    let mut sheet = workbook();
    sheet.source_path = Some("users/alice/drive/budget.ods".to_string());
    sheet.source_bytes = Some(b"not an ooxml package".to_vec());
    let outcome = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("model save");
    assert!(outcome.write_back.is_failed());
    assert_eq!(outcome.write_back.code(), Some(SaveBackCode::Conflict));
    assert_eq!(drive.puts_of(SIBLING), 0);
    assert_eq!(
        drive.bytes(SIBLING).as_deref(),
        Some(&b"external sibling"[..])
    );
    assert!(drive.has(WORKING_COPY));
}

#[tokio::test(flavor = "current_thread")]
async fn pending_marker_keeps_operation_and_source_identity_across_retries() {
    let drive = Arc::new(TestDrive::default());
    drive.fail(TARGET, 2);
    let retry_policy = SaveBackPolicy {
        max_attempts: 2,
        base_delay_ms: 5,
        max_delay_ms: 5,
        attempt_timeout: Duration::from_millis(500),
    };
    let writer = writer_with(&drive, retry_policy);
    let state = state_with(&drive, &writer);
    let sheet = workbook();
    let outcome = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("save");
    assert!(outcome.write_back.is_pending());
    let journal = SaveBackJournal::new(drive.clone());
    let first = journal
        .load("alice", "s1")
        .await
        .expect("marker read")
        .expect("marker present");
    assert!(first.operation_id.is_some());
    assert!(first.source_revision.is_some());

    let mut terminal_state = writer.status("alice", "s1").await;
    for _ in 0..200 {
        if terminal_state.is_failed() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
        terminal_state = writer.status("alice", "s1").await;
    }
    assert!(terminal_state.is_failed());
    assert_eq!(terminal_state.code(), Some(SaveBackCode::RetryExhausted));
    let terminal = journal
        .load("alice", "s1")
        .await
        .expect("marker read")
        .expect("marker present");
    assert!(terminal.terminal);
    assert_eq!(terminal.code, SaveBackCode::RetryExhausted);
    assert_eq!(terminal.operation_id, first.operation_id);
    assert_eq!(terminal.source_revision, first.source_revision);
    assert_eq!(drive.puts_of(TARGET), 2);
}
