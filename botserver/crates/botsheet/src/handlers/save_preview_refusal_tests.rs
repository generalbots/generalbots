//! #4687 — a save against a first-viewport preview must be refused with the
//! typed `sheet_preview_incomplete` error instead of persisting a partial
//! workbook, and the retained source package must remain untouched.

#![cfg(feature = "xlsx")]

use crate::auth::SheetUser;
use crate::handlers::crud::handle_save_sheet;
use crate::storage::xlsx_first_window::{
    build_preview_sheet, is_preview_sheet, mark_preview, XlsxWindowRange,
};
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::Json;
use botsheet_core::engine::value::CellValue;
use botsheet_core::sessions::SessionStore;
use botsheet_core::state::{DriveOps, SheetState};
use botsheet_core::types::{CellData, SaveRequest, Worksheet};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const OWNER: &str = "u-alice";
const ID: &str = "preview-big";
const SOURCE: &str = "users/u-alice/drive/big.xlsx";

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

fn alice() -> SheetUser {
    SheetUser::verified(OWNER, "Alice")
}

/// A 61-row workbook exceeds the 60-row first viewport, so the preview is an
/// incomplete window rather than the full workbook.
fn incomplete_workbook_bytes() -> Vec<u8> {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let worksheet = workbook.add_worksheet();
    worksheet.set_name("Data").expect("sheet name");
    for row in 0..61u32 {
        worksheet
            .write_number(row, 0, f64::from(row))
            .expect("cell");
    }
    workbook.save_to_buffer().expect("xlsx bytes")
}

fn edited_worksheet() -> Worksheet {
    let mut worksheet = Worksheet {
        name: "Data".to_string(),
        ..Worksheet::default()
    };
    worksheet.data.insert(
        "0,0".to_string(),
        CellData {
            value: Some("partial edit".to_string()),
            typed: Some(CellValue::Text("partial edit".to_string())),
            ..CellData::default()
        },
    );
    worksheet
}

fn assert_preview_refusal(
    result: Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)>,
) {
    match result {
        Ok(_) => panic!("a save against a first-viewport preview must be refused"),
        Err((status, body)) => {
            assert_eq!(status, StatusCode::CONFLICT);
            assert_eq!(body.0["code"], "sheet_preview_incomplete");
            let error = body.0["error"].as_str().unwrap_or_default();
            assert!(error.contains("first-viewport preview"), "{error}");
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn save_against_incomplete_first_viewport_preview_is_refused_and_preserves_source() {
    let bytes = incomplete_workbook_bytes();
    let (mut preview, window) = build_preview_sheet(
        bytes.clone(),
        XlsxWindowRange::first_viewport(),
        ID.to_string(),
        "Big".to_string(),
        OWNER.to_string(),
        "gbo".to_string(),
        SOURCE.to_string(),
    )
    .expect("build preview");
    assert!(window.truncated, "fixture must produce an incomplete preview");
    assert!(!window.complete());
    mark_preview(&mut preview);
    assert!(is_preview_sheet(&preview));

    let drive = Arc::new(MemDrive::default());
    drive.seed(SOURCE, &bytes);
    let before = drive.get(SOURCE).expect("source seeded");
    let state = Arc::new(SheetState {
        drive: Some(drive.clone()),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    });
    state.sessions.insert(OWNER, ID, preview).await;

    let full_snapshot = handle_save_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(SaveRequest {
            id: Some(ID.to_string()),
            name: Some("Big".to_string()),
            worksheets: vec![edited_worksheet()],
            action: None,
        }),
    )
    .await;
    assert_preview_refusal(full_snapshot);
    assert!(
        drive.puts().is_empty(),
        "a refused preview save must not persist a partial workbook"
    );
    assert_eq!(
        drive.get(SOURCE).as_deref(),
        Some(before.as_slice()),
        "the retained source bytes must stay untouched"
    );

    let flush = handle_save_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(SaveRequest {
            id: Some(ID.to_string()),
            name: None,
            worksheets: Vec::new(),
            action: None,
        }),
    )
    .await;
    assert_preview_refusal(flush);
    assert!(
        drive.puts().is_empty(),
        "a refused preview flush must not write the working copy"
    );
    assert_eq!(
        drive.get(SOURCE).as_deref(),
        Some(before.as_slice()),
        "the retained source bytes must stay untouched after the flush attempt"
    );
}
