//! #4693 — save-back replay identity, restart authority and recovered-export
//! proofs that need a fresh writer after a pending marker was persisted.

#![cfg(feature = "xlsx")]

use super::save_back::{DurableSaveBack, PublicLinks};
use botsheet_core::engine::value::CellValue;
use botsheet_core::sessions::SessionStore;
use botsheet_core::state::{
    DriveOps, PendingWriteRecord, SaveBackCode, SaveBackJournal, SaveBackLedger, SaveBackPolicy,
    SaveBackWriter, SheetState,
};
use botsheet_core::types::{CellData, Spreadsheet};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const TARGET: &str = "users/alice/drive/budget.xlsx";
const WORKING_COPY: &str = "users/alice/sheets/s1.json";
const MARKER: &str = "users/alice/sheets/s1.pending-write";

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn hash_bytes(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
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

    fn write(&self, key: &str, bytes: Vec<u8>) {
        lock(&self.objects).insert(key.to_string(), bytes);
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
        self.write(key, body);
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

fn set_cell(sheet: &mut Spreadsheet, value: &str) {
    let mut cell = CellData::default();
    cell.value = Some(value.to_string());
    cell.typed = Some(CellValue::Number(
        value.parse().expect("numeric fixture cell"),
    ));
    sheet.worksheets[0].data.insert("0,1".to_string(), cell);
}

async fn pending_marker(drive: &Arc<TestDrive>, sheet: &Spreadsheet) -> PendingWriteRecord {
    drive.fail(TARGET, 1);
    let first = writer_with(drive, slow_policy());
    let state = state_with(drive, &first);
    let pending = botsheet_core::state::save_sheet_to_drive(&state, "alice", sheet)
        .await
        .expect("first save");
    assert!(pending.write_back.is_pending());
    assert_eq!(drive.puts_of(TARGET), 1);
    SaveBackJournal::new(drive.clone())
        .load("alice", "s1")
        .await
        .expect("marker read")
        .expect("marker present")
}

#[tokio::test(flavor = "current_thread")]
async fn restart_refuses_marker_with_different_candidate_payload() {
    let drive = Arc::new(TestDrive::default());
    let mut sheet = workbook();
    set_cell(&mut sheet, "7");
    let record = pending_marker(&drive, &sheet).await;
    let original_operation = record.operation_id.clone().expect("operation id");
    let original_revision = record.source_revision.clone();
    assert!(original_operation.starts_with("s1:"));

    // Same workbook/timestamp/source revision, different candidate payload:
    // the marker still carries the old candidate hash and must be refused.
    let bytes = drive.bytes(WORKING_COPY).expect("working copy");
    let mut persisted: Spreadsheet =
        serde_json::from_slice(&bytes).expect("parse persisted workbook");
    assert_eq!(persisted.updated_at, sheet.updated_at);
    assert_eq!(persisted.source_bytes, sheet.source_bytes);
    set_cell(&mut persisted, "9");
    drive.write(
        WORKING_COPY,
        serde_json::to_vec(&persisted).expect("persist changed payload"),
    );

    let restarted = writer(&drive);
    let recovered = restarted.status("alice", "s1").await;
    assert!(recovered.is_failed());
    assert_eq!(recovered.code(), Some(SaveBackCode::Conflict));
    assert_eq!(drive.puts_of(TARGET), 1, "no changed-payload upload");
    assert!(!drive.has(TARGET));

    let terminal = SaveBackJournal::new(drive.clone())
        .load("alice", "s1")
        .await
        .expect("marker read")
        .expect("marker present");
    assert!(terminal.terminal);
    assert_eq!(terminal.code, SaveBackCode::Conflict);
    assert_eq!(terminal.operation_id, Some(original_operation));
    assert_eq!(terminal.source_revision, original_revision);
}

#[tokio::test(flavor = "current_thread")]
async fn restart_recovery_writes_once_and_reopens_the_exported_edit() {
    let drive = Arc::new(TestDrive::default());
    let mut sheet = workbook();
    set_cell(&mut sheet, "7");
    let _record = pending_marker(&drive, &sheet).await;

    let restarted = writer(&drive);
    let recovered = restarted.status("alice", "s1").await;
    assert!(recovered.is_ok(), "restart reconciled the owed write: {recovered:?}");
    assert_eq!(drive.puts_of(TARGET), 2, "one failed attempt plus one write");
    assert!(!drive.has(MARKER));
    let published = drive.bytes(TARGET).expect("recovered export bytes");
    let committed = SaveBackLedger::new(drive.clone())
        .load("alice", "s1")
        .await
        .expect("ledger read")
        .expect("committed ledger");
    assert_eq!(committed.committed_revision, hash_bytes(&published));

    let reopened = crate::storage::import::import_spreadsheet_bytes(
        &published,
        "budget.xlsx",
        "alice",
    )
    .expect("reopen the recovered export from fresh bytes");
    let cell = reopened.worksheets[0]
        .data
        .get("0,1")
        .expect("edited cell survives restart");
    assert_eq!(cell.value.as_deref(), Some("7"));
    assert_eq!(cell.typed.as_ref(), Some(&CellValue::Number(7.0)));
}

#[tokio::test(flavor = "current_thread")]
async fn restart_accepts_exact_legacy_operation_identity() {
    let drive = Arc::new(TestDrive::default());
    let mut sheet = workbook();
    set_cell(&mut sheet, "7");
    let record = pending_marker(&drive, &sheet).await;
    let current = record.operation_id.clone().expect("operation id");
    let legacy = current
        .rsplit_once(':')
        .map(|(prefix, _)| prefix.to_string())
        .expect("legacy prefix");
    let journal = SaveBackJournal::new(drive.clone());
    let mut legacy_record = record;
    legacy_record.operation_id = Some(legacy);
    journal.record(&legacy_record).await.expect("legacy marker");

    let restarted = writer(&drive);
    let recovered = restarted.status("alice", "s1").await;
    assert!(recovered.is_ok(), "legacy marker replays exactly: {recovered:?}");
    assert_eq!(drive.puts_of(TARGET), 2);
    assert!(!drive.has(MARKER));
    assert!(drive.has(TARGET));
}

#[tokio::test(flavor = "current_thread")]
async fn restart_rechecks_cross_tenant_source_before_any_write() {
    let drive = Arc::new(TestDrive::default());
    let mut sheet = workbook();
    set_cell(&mut sheet, "7");
    let foreign = "users/bob/drive/budget.xlsx";
    sheet.source_path = Some(foreign.to_string());
    let source_revision = sheet.source_bytes.as_deref().map(hash_bytes);
    drive.write(
        WORKING_COPY,
        serde_json::to_vec(&sheet).expect("persist working copy"),
    );
    let foreign_bytes = b"another tenant source".to_vec();
    drive.write(foreign, foreign_bytes.clone());
    let journal = SaveBackJournal::new(drive.clone());
    let record = PendingWriteRecord {
        sheet_id: "s1".to_string(),
        owner_id: "alice".to_string(),
        bucket: "gbo".to_string(),
        path: foreign.to_string(),
        code: SaveBackCode::StorageFailed,
        attempts: 1,
        terminal: false,
        source_revision,
        operation_id: None,
        target_in_place: true,
        updated_at: chrono::Utc::now(),
    };
    journal.record(&record).await.expect("marker write");

    let restarted = writer(&drive);
    let recovered = restarted.status("alice", "s1").await;
    assert!(recovered.is_failed());
    assert_eq!(recovered.code(), Some(SaveBackCode::WriteDenied));
    assert_eq!(drive.puts_of(foreign), 0, "foreign tenant source untouched");
    assert_eq!(drive.bytes(foreign).as_deref(), Some(foreign_bytes.as_slice()));
    assert!(drive.has(WORKING_COPY), "working model remains durable");
    let terminal = journal
        .load("alice", "s1")
        .await
        .expect("marker read")
        .expect("marker present");
    assert!(terminal.terminal);
    assert_eq!(terminal.code, SaveBackCode::WriteDenied);
    assert_eq!(terminal.path, foreign);
}
