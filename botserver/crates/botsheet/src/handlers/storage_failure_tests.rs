//! #3731 — a failed storage read must never replace an existing workbook.
//!
//! Opening a workbook after the storage read failed used to leave the client
//! bound to an id it had not loaded. The next cell edit or save then saw the
//! read failure, treated it as "no such workbook", materialised a blank
//! document under the same id and persisted it — so a transient Drive failure
//! emptied the file. These tests pin the distinction the handlers must keep:
//! * a read that failed aborts the write with a retryable error and leaves the
//!   stored workbook byte-for-byte intact;
//! * only a genuinely absent workbook may become a fresh draft (#3052).
//! `FailingReadDrive` is an in-memory `DriveOps`, so no server, database or
//! Drive is involved.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;

use crate::auth::SheetUser;
use crate::handlers::cell_ops::handle_update_cell;
use crate::handlers::crud::{handle_load_sheet, handle_save_sheet};
use crate::handlers::save_report::SaveReply;
use crate::state::{DriveOps, SheetState};
use botsheet_core::sessions::SessionStore;
use botsheet_core::types::{
    CellData, CellUpdateRequest, LoadQuery, SaveRequest, Spreadsheet, Worksheet,
};

/// Key of the workbook used by every case.
const SHEET_ID: &str = "4b6f4c1e-0000-4000-8000-000000003731";

/// In-memory Drive whose reads can be made to fail after the workbook is
/// seeded, while writes keep working (that is the dangerous combination).
struct FailingReadDrive {
    objects: Mutex<HashMap<String, Vec<u8>>>,
    read_error: Mutex<Option<String>>,
    writes: Mutex<usize>,
}

impl Default for FailingReadDrive {
    fn default() -> Self {
        Self {
            objects: Mutex::new(HashMap::new()),
            read_error: Mutex::new(None),
            writes: Mutex::new(0),
        }
    }
}

impl FailingReadDrive {
    fn lock_objects(&self) -> std::sync::MutexGuard<'_, HashMap<String, Vec<u8>>> {
        match self.objects.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn write_count(&self) -> usize {
        match self.writes.lock() {
            Ok(guard) => *guard,
            Err(poisoned) => *poisoned.into_inner(),
        }
    }

    fn fail_reads(&self, fail: bool) {
        if fail {
            self.fail_reads_with("S3 GET failed with status 503 Service Unavailable");
        } else if let Ok(mut error) = self.read_error.lock() {
            *error = None;
        }
    }

    fn fail_reads_with(&self, error: &str) {
        if let Ok(mut slot) = self.read_error.lock() {
            *slot = Some(error.to_string());
        }
    }

    fn stored(&self, key: &str) -> Option<Vec<u8>> {
        self.lock_objects().get(key).cloned()
    }
}

