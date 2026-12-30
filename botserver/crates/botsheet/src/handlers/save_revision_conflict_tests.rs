//! #3705 — stale full-snapshot and session-flush saves are refused with a
//! typed revision conflict through the real save handler, before any PUT.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::extract::{Extension, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;

use crate::auth::SheetUser;
use crate::handlers::crud::{handle_load_sheet, handle_save_sheet};
use crate::handlers::save_report::SaveReply;
use crate::state::{
    load_sheet_by_id_versioned, sheet_content_digest, ConditionalSheetWriteError, DriveOps,
    SheetObjectVersion, SheetState, StoredSheetObject,
};
use botsheet_core::sessions::SessionStore;
use botsheet_core::types::{CellData, LoadQuery, SaveRequest, Spreadsheet, Worksheet};

const ID: &str = "sheet-3705-collab";
const OWNER: &str = "u-alice";

#[derive(Default)]
struct MemDrive {
    objects: Mutex<HashMap<String, Vec<u8>>>,
    puts: Mutex<usize>,
}

impl MemDrive {
    fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        self.objects.lock().ok()?.get(key).cloned()
    }

    fn put_count(&self) -> usize {
        self.puts.lock().map(|count| *count).unwrap_or(0)
    }

    fn count_put(&self) {
        if let Ok(mut count) = self.puts.lock() {
            *count += 1;
        }
    }
}

#[async_trait]
impl DriveOps for MemDrive {
    async fn put_object(
        &self,
        _bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        self.count_put();
        self.objects
            .lock()
            .map_err(|_| "poisoned".to_string())?
            .insert(key.to_string(), body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.objects
            .lock()
            .map_err(|_| "poisoned".to_string())?
            .get(key)
            .cloned()
            .ok_or_else(|| format!("404 no such object {key}"))
    }

    async fn list_objects(&self, _bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        let map = self.objects.lock().map_err(|_| "poisoned".to_string())?;
        Ok(map
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect())
    }

    async fn delete_object(&self, _bucket: &str, key: &str) -> Result<(), String> {
        self.objects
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
        let mut map = self
            .objects
            .lock()
            .map_err(|_| "poisoned".to_string())?;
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
        self.count_put();
        let digest = sheet_content_digest(&body);
        map.insert(key.to_string(), body);
        Ok(SheetObjectVersion {
            digest: Some(digest),
            ..Default::default()
        })
    }
}

fn state_for(drive: Arc<MemDrive>) -> Arc<SheetState> {
    Arc::new(SheetState {
        drive: Some(drive),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    })
}

fn alice() -> SheetUser {
    SheetUser::verified(OWNER, "Alice")
}

fn workbook_key() -> String {
    format!("{}/{}.json", botsheet_core::state::get_user_sheets_path(OWNER), ID)
}

fn worksheet(value: &str) -> Worksheet {
    let mut worksheet = Worksheet {
        name: "Data".to_string(),
        ..Worksheet::default()
    };
    worksheet.data.insert(
        "0,0".to_string(),
        CellData {
            value: Some(value.to_string()),
            ..CellData::default()
        },
    );
    worksheet
}

fn full_save(id: &str, name: &str, value: &str) -> SaveRequest {
    SaveRequest {
        id: Some(id.to_string()),
        name: Some(name.to_string()),
        worksheets: vec![worksheet(value)],
        action: None,
    }
}

async fn load_as(state: &Arc<SheetState>) -> Spreadsheet {
    let Json(sheet) = handle_load_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        HeaderMap::new(),
        Query(LoadQuery {
            id: Some(ID.to_string()),
        }),
    )
    .await
    .expect("loads the workbook");
    sheet
}

fn conflict_body(result: SaveReply, expected_status: StatusCode) {
    match result {
        Ok(_) => panic!("a stale save must not report success"),
        Err((status, Json(body))) => {
            assert_eq!(status, expected_status);
            assert_eq!(body["code"], "sheet_revision_conflict");
            assert_eq!(body["retryable"], true);
        }
    }
}

