//! #4690 — `POST /api/sheet/save-copy` authorisation, exact destination and
//! refusal cases, using an in-memory Drive and a typed status stub.

#![cfg(feature = "xlsx")]

use super::{handle_save_copy, SaveCopyRequest};
use crate::auth::SheetUser;
use crate::state::{DriveOps, SaveBackState, SaveBackWriter, SheetState};
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::Json;
use botsheet_core::sessions::SessionStore;
use botsheet_core::state::SaveBackCode;
use botsheet_core::types::{SheetSaveOutcome, Spreadsheet};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const OWNER: &str = "u-alice";
const ID: &str = "s1";
const SOURCE: &str = "users/u-alice/drive/budget.xlsx";
const SIBLING: &str = "users/u-alice/drive/budget.gbsheet.xlsx";
const WORKBOOK: &str = "users/u-alice/sheets/s1.json";

#[derive(Default)]
struct MemDrive {
    objects: Mutex<HashMap<String, Vec<u8>>>,
    puts: Mutex<Vec<String>>,
}

impl MemDrive {
    fn seed(&self, key: &str, bytes: &[u8]) {
        self.objects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.to_string(), bytes.to_vec());
    }

    fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.objects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .cloned()
    }

    fn puts(&self) -> Vec<String> {
        self.puts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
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
        self.puts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(key.to_string());
        self.seed(key, &body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.get(key)
            .ok_or_else(|| format!("404 no such object {key}"))
    }

    async fn list_objects(&self, _bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        let mut keys: Vec<String> = self
            .objects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect();
        keys.sort();
        Ok(keys)
    }

    async fn delete_object(&self, _bucket: &str, key: &str) -> Result<(), String> {
        self.objects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(key);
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

fn denied(path: &str) -> SaveBackState {
    SaveBackState::Failed {
        code: SaveBackCode::WriteDenied,
        attempts: 1,
        path: path.to_string(),
    }
}

fn alice() -> SheetUser {
    SheetUser::verified(OWNER, "Alice")
}

fn workbook(source_path: &str) -> Spreadsheet {
    let mut sheet = crate::storage::create_new_spreadsheet(OWNER);
    sheet.id = ID.to_string();
    sheet.name = "Budget".to_string();
    sheet.source_bucket = Some("gbo".to_string());
    sheet.source_path = Some(source_path.to_string());
    sheet
}

fn state_with_status(
    drive: &Arc<MemDrive>,
    status: SaveBackState,
    seed_path: &str,
) -> Arc<SheetState> {
    let bytes = serde_json::to_vec(&workbook(seed_path)).expect("workbook json");
    drive.seed(WORKBOOK, &bytes);
    Arc::new(SheetState {
        drive: Some(drive.clone()),
        on_save: Some(Arc::new(StubWriter(status))),
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    })
}

fn req(destination: Option<&str>) -> SaveCopyRequest {
    SaveCopyRequest {
        id: Some(ID.to_string()),
        destination: destination.map(str::to_string),
    }
}

type HandlerReply = Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)>;

fn expect_err(result: HandlerReply) -> (StatusCode, serde_json::Value) {
    match result {
        Ok(_) => panic!("the request must be refused"),
        Err((status, body)) => (status, body.0),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn anonymous_request_is_unauthorized_and_writes_nothing() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with_status(&drive, denied(SIBLING), SOURCE);
    let error = handle_save_copy(State(state), None, Json(req(Some(SIBLING)))).await;
    let (status, body) = expect_err(error);
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "sheet_unauthenticated");
    assert!(drive.puts().is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn denied_source_writes_the_verified_candidate_to_the_exact_sibling() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with_status(&drive, denied(SIBLING), SOURCE);
    let before = drive.get(WORKBOOK).expect("workbook seeded");
    let reply = handle_save_copy(
        State(state),
        Some(Extension(alice())),
        Json(req(Some(SIBLING))),
    )
    .await
    .expect("save copy succeeds");
    let body = reply.0;
    assert_eq!(body["success"], true);
    assert_eq!(body["source_updated"], false);
    let expected_message = format!("Saved a copy to {SIBLING}");
    assert_eq!(body["message"].as_str(), Some(expected_message.as_str()));
    assert_eq!(body["copy"]["action"], "save_copy");
    assert_eq!(body["copy"]["destination"], SIBLING);
    assert_eq!(body["copy"]["source_path"], SOURCE);
    assert_eq!(body["copy"]["reason"], "source_read_only");
    assert_eq!(body["source_update"]["state"], "failed");
    assert_eq!(body["source_update"]["copy_action"]["destination"], SIBLING);
    assert_eq!(drive.puts(), vec![SIBLING.to_string()]);
    assert!(drive.get(SOURCE).is_none(), "the source is not written");
    assert_eq!(drive.get(WORKBOOK).as_deref(), Some(before.as_slice()));
    let copy = drive.get(SIBLING).expect("sibling written");
    assert!(crate::storage::xlsx_source::is_ooxml_package(&copy));
}

#[tokio::test(flavor = "current_thread")]
async fn destination_omitted_still_uses_the_canonical_sibling() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with_status(&drive, denied(SIBLING), SOURCE);
    let reply = handle_save_copy(State(state), Some(Extension(alice())), Json(req(None)))
        .await
        .expect("save copy succeeds with computed destination");
    assert_eq!(reply.0["copy"]["destination"], SIBLING);
    assert!(drive.get(SIBLING).is_some());
}

#[tokio::test(flavor = "current_thread")]
async fn existing_destination_is_refused_without_overwriting() {
    let drive = Arc::new(MemDrive::default());
    drive.seed(SIBLING, b"existing copy");
    let state = state_with_status(&drive, denied(SIBLING), SOURCE);
    let error = handle_save_copy(
        State(state),
        Some(Extension(alice())),
        Json(req(Some(SIBLING))),
    )
    .await;
    let (status, body) = expect_err(error);
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "sheet_copy_destination_exists");
    assert_eq!(body["destination"], SIBLING);
    assert_eq!(drive.get(SIBLING).as_deref(), Some(&b"existing copy"[..]));
    assert!(drive.puts().is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn mismatched_or_unsafe_destination_is_refused() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with_status(&drive, denied(SIBLING), SOURCE);
    let error = handle_save_copy(
        State(state),
        Some(Extension(alice())),
        Json(req(Some("users/u-alice/drive/other.xlsx"))),
    )
    .await;
    let (status, body) = expect_err(error);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["code"], "sheet_copy_destination_mismatch");
    assert_eq!(body["destination"], SIBLING);
    assert!(drive.puts().is_empty());

    let unsafe_source = "users/u-alice/drive/../budget.xlsx";
    let unsafe_target = "users/u-alice/drive/../budget.gbsheet.xlsx";
    let drive = Arc::new(MemDrive::default());
    let state = state_with_status(&drive, denied(unsafe_target), unsafe_source);
    let error = handle_save_copy(State(state), Some(Extension(alice())), Json(req(None))).await;
    let (status, body) = expect_err(error);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["code"], "sheet_copy_destination_unsafe");
    assert!(drive.puts().is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn foreign_owner_path_is_forbidden() {
    let drive = Arc::new(MemDrive::default());
    let foreign_source = "users/u-bob/drive/budget.xlsx";
    let foreign_sibling = "users/u-bob/drive/budget.gbsheet.xlsx";
    let state = state_with_status(&drive, denied(foreign_sibling), foreign_source);
    let error = handle_save_copy(
        State(state),
        Some(Extension(alice())),
        Json(req(Some(foreign_sibling))),
    )
    .await;
    let (status, body) = expect_err(error);
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "sheet_copy_forbidden");
    assert!(drive.puts().is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn non_denied_write_back_state_cannot_use_the_copy_endpoint() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with_status(&drive, SaveBackState::ok(1, SIBLING, false), SOURCE);
    let error = handle_save_copy(
        State(state),
        Some(Extension(alice())),
        Json(req(Some(SIBLING))),
    )
    .await;
    let (status, body) = expect_err(error);
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "sheet_copy_not_available");
    assert!(drive.puts().is_empty());
}
