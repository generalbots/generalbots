//! #4690 — read-only source refusal produces a typed copy action, and the
//! save-copy writer puts the verified candidate only at the sibling destination.

#![cfg(feature = "xlsx")]

use super::save_back::{DurableSaveBack, PublicLinks};
use super::save_copy::{write_save_copy, SaveCopyError};
use botsheet_core::sessions::SessionStore;
use botsheet_core::state::{
    DriveOps, SaveBackCode, SaveBackPolicy, SaveBackState, SaveBackWriter, SheetState,
};
use botsheet_core::types::Spreadsheet;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const TARGET: &str = "users/alice/drive/budget.xlsx";
const SIBLING: &str = "users/alice/drive/budget.gbsheet.xlsx";
const SIBLING_COPY: &str = "users/alice/drive/copy.xlsx";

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
    failures: Mutex<HashMap<String, (u32, String)>>,
}

impl TestDrive {
    fn fail(&self, key: &str, times: u32, message: &str) {
        lock(&self.failures).insert(key.to_string(), (times, message.to_string()));
    }

    fn puts_of(&self, key: &str) -> usize {
        lock(&self.puts).iter().filter(|seen| *seen == key).count()
    }

    fn has(&self, key: &str) -> bool {
        lock(&self.objects).contains_key(key)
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
                Some((remaining, message)) if *remaining > 0 => {
                    *remaining -= 1;
                    Some(message.clone())
                }
                _ => None,
            }
        };
        if let Some(message) = forced {
            return Err(message);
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

struct NoopLinks;

impl PublicLinks for NoopLinks {
    fn revoke(&self, _bucket: &str, _key: &str) -> Result<(), String> {
        Ok(())
    }
}

fn fast_policy() -> SaveBackPolicy {
    SaveBackPolicy {
        max_attempts: 4,
        base_delay_ms: 1,
        max_delay_ms: 2,
        attempt_timeout: Duration::from_millis(500),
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

#[tokio::test(flavor = "current_thread")]
async fn read_only_refusal_offers_and_writes_the_exact_sibling_copy() {
    let drive = Arc::new(TestDrive::default());
    let sheet = workbook();
    let source_bytes = sheet.source_bytes.clone().expect("retained source");
    lock(&drive.objects).insert(TARGET.to_string(), source_bytes.clone());
    drive.fail(TARGET, 1, "403 Forbidden: source is read-only");
    let drive_ops: Arc<dyn DriveOps> = drive.clone();
    let writer = Arc::new(DurableSaveBack::with_parts(
        drive_ops.clone(),
        fast_policy(),
        Arc::new(NoopLinks),
    ));
    let state = SheetState {
        drive: Some(drive_ops.clone()),
        on_save: Some(writer.clone()),
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    };

    let outcome = botsheet_core::state::save_sheet_to_drive(&state, "alice", &sheet)
        .await
        .expect("the model save succeeds");
    assert!(outcome.write_back.is_failed());
    assert_eq!(outcome.write_back.code(), Some(SaveBackCode::WriteDenied));
    let body = crate::handlers::save_update::source_update_json(&outcome.write_back);
    assert_eq!(body["state"], "failed");
    assert_eq!(body["copy_action"]["action"], "save_copy");
    assert_eq!(body["copy_action"]["destination"], SIBLING);
    assert_eq!(body["copy_action"]["reason"], "source_read_only");
    assert_eq!(
        lock(&drive.objects).get(TARGET).map(Vec::as_slice),
        Some(source_bytes.as_slice()),
        "the read-only source stays byte-identical"
    );

    // The terminal refusal is recovered from the journal just like a restart.
    let status = writer.status("alice", "s1").await;
    assert_eq!(status.code(), Some(SaveBackCode::WriteDenied));
    let receipt = write_save_copy(&drive_ops, &sheet, &status, Some(SIBLING))
        .await
        .expect("the sibling copy is written");
    assert_eq!(receipt.id, "s1");
    assert_eq!(receipt.bucket, "gbo");
    assert_eq!(receipt.source_path, TARGET);
    assert_eq!(receipt.destination, SIBLING);
    assert!(receipt.bytes > 0);
    assert_eq!(drive.puts_of(SIBLING), 1);
    assert_eq!(
        lock(&drive.objects).get(TARGET).map(Vec::as_slice),
        Some(source_bytes.as_slice()),
        "copying never touches the source object"
    );
    let copy_bytes = lock(&drive.objects)
        .get(SIBLING)
        .cloned()
        .expect("the copy exists");
    assert!(
        super::xlsx_source::is_ooxml_package(&copy_bytes),
        "the written copy is a verified OOXML package"
    );

    let refused = write_save_copy(&drive_ops, &sheet, &status, Some(SIBLING))
        .await
        .expect_err("an existing destination must be refused");
    assert_eq!(refused, SaveCopyError::DestinationExists(SIBLING.to_string()));
    assert_eq!(drive.puts_of(SIBLING), 1, "no second overwrite is attempted");
    assert_eq!(
        lock(&drive.objects).get(SIBLING).map(Vec::as_slice),
        Some(copy_bytes.as_slice())
    );
}

#[tokio::test(flavor = "current_thread")]
async fn copy_destination_mismatch_and_non_denied_state_are_refused() {
    let drive = Arc::new(TestDrive::default());
    let sheet = workbook();
    let drive_ops: Arc<dyn DriveOps> = drive.clone();
    let denied = SaveBackState::Failed {
        code: SaveBackCode::WriteDenied,
        attempts: 1,
        path: TARGET.to_string(),
    };
    let mismatch = write_save_copy(&drive_ops, &sheet, &denied, Some(SIBLING_COPY))
        .await
        .expect_err("a different destination must be refused");
    assert_eq!(mismatch.code(), "sheet_copy_destination_mismatch");
    assert!(!drive.has(SIBLING_COPY));
    assert_eq!(drive.puts_of(SIBLING), 0);

    let ok = SaveBackState::ok(1, TARGET, true);
    let not_offered = write_save_copy(&drive_ops, &sheet, &ok, Some(SIBLING))
        .await
        .expect_err("only failed write_denied offers a copy");
    assert_eq!(not_offered.code(), "sheet_copy_not_available");
    assert!(!drive.has(SIBLING));

    let conflict = SaveBackState::Failed {
        code: SaveBackCode::Conflict,
        attempts: 1,
        path: TARGET.to_string(),
    };
    let conflict_err = write_save_copy(&drive_ops, &sheet, &conflict, Some(SIBLING))
        .await
        .expect_err("a conflict is not a read-only copy action");
    assert_eq!(conflict_err.code(), "sheet_copy_not_available");
}

#[tokio::test(flavor = "current_thread")]
async fn unsafe_destination_paths_are_refused_before_any_write() {
    let drive = Arc::new(TestDrive::default());
    let drive_ops: Arc<dyn DriveOps> = drive.clone();
    let mut sheet = workbook();
    sheet.source_path = Some("users/alice/drive/../budget.xlsx".to_string());
    let target = super::save_back_target(&sheet).expect("target").path;
    let status = SaveBackState::Failed {
        code: SaveBackCode::WriteDenied,
        attempts: 1,
        path: target,
    };
    let error = write_save_copy(&drive_ops, &sheet, &status, None)
        .await
        .expect_err("traversal must be refused");
    assert_eq!(error.code(), "sheet_copy_destination_unsafe");
    assert!(lock(&drive.puts).is_empty(), "no object is written");
}
