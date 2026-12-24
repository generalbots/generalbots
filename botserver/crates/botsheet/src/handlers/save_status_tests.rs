//! #4690 — `/api/sheet/save-status` reports honest persisted calculation
//! coverage while keeping the write-back/source-update payload intact.

#![cfg(feature = "xlsx")]

use super::handle_save_status;
use crate::auth::SheetUser;
use crate::state::{DriveOps, SaveBackCode, SaveBackState, SaveBackWriter, SheetState};
use axum::extract::{Extension, Query, State};
use axum::http::StatusCode;
use axum::Json;
use botsheet_core::engine::value::CellValue;
use botsheet_core::sessions::SessionStore;
use botsheet_core::types::{CellData, LoadQuery, SheetSaveOutcome, Spreadsheet, Worksheet};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const OWNER: &str = "u-alice";
const ID: &str = "s1";
const KEY: &str = "users/u-alice/sheets/s1.json";

#[derive(Default)]
struct TestDrive {
    objects: Mutex<HashMap<String, Vec<u8>>>,
    reads: AtomicUsize,
    writes: AtomicUsize,
    fail_read: Mutex<Option<String>>,
}

impl TestDrive {
    fn seed(&self, key: &str, sheet: &Spreadsheet) {
        let bytes = serde_json::to_vec(sheet).expect("workbook json");
        lock(&self.objects).insert(key.to_string(), bytes);
    }

    fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        lock(&self.objects).get(key).cloned()
    }

    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }

    fn writes(&self) -> usize {
        self.writes.load(Ordering::SeqCst)
    }

    fn fail_reads(&self, error: &str) {
        *lock(&self.fail_read) = Some(error.to_string());
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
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
        self.writes.fetch_add(1, Ordering::SeqCst);
        lock(&self.objects).insert(key.to_string(), body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = lock(&self.fail_read).clone() {
            return Err(error);
        }
        self.bytes(key)
            .ok_or_else(|| format!("404 no such object {key}"))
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

struct StubWriter(SaveBackState);

#[async_trait::async_trait]
impl SaveBackWriter for StubWriter {
    async fn write_back(&self, _sheet: &Spreadsheet) -> SheetSaveOutcome {
        SheetSaveOutcome::default()
    }

    async fn status(&self, _owner_id: &str, _sheet_id: &str) -> SaveBackState {
        self.0.clone()
    }
}

struct OwnerRecordingWriter {
    state: SaveBackState,
    seen: Mutex<Vec<String>>,
}

#[async_trait::async_trait]
impl SaveBackWriter for OwnerRecordingWriter {
    async fn write_back(&self, _sheet: &Spreadsheet) -> SheetSaveOutcome {
        SheetSaveOutcome::default()
    }

    async fn status(&self, owner_id: &str, sheet_id: &str) -> SaveBackState {
        lock(&self.seen).push(format!("{owner_id}/{sheet_id}"));
        if owner_id == OWNER {
            self.state.clone()
        } else {
            SaveBackState::NoTarget
        }
    }
}

fn state_with(
    drive: Option<Arc<TestDrive>>,
    hook: Option<Arc<dyn SaveBackWriter>>,
) -> Arc<SheetState> {
    let drive_ops: Option<Arc<dyn DriveOps>> = if let Some(drive) = drive {
        let coerced: Arc<dyn DriveOps> = drive;
        Some(coerced)
    } else {
        None
    };
    Arc::new(SheetState {
        drive: drive_ops,
        on_save: hook,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    })
}

fn alice() -> SheetUser {
    SheetUser::verified(OWNER, "Alice")
}

fn bob() -> SheetUser {
    SheetUser::verified("u-bob", "Bob")
}

fn workbook(owner: &str, cells: Vec<(&str, CellData)>) -> Spreadsheet {
    let mut sheet = crate::storage::create_new_spreadsheet(owner);
    sheet.id = ID.to_string();
    sheet.worksheets = vec![Worksheet {
        name: "Sheet1".to_string(),
        data: cells
            .into_iter()
            .map(|(key, cell)| (key.to_string(), cell))
            .collect(),
        ..Worksheet::default()
    }];
    sheet
}

fn formula_cell(
    formula: &str,
    value: Option<&str>,
    typed: Option<CellValue>,
) -> CellData {
    let mut cell = CellData::default();
    cell.formula = Some(formula.to_string());
    cell.value = value.map(str::to_string);
    cell.typed = typed;
    cell
}

fn literal_cell(value: &str) -> CellData {
    let mut cell = CellData::default();
    cell.value = Some(value.to_string());
    cell.typed = Some(CellValue::Text(value.to_string()));
    cell
}

type Reply = Result<Json<Value>, (StatusCode, Json<Value>)>;

async fn status(state: Arc<SheetState>, user: Option<SheetUser>, id: &str) -> Reply {
    handle_save_status(
        State(state),
        user.map(Extension),
        Query(LoadQuery {
            id: Some(id.to_string()),
        }),
    )
    .await
}

#[tokio::test(flavor = "current_thread")]
async fn status_reports_no_formulas_and_cached_coverage() {
    let drive = Arc::new(TestDrive::default());
    let sheet = workbook(OWNER, vec![("0,0", literal_cell("Item"))]);
    drive.seed(KEY, &sheet);
    let reply = status(state_with(Some(drive.clone()), None), Some(alice()), ID)
        .await
        .expect("status succeeds")
        .0;
    assert_eq!(reply["calculation"]["state"], "no_formulas");
    assert_eq!(reply["calculation"]["verified_fresh"], false);
    assert_eq!(reply["calculation"]["formula_cells"], 0);
    assert_eq!(reply["calculation"]["missing_cache"], 0);
    assert_eq!(reply["calculation"]["error_cells"], 0);
    assert_eq!(drive.writes(), 0, "status must not mutate the workbook");

    let drive = Arc::new(TestDrive::default());
    let sheet = workbook(
        OWNER,
        vec![
            ("0,0", literal_cell("1")),
            (
                "0,1",
                formula_cell("=A1+1", Some("2"), Some(CellValue::Number(2.0))),
            ),
        ],
    );
    drive.seed(KEY, &sheet);
    let reply = status(state_with(Some(drive.clone()), None), Some(alice()), ID)
        .await
        .expect("status succeeds")
        .0;
    assert_eq!(reply["calculation"]["state"], "cached_unverified");
    assert_eq!(reply["calculation"]["verified_fresh"], false);
    assert_eq!(reply["calculation"]["formula_cells"], 1);
    assert_eq!(reply["calculation"]["missing_cache"], 0);
    assert_eq!(reply["calculation"]["error_cells"], 0);
    assert_eq!(drive.writes(), 0);
}

#[tokio::test(flavor = "current_thread")]
async fn status_reports_missing_cache_and_errors_without_recalculating() {
    let drive = Arc::new(TestDrive::default());
    let sheet = workbook(
        OWNER,
        vec![
            ("0,0", formula_cell("=1+1", None, None)),
            (
                "0,1",
                formula_cell(
                    "=1/0",
                    Some("#DIV/0!"),
                    Some(CellValue::Error("#DIV/0!".to_string())),
                ),
            ),
            (
                "0,2",
                formula_cell("=2+2", Some("4"), Some(CellValue::Number(4.0))),
            ),
        ],
    );
    drive.seed(KEY, &sheet);
    let before = drive.bytes(KEY).expect("persisted workbook");
    let reply = status(state_with(Some(drive.clone()), None), Some(alice()), ID)
        .await
        .expect("status succeeds")
        .0;
    let calc = &reply["calculation"];
    assert_eq!(calc["state"], "missing_cache");
    assert_eq!(calc["verified_fresh"], false);
    assert_eq!(calc["formula_cells"], 3);
    assert_eq!(calc["missing_cache"], 1);
    assert_eq!(calc["error_cells"], 1);
    assert_eq!(drive.writes(), 0, "status must not persist recalculated caches");
    assert_eq!(drive.bytes(KEY), Some(before), "persisted bytes stay intact");
}

#[tokio::test(flavor = "current_thread")]
async fn status_uses_typed_not_checked_when_source_is_unavailable() {
    let reply = status(state_with(None, None), Some(alice()), ID)
        .await
        .expect("status remains a typed answer")
        .0;
    assert_eq!(reply["calculation"]["state"], "not_checked");
    assert_eq!(reply["calculation"]["verified_fresh"], false);
    assert_eq!(reply["calculation"]["reason"], "storage_unavailable");
    assert_eq!(reply["calculation"]["retryable"], true);
    assert!(reply["calculation"]["formula_cells"].is_null());
    assert_eq!(reply["write_back"]["state"], "no_target");

    let drive = Arc::new(TestDrive::default());
    drive.fail_reads("S3 GET failed with status 503 Service Unavailable");
    let reply = status(state_with(Some(drive.clone()), None), Some(alice()), ID)
        .await
        .expect("storage failure falls back")
        .0;
    assert_eq!(reply["calculation"]["state"], "not_checked");
    assert_eq!(reply["calculation"]["reason"], "storage_unavailable");
    assert_eq!(reply["calculation"]["retryable"], true);
    assert_eq!(drive.writes(), 0);

    let drive = Arc::new(TestDrive::default());
    let foreign = workbook("u-owner", vec![("0,0", literal_cell("secret"))]);
    drive.seed("users/u-bob/sheets/s1.json", &foreign);
    let reply = status(state_with(Some(drive.clone()), None), Some(bob()), ID)
        .await
        .expect("unauthorized source falls back")
        .0;
    assert_eq!(reply["calculation"]["state"], "not_checked");
    assert_eq!(reply["calculation"]["reason"], "access_denied");
    assert_eq!(reply["calculation"]["retryable"], false);
    assert!(reply["calculation"]["formula_cells"].is_null());
    assert_eq!(drive.writes(), 0);
}

#[tokio::test(flavor = "current_thread")]
async fn status_requires_auth_and_keeps_write_back_payload_with_calculation() {
    let drive = Arc::new(TestDrive::default());
    let state = state_with(Some(drive.clone()), None);
    let error = status(state, None, ID)
        .await
        .expect_err("anonymous status is refused");
    assert_eq!(error.0, StatusCode::UNAUTHORIZED);
    assert_eq!(error.1.0["code"], "sheet_unauthenticated");
    assert_eq!(drive.reads(), 0, "no source is read before authentication");

    let drive = Arc::new(TestDrive::default());
    let sheet = workbook(
        OWNER,
        vec![(
            "0,0",
            formula_cell("=1+1", Some("2"), Some(CellValue::Number(2.0))),
        )],
    );
    drive.seed(KEY, &sheet);
    let write_back = SaveBackState::PendingRetry {
        code: SaveBackCode::StorageFailed,
        attempts: 1,
        next_retry_in_ms: 500,
        path: "users/u-alice/drive/budget.xlsx".to_string(),
    };
    let hook: Arc<dyn SaveBackWriter> = Arc::new(StubWriter(write_back));
    let reply = status(state_with(Some(drive), Some(hook)), Some(alice()), ID)
        .await
        .expect("status succeeds")
        .0;
    assert_eq!(reply["pending"], true);
    assert_eq!(reply["code"], "sheet_write_back_pending");
    assert_eq!(reply["write_back"]["state"], "pending_retry");
    assert_eq!(reply["source_update"]["state"], "pending_retry");
    assert_eq!(reply["source_update"]["retry"]["code"], "storage_failed");
    assert_eq!(reply["calculation"]["state"], "cached_unverified");
    assert_eq!(reply["calculation"]["verified_fresh"], false);
    assert_eq!(reply["calculation"]["formula_cells"], 1);
}

#[tokio::test(flavor = "current_thread")]
async fn status_queries_the_workbook_owner_for_a_shared_edit() {
    let drive = Arc::new(TestDrive::default());
    let mut sheet = workbook(
        OWNER,
        vec![
            ("0,0", literal_cell("1")),
            (
                "0,1",
                formula_cell("=A1+1", Some("2"), Some(CellValue::Number(2.0))),
            ),
        ],
    );
    sheet.acl.insert("u-bob".to_string(), "edit".to_string());
    drive.seed("users/u-bob/sheets/s1.json", &sheet);
    let write_back = SaveBackState::PendingRetry {
        code: SaveBackCode::StorageFailed,
        attempts: 1,
        next_retry_in_ms: 500,
        path: "users/u-alice/drive/budget.xlsx".to_string(),
    };
    let writer = Arc::new(OwnerRecordingWriter {
        state: write_back,
        seen: Mutex::new(Vec::new()),
    });
    let hook: Arc<dyn SaveBackWriter> = writer.clone();
    let reply = status(state_with(Some(drive.clone()), Some(hook)), Some(bob()), ID)
        .await
        .expect("shared status succeeds")
        .0;
    assert_eq!(*lock(&writer.seen), vec!["u-alice/s1".to_string()]);
    assert_eq!(reply["write_back"]["state"], "pending_retry");
    assert_eq!(reply["source_update"]["state"], "pending_retry");
    assert_eq!(
        reply["source_update"]["destination"],
        "users/u-alice/drive/budget.xlsx"
    );
    assert_eq!(reply["calculation"]["state"], "cached_unverified");
    assert_eq!(reply["calculation"]["verified_fresh"], false);
    assert_eq!(drive.writes(), 0, "status must not mutate the workbook");
}
