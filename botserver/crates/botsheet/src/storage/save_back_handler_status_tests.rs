//! #4690 — handler-level save/save-status/refusal/copy contract with the real
//! durable save-back writer: a successful in-place save, an honest read-only
//! refusal with its copy action and cold reopen, and a recovered pending retry
//! that finishes after reload without an extra upload.

#![cfg(feature = "xlsx")]

use super::save_back::{DurableSaveBack, PublicLinks};
use crate::auth::SheetUser;
use crate::handlers::crud::handle_save_sheet;
use crate::handlers::save_copy::{handle_save_copy, SaveCopyRequest};
use crate::handlers::save_status::handle_save_status;
use crate::state::{
    DriveOps, SaveBackPolicy, SheetSaveHook, SheetState,
};
use axum::extract::{Extension, Query, State};
use axum::http::StatusCode;
use axum::Json;
use botsheet_core::engine::value::CellValue;
use botsheet_core::sessions::SessionStore;
use botsheet_core::types::{
    CellData, LoadQuery, SaveRequest, Spreadsheet, Worksheet,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const OWNER: &str = "alice";
const ID: &str = "s1";
const SOURCE: &str = "users/alice/drive/budget.xlsx";
const SIBLING: &str = "users/alice/drive/budget.gbsheet.xlsx";
const WORKBOOK: &str = "users/alice/sheets/s1.json";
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
    failures: Mutex<HashMap<String, (u32, String)>>,
}

impl TestDrive {
    fn seed(&self, key: &str, bytes: &[u8]) {
        lock(&self.objects).insert(key.to_string(), bytes.to_vec());
    }

    fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        lock(&self.objects).get(key).cloned()
    }

    fn has(&self, key: &str) -> bool {
        lock(&self.objects).contains_key(key)
    }

    fn fail(&self, key: &str, times: u32, message: &str) {
        lock(&self.failures).insert(key.to_string(), (times, message.to_string()));
    }

    fn puts_of(&self, key: &str) -> usize {
        lock(&self.puts).iter().filter(|seen| *seen == key).count()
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

struct NoopLinks;

impl PublicLinks for NoopLinks {
    fn revoke(&self, _bucket: &str, _key: &str) -> Result<(), String> {
        Ok(())
    }
}

fn policy(max_attempts: u32, base_delay_ms: u64) -> SaveBackPolicy {
    SaveBackPolicy {
        max_attempts,
        base_delay_ms,
        max_delay_ms: base_delay_ms.max(2),
        attempt_timeout: Duration::from_millis(500),
    }
}

fn make_writer(drive: &Arc<TestDrive>, policy: SaveBackPolicy) -> Arc<DurableSaveBack> {
    let drive_ops: Arc<dyn DriveOps> = drive.clone();
    Arc::new(DurableSaveBack::with_parts(
        drive_ops,
        policy,
        Arc::new(NoopLinks),
    ))
}

fn state_with(drive: &Arc<TestDrive>, writer: &Arc<DurableSaveBack>) -> Arc<SheetState> {
    let hook: SheetSaveHook = writer.clone();
    Arc::new(SheetState {
        drive: Some(drive.clone()),
        on_save: Some(hook),
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    })
}

fn alice() -> SheetUser {
    SheetUser::verified(OWNER, "Alice")
}

fn worksheet(value: &str) -> Worksheet {
    let mut worksheet = Worksheet {
        name: "Sheet1".to_string(),
        ..Worksheet::default()
    };
    worksheet.data.insert(
        "0,0".to_string(),
        CellData {
            value: Some(value.to_string()),
            typed: Some(CellValue::Text(value.to_string())),
            ..CellData::default()
        },
    );
    worksheet
}

fn workbook() -> Spreadsheet {
    let mut book = rust_xlsxwriter::Workbook::new();
    book.add_worksheet()
        .write_string(0, 0, "Item")
        .expect("write the fixture cell");
    let bytes = book.save_to_buffer().expect("build the fixture package");
    let mut sheet =
        crate::storage::import::import_spreadsheet_bytes(&bytes, "budget.xlsx", OWNER)
            .expect("import the fixture");
    sheet.id = ID.to_string();
    sheet.name = "Budget".to_string();
    sheet.source_bucket = Some("gbo".to_string());
    sheet.source_path = Some(SOURCE.to_string());
    sheet
}

fn seed_source(drive: &TestDrive, sheet: &Spreadsheet) {
    drive.seed(
        SOURCE,
        sheet.source_bytes.as_deref().expect("retained source bytes"),
    );
    drive.seed(
        WORKBOOK,
        &serde_json::to_vec(sheet).expect("workbook json"),
    );
}

fn save_request(value: &str) -> SaveRequest {
    SaveRequest {
        id: Some(ID.to_string()),
        name: Some("Budget".to_string()),
        worksheets: vec![worksheet(value)],
        action: None,
    }
}

async fn status(
    state: Arc<SheetState>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    handle_save_status(
        State(state),
        Some(Extension(alice())),
        Query(LoadQuery {
            id: Some(ID.to_string()),
        }),
    )
    .await
}

#[tokio::test(flavor = "current_thread")]
async fn save_handler_reports_in_place_update_and_honest_calculation() {
    let drive = Arc::new(TestDrive::default());
    let sheet = workbook();
    seed_source(&drive, &sheet);
    let writer = make_writer(&drive, policy(2, 5));
    let state = state_with(&drive, &writer);

    let body = handle_save_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(save_request("after")),
    )
    .await
    .expect("the save succeeds")
    .0;
    assert_eq!(body["success"], true);
    assert_eq!(body["model_saved"], true);
    assert_eq!(body["write_back"]["state"], "ok");
    assert_eq!(body["write_back"]["in_place"], true);
    assert_eq!(body["source_update"]["state"], "updated_in_place");
    assert_eq!(body["source_update"]["source_updated"], true);
    assert_eq!(body["source_update"]["destination"], SOURCE);
    assert_eq!(body["source_update"]["converted_sibling"], serde_json::Value::Null);
    assert_eq!(body["calculation"]["verified_fresh"], false);
    assert_eq!(drive.puts_of(SOURCE), 1, "the opened source is written once");

    // A fresh reader sees the persisted draft.
    let persisted: Spreadsheet =
        serde_json::from_slice(&drive.bytes(WORKBOOK).expect("persisted draft"))
            .expect("persisted workbook parses");
    assert_eq!(
        persisted.worksheets[0].data["0,0"].value.as_deref(),
        Some("after")
    );

    let reply = status(state).await.expect("status succeeds").0;
    assert_eq!(reply["source_update"]["state"], "updated_in_place");
    assert_eq!(reply["source_update"]["destination"], SOURCE);
    assert_eq!(reply["calculation"]["verified_fresh"], false);
    assert_eq!(drive.puts_of(SOURCE), 1, "status never writes the source");
}