#[async_trait]
impl DriveOps for FailingReadDrive {
    async fn put_object(
        &self,
        _bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        if let Ok(mut count) = self.writes.lock() {
            *count += 1;
        }
        self.lock_objects().insert(key.to_string(), body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        let error = match self.read_error.lock() {
            Ok(slot) => slot.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        if let Some(error) = error {
            return Err(error);
        }
        self.stored(key)
            .ok_or_else(|| format!("404 no such object {key}"))
    }

    async fn list_objects(&self, _bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        let mut keys: Vec<String> = self
            .lock_objects()
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect();
        keys.sort();
        Ok(keys)
    }

    async fn delete_object(&self, _bucket: &str, key: &str) -> Result<(), String> {
        self.lock_objects().remove(key);
        Ok(())
    }
}

fn workbook_key(sheet_id: &str) -> String {
    format!("users/u-alice/sheets/{sheet_id}.json")
}

fn sheet_with_content() -> Spreadsheet {
    let mut worksheet = Worksheet {
        name: "Budget".to_string(),
        ..Worksheet::default()
    };
    // `Worksheet::data` is keyed by `"row,col"` (botsheet-core types/core.rs).
    worksheet.data.insert(
        "0,0".to_string(),
        CellData {
            value: Some("keep me".to_string()),
            ..CellData::default()
        },
    );
    Spreadsheet {
        id: SHEET_ID.to_string(),
        name: "Budget".to_string(),
        owner_id: "u-alice".to_string(),
        worksheets: vec![worksheet],
        created_at: Utc::now(),
        updated_at: Utc::now(),
        named_ranges: None,
        external_links: None,
        source_bucket: None,
        source_path: None,
        source_bytes: None,
        acl: HashMap::new(),
    }
}

fn seed(drive: &Arc<FailingReadDrive>) {
    let body = serde_json::to_vec(&sheet_with_content()).expect("workbook serializes");
    drive
        .lock_objects()
        .insert(workbook_key(SHEET_ID), body);
}

fn state(drive: &Arc<FailingReadDrive>) -> Arc<SheetState> {
    Arc::new(SheetState {
        drive: Some(drive.clone()),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    })
}

fn alice() -> SheetUser {
    SheetUser::verified("u-alice", "Alice")
}

fn stored_cell_value(drive: &Arc<FailingReadDrive>) -> Option<String> {
    let bytes = drive.stored(&workbook_key(SHEET_ID))?;
    let sheet: Spreadsheet = serde_json::from_slice(&bytes).ok()?;
    sheet
        .worksheets
        .first()?
        .data
        .get("0,0")?
        .value
        .clone()
}

fn assert_retryable_refusal(
    result: Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)>,
) {
    match result {
        Ok(_) => panic!("a failed read must not report a successful save"),
        Err((status, body)) => {
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(body.0["code"], "sheet_storage_unavailable");
            assert_eq!(body.0["retryable"], true);
        }
    }
}

#[test]
fn only_absence_counts_as_not_found() {
    use botsheet_core::state::drive_error_is_not_found;
    assert!(drive_error_is_not_found("404 no such object users/alice/sheets/x.json"));
    assert!(drive_error_is_not_found(
        "S3 GET failed with status 404 Not Found for gbo/users/alice/sheets/x.json"
    ));
    assert!(!drive_error_is_not_found(
        "S3 GET failed with status 503 Service Unavailable for gbo/users/alice/sheets/x.json"
    ));
    assert!(!drive_error_is_not_found("request timed out after 8s"));
}

#[tokio::test]
async fn failed_read_on_cell_edit_keeps_the_existing_workbook() {
    let drive = Arc::new(FailingReadDrive::default());
    seed(&drive);
    drive.fail_reads(true);
    let state = state(&drive);

    let result = handle_update_cell(
        State(state),
        Some(Extension(alice())),
        Json(CellUpdateRequest {
            sheet_id: SHEET_ID.to_string(),
            worksheet_index: 0,
            row: 0,
            col: 1,
            value: "typed after failure".to_string(),
            formula: None,
            text: None,
            since: None,
        }),
    )
    .await;

    match result {
        Ok(_) => panic!("the edit must be refused while the read fails"),
        Err((status, body)) => {
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(body.0["code"], "sheet_storage_unavailable");
            assert_eq!(body.0["retryable"], true);
        }
    }
    assert_eq!(
        drive.write_count(),
        0,
        "a refused edit must not write any workbook"
    );
    assert_eq!(
        stored_cell_value(&drive).as_deref(),
        Some("keep me"),
        "the stored cell must be untouched"
    );
}

#[tokio::test]
async fn failed_read_on_open_is_a_retryable_error() {
    let drive = Arc::new(FailingReadDrive::default());
    seed(&drive);
    drive.fail_reads(true);
    let state = state(&drive);

    let result = handle_load_sheet(
        State(state),
        Some(Extension(alice())),
        axum::http::HeaderMap::new(),
        axum::extract::Query(LoadQuery {
            id: Some(SHEET_ID.to_string()),
        }),
    )
    .await;

    match result {
        Ok(_) => panic!("a failed read must not report a loaded workbook"),
        Err((status, body)) => {
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(body.0["code"], "sheet_storage_unavailable");
            assert_eq!(body.0["retryable"], true);
        }
    }
    assert_eq!(stored_cell_value(&drive).as_deref(), Some("keep me"));
}

#[tokio::test]
async fn failed_read_on_session_flush_keeps_the_existing_workbook() {
    let drive = Arc::new(FailingReadDrive::default());
    seed(&drive);
    drive.fail_reads(true);
    let state = state(&drive);

    let result = handle_save_sheet(
        State(state),
        Some(Extension(alice())),
        Json(SaveRequest {
            id: Some(SHEET_ID.to_string()),
            name: Some("Budget".to_string()),
            worksheets: Vec::new(),
            action: None,
        }),
    )
    .await;

    assert_retryable_refusal(result);
    assert_eq!(
        drive.write_count(),
        0,
        "a flush after a failed read must not persist a blank draft"
    );
    assert_eq!(stored_cell_value(&drive).as_deref(), Some("keep me"));
}

#[tokio::test]
async fn failed_read_on_full_snapshot_keeps_the_existing_workbook() {
    let drive = Arc::new(FailingReadDrive::default());
    seed(&drive);
    drive.fail_reads(true);
    let state = state(&drive);

    // This is exactly what a grid bound to an unloaded workbook posts: a full
    // snapshot with an empty worksheet.
    let result = handle_save_sheet(
        State(state),
        Some(Extension(alice())),
        Json(SaveRequest {
            id: Some(SHEET_ID.to_string()),
            name: Some("Budget".to_string()),
            worksheets: vec![Worksheet::default()],
            action: None,
        }),
    )
    .await;

    assert_retryable_refusal(result);
    assert_eq!(
        drive.write_count(),
        0,
        "a full save after a failed read must not replace the workbook"
    );
    assert_eq!(stored_cell_value(&drive).as_deref(), Some("keep me"));
}

/// Posts the empty-snapshot save a grid bound to an unloaded workbook sends.
fn snapshot_save(sheet_state: Arc<SheetState>) -> impl std::future::Future<Output = SaveReply> {
    handle_save_sheet(
        State(sheet_state),
        Some(Extension(alice())),
        Json(SaveRequest {
            id: Some(SHEET_ID.to_string()),
            name: Some("Budget".to_string()),
            worksheets: vec![Worksheet::default()],
            action: None,
        }),
    )
}

#[tokio::test]
async fn failed_read_timeout_keeps_the_existing_workbook() {
    let drive = Arc::new(FailingReadDrive::default());
    seed(&drive);
    // A timeout carries no absence marker, so it must refuse like any 5xx.
    drive.fail_reads_with("request timed out after 8s");
    let result = snapshot_save(state(&drive)).await;

    assert_retryable_refusal(result);
    assert_eq!(drive.write_count(), 0, "a timed-out read must not write");
    assert_eq!(stored_cell_value(&drive).as_deref(), Some("keep me"));
}

#[tokio::test]
async fn invalid_stored_json_is_not_an_absent_workbook() {
    let drive = Arc::new(FailingReadDrive::default());
    let corrupted = b"{ this is not a workbook".to_vec();
    drive.lock_objects().insert(workbook_key(SHEET_ID), corrupted.clone());
    let result = snapshot_save(state(&drive)).await;

    assert_retryable_refusal(result);
    assert_eq!(drive.write_count(), 0, "undecodable data must not replace the workbook");
    assert_eq!(
        drive.stored(&workbook_key(SHEET_ID)),
        Some(corrupted),
        "the invalid stored bytes are left untouched"
    );
}

#[tokio::test]
async fn absent_workbook_is_still_created_for_a_new_id() {
    let drive = Arc::new(FailingReadDrive::default());
    let state = state(&drive);
    let new_id = "0d7c2a11-0000-4000-8000-000000003731";

    // Reads answer the ordinary 404 for this id: only that may become a draft.
    let result = handle_update_cell(
        State(state.clone()),
        Some(Extension(alice())),
        Json(CellUpdateRequest {
            sheet_id: new_id.to_string(),
            worksheet_index: 0,
            row: 0,
            col: 0,
            value: "first edit".to_string(),
            formula: None,
            text: None,
            since: None,
        }),
    )
    .await;

    assert!(
        result.is_ok(),
        "a brand-new sheet id must still accept its first edit: {result:?}"
    );
    // The handler answers as soon as the session holds the edit; the workbook
    // reaches Drive through the session's 600 ms debounced autosave
    // (`schedule_save`), so a real client sees the write on the next read.
    // Flush it here instead of sleeping, so the assertion is deterministic.
    let session = state
        .sessions
        .get_or_load(&state, "u-alice", new_id)
        .await
        .expect("the edited session stays registered");
    session
        .persist_now(&state)
        .await
        .expect("the first edit is persisted");
    let bytes = drive
        .stored(&format!("users/u-alice/sheets/{new_id}.json"))
        .expect("the new workbook is persisted");
    let sheet: Spreadsheet = serde_json::from_slice(&bytes).expect("persisted workbook parses");
    assert_eq!(
        sheet.worksheets[0].data.get("0,0").and_then(|c| c.value.as_deref()),
        Some("first edit")
    );
}