#[tokio::test]
async fn stale_full_snapshot_is_refused_before_put_and_reload_retry_succeeds() {
    let drive = Arc::new(MemDrive::default());
    let editor_a = state_for(drive.clone());
    let editor_b = state_for(drive.clone());

    handle_save_sheet(
        State(editor_a.clone()),
        Some(Extension(alice())),
        Json(full_save(ID, "Base", "base")),
    )
    .await
    .expect("base workbook is created");

    let mut sheet_a = load_as(&editor_a).await;
    let mut sheet_b = load_as(&editor_b).await;
    sheet_b.name = "Newer".to_string();
    sheet_b.worksheets = vec![worksheet("newer")];
    handle_save_sheet(
        State(editor_b.clone()),
        Some(Extension(alice())),
        Json(SaveRequest {
            id: Some(ID.to_string()),
            name: Some("Newer".to_string()),
            worksheets: sheet_b.worksheets.clone(),
            action: None,
        }),
    )
    .await
    .expect("the newer editor saves first");

    let newer_bytes = drive.bytes(&workbook_key()).expect("newer bytes stored");
    let (_, newer_version) = load_sheet_by_id_versioned(&editor_b, OWNER, ID)
        .await
        .expect("newer revision readable");
    let puts_after_newer = drive.put_count();

    sheet_a.name = "Stale".to_string();
    sheet_a.worksheets = vec![worksheet("stale")];
    let stale = handle_save_sheet(
        State(editor_a.clone()),
        Some(Extension(alice())),
        Json(SaveRequest {
            id: Some(ID.to_string()),
            name: Some("Stale".to_string()),
            worksheets: sheet_a.worksheets.clone(),
            action: None,
        }),
    )
    .await;
    conflict_body(stale, StatusCode::CONFLICT);
    assert_eq!(
        drive.put_count(),
        puts_after_newer,
        "a stale snapshot must be refused before any PUT"
    );
    assert_eq!(
        drive.bytes(&workbook_key()),
        Some(newer_bytes),
        "the newer workbook bytes are untouched"
    );
    let (stored, stored_version) = load_sheet_by_id_versioned(&editor_b, OWNER, ID)
        .await
        .expect("newer workbook still loads");
    assert_eq!(stored.name, "Newer");
    assert_eq!(stored_version, newer_version, "stored revision is unchanged");

    // A fresh editor opens the newer revision and its retry succeeds.
    let retry_state = state_for(drive.clone());
    let mut retry = load_as(&retry_state).await;
    assert_eq!(retry.name, "Newer");
    retry.name = "Retried".to_string();
    retry.worksheets = vec![worksheet("retried")];
    handle_save_sheet(
        State(retry_state.clone()),
        Some(Extension(alice())),
        Json(SaveRequest {
            id: Some(ID.to_string()),
            name: Some("Retried".to_string()),
            worksheets: retry.worksheets.clone(),
            action: None,
        }),
    )
    .await
    .expect("retry against the current revision succeeds");
    let (stored, _) = load_sheet_by_id_versioned(&retry_state, OWNER, ID)
        .await
        .expect("retry persisted");
    assert_eq!(stored.name, "Retried");
}

#[tokio::test]
async fn stale_session_flush_save_is_refused_with_typed_conflict() {
    let drive = Arc::new(MemDrive::default());
    let editor_a = state_for(drive.clone());
    let editor_b = state_for(drive.clone());
    handle_save_sheet(
        State(editor_a.clone()),
        Some(Extension(alice())),
        Json(full_save(ID, "Base", "base")),
    )
    .await
    .expect("base workbook is created");
    let _ = load_as(&editor_a).await;
    let _ = load_as(&editor_b).await;

    let mut sheet_b = load_as(&editor_b).await;
    sheet_b.name = "Newer".to_string();
    sheet_b.worksheets = vec![worksheet("newer")];
    handle_save_sheet(
        State(editor_b.clone()),
        Some(Extension(alice())),
        Json(SaveRequest {
            id: Some(ID.to_string()),
            name: Some("Newer".to_string()),
            worksheets: sheet_b.worksheets.clone(),
            action: None,
        }),
    )
    .await
    .expect("newer editor saves first");
    let newer_bytes = drive.bytes(&workbook_key()).expect("newer bytes stored");
    let puts_after_newer = drive.put_count();

    let stale_flush = handle_save_sheet(
        State(editor_a.clone()),
        Some(Extension(alice())),
        Json(SaveRequest {
            id: Some(ID.to_string()),
            name: Some("Stale flush".to_string()),
            worksheets: Vec::new(),
            action: None,
        }),
    )
    .await;
    conflict_body(stale_flush, StatusCode::CONFLICT);
    assert_eq!(
        drive.put_count(),
        puts_after_newer,
        "the stale flush must not issue any PUT"
    );
    assert_eq!(
        drive.bytes(&workbook_key()),
        Some(newer_bytes),
        "the newer workbook bytes are untouched"
    );
}