#[tokio::test(flavor = "current_thread")]
async fn read_only_refusal_survives_cold_reopen_and_copy_keeps_source() {
    let drive = Arc::new(TestDrive::default());
    let sheet = workbook();
    let source_bytes = sheet.source_bytes.clone().expect("retained source");
    seed_source(&drive, &sheet);
    drive.fail(SOURCE, 1, "403 Forbidden: source is read-only");
    let writer = make_writer(&drive, policy(2, 5));
    let state = state_with(&drive, &writer);

    let refused = handle_save_sheet(
        State(state),
        Some(Extension(alice())),
        Json(save_request("after")),
    )
    .await;
    let (http_status, body) = match refused {
        Ok(_) => panic!("a read-only source write-back must not report success"),
        Err(error) => error,
    };
    assert_eq!(http_status, StatusCode::BAD_GATEWAY);
    assert_eq!(body.0["success"], false);
    assert_eq!(body.0["model_saved"], true);
    assert_eq!(body.0["code"], "sheet_write_back_failed");
    assert_eq!(body.0["write_back"]["state"], "failed");
    assert_eq!(body.0["write_back"]["code"], "write_denied");
    assert_eq!(body.0["source_update"]["state"], "failed");
    assert_eq!(body.0["source_update"]["source_updated"], false);
    assert_eq!(body.0["source_update"]["destination"], SOURCE);
    assert_eq!(body.0["source_update"]["copy_action"]["action"], "save_copy");
    assert_eq!(body.0["source_update"]["copy_action"]["destination"], SIBLING);
    assert_eq!(body.0["calculation"]["verified_fresh"], false);
    assert_eq!(
        drive.bytes(SOURCE).as_deref(),
        Some(source_bytes.as_slice()),
        "the read-only source stays byte-identical"
    );
    let refused_draft = drive.bytes(WORKBOOK).expect("refused save keeps draft");

    // A fresh writer/state stands in for reopening the workbook after a restart.
    let reopened = make_writer(&drive, policy(2, 5));
    let reopened_state = state_with(&drive, &reopened);
    let status_body = status(reopened_state.clone())
        .await
        .expect("cold reopened status answers")
        .0;
    assert_eq!(status_body["write_back"]["state"], "failed");
    assert_eq!(status_body["write_back"]["code"], "write_denied");
    assert_eq!(status_body["source_update"]["copy_action"]["action"], "save_copy");
    assert_eq!(status_body["source_update"]["copy_action"]["destination"], SIBLING);
    assert_eq!(status_body["calculation"]["verified_fresh"], false);
    assert_eq!(drive.puts_of(SOURCE), 1, "no retry overwrites the read-only source");
    assert_eq!(drive.puts_of(SIBLING), 0, "status does not write the copy");

    let copied = handle_save_copy(
        State(reopened_state),
        Some(Extension(alice())),
        Json(SaveCopyRequest {
            id: Some(ID.to_string()),
            destination: Some(SIBLING.to_string()),
        }),
    )
    .await
    .expect("save-copy writes the exact sibling")
    .0;
    assert_eq!(copied["success"], true);
    assert_eq!(copied["source_updated"], false);
    assert_eq!(copied["copy"]["destination"], SIBLING);
    assert_eq!(copied["source_update"]["copy_action"]["destination"], SIBLING);
    assert_eq!(copied["calculation"]["verified_fresh"], false);
    assert_eq!(drive.puts_of(SIBLING), 1);
    assert_eq!(
        drive.bytes(SOURCE).as_deref(),
        Some(source_bytes.as_slice()),
        "saving a copy never touches the source object"
    );
    assert_eq!(
        drive.bytes(WORKBOOK),
        Some(refused_draft),
        "saving a copy never rewrites the persisted draft"
    );
    let copy_bytes = drive.bytes(SIBLING).expect("sibling copy written");
    assert!(crate::storage::xlsx_source::is_ooxml_package(&copy_bytes));
}

#[tokio::test(flavor = "current_thread")]
async fn cold_reopen_status_finishes_pending_retry_without_extra_write() {
    let drive = Arc::new(TestDrive::default());
    let sheet = workbook();
    seed_source(&drive, &sheet);
    drive.fail(SOURCE, 1, "simulated storage failure");
    let slow = make_writer(&drive, policy(4, 60_000));
    let state = state_with(&drive, &slow);

    let pending = handle_save_sheet(
        State(state),
        Some(Extension(alice())),
        Json(save_request("after")),
    )
    .await;
    let (http_status, body) = match pending {
        Ok(_) => panic!("the failed write-back must answer 502"),
        Err(error) => error,
    };
    assert_eq!(http_status, StatusCode::BAD_GATEWAY);
    assert_eq!(body.0["code"], "sheet_write_back_pending");
    assert_eq!(body.0["source_update"]["state"], "pending_retry");
    assert_eq!(body.0["source_update"]["retry"]["code"], "storage_failed");
    assert!(drive.has(MARKER), "the owed write is journaled");

    // Simulate the candidate having landed before a crash lost the response.
    let persisted: Spreadsheet =
        serde_json::from_slice(&drive.bytes(WORKBOOK).expect("persisted draft"))
            .expect("persisted workbook parses");
    let candidate = super::produce_xlsx(&persisted)
        .expect("reproduce the candidate package")
        .bytes;
    drive.seed(SOURCE, &candidate);
    assert_eq!(drive.puts_of(SOURCE), 1, "only the failed attempt so far");

    // Cold reopen: a fresh writer/state recovers the marker through the HTTP
    // status handler and sees the candidate already present.
    let restarted = make_writer(&drive, policy(2, 5));
    let restarted_state = state_with(&drive, &restarted);
    let reply = status(restarted_state).await.expect("status recovers").0;
    assert!(reply["pending"] == false);
    assert_eq!(reply["write_back"]["state"], "ok");
    assert_eq!(reply["write_back"]["in_place"], true);
    assert_eq!(reply["source_update"]["state"], "updated_in_place");
    assert_eq!(reply["source_update"]["source_updated"], true);
    assert_eq!(reply["source_update"]["destination"], SOURCE);
    assert_eq!(reply["calculation"]["verified_fresh"], false);
    assert_eq!(
        drive.puts_of(SOURCE),
        1,
        "recovery finishes without another upload"
    );
    assert_eq!(drive.bytes(SOURCE).as_deref(), Some(candidate.as_slice()));
    assert!(!drive.has(MARKER), "the recovered write clears its marker");
}
