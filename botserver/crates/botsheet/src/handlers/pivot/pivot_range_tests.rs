//! #4204 — reversed pivot ranges are refused with a typed 400 and no mutation.

use super::handle_pivot;
use crate::auth::SheetUser;
use crate::types::{PivotRequest, Spreadsheet};
use async_trait::async_trait;
use axum::extract::State;
use axum::{Extension, Json};
use botsheet_core::state::{DriveOps, SheetState};
use botsheet_core::types::{CellData, Worksheet};
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Default)]
struct MemoryDrive {
    objects: Mutex<HashMap<String, Vec<u8>>>,
}

impl MemoryDrive {
    fn objects(&self) -> MutexGuard<'_, HashMap<String, Vec<u8>>> {
        self.objects
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[async_trait]
impl DriveOps for MemoryDrive {
    async fn put_object(
        &self,
        _bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        self.objects().insert(key.to_string(), body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.objects()
            .get(key)
            .cloned()
            .ok_or_else(|| format!("no such object {key}"))
    }

    async fn list_objects(&self, _bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        let mut keys: Vec<String> = self
            .objects()
            .keys()
            .filter(|key| key.starts_with(prefix))
            .cloned()
            .collect();
        keys.sort();
        Ok(keys)
    }

    async fn delete_object(&self, _bucket: &str, key: &str) -> Result<(), String> {
        self.objects().remove(key);
        Ok(())
    }
}

fn text(value: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        ..CellData::default()
    }
}

fn workbook() -> Spreadsheet {
    let mut data = HashMap::new();
    for (row, values) in [
        (0u32, ["Region", "Sales"]),
        (1, ["East", "-40"]),
        (2, ["West", "80"]),
        (3, ["East", "50"]),
    ] {
        for (column, value) in values.iter().enumerate() {
            data.insert(format!("{row},{column}"), text(*value));
        }
    }
    let now = chrono::Utc::now();
    Spreadsheet {
        id: "book".to_string(),
        name: "QA".to_string(),
        owner_id: "u-1".to_string(),
        worksheets: vec![Worksheet {
            name: "Sheet1".to_string(),
            data,
            ..Worksheet::default()
        }],
        created_at: now,
        updated_at: now,
        named_ranges: None,
        external_links: None,
        source_bucket: None,
        source_path: None,
        source_bytes: None,
        acl: HashMap::new(),
    }
}

async fn seeded_state() -> (Arc<SheetState>, Arc<MemoryDrive>) {
    const KEY: &str = "users/u-1/sheets/book.json";
    let drive = Arc::new(MemoryDrive::default());
    let drive_ops: Arc<dyn DriveOps> = drive.clone();
    let state = Arc::new(SheetState::new(Some(drive_ops)));
    drive
        .put_object(
            "gbo",
            KEY,
            serde_json::to_vec(&workbook()).expect("workbook json"),
            "application/json",
        )
        .await
        .expect("seed workbook");
    (state, drive)
}

#[tokio::test]
async fn reversed_pivot_range_is_refused_without_sheet_or_pivot_mutation() {
    let (state, drive) = seeded_state().await;
    let before = drive
        .get_object("gbo", "users/u-1/sheets/book.json")
        .await
        .expect("seeded workbook");
    for range in ["C4:A1", "B1:A2", "A1:A1", "NOTARANGE"] {
        let request: PivotRequest = serde_json::from_value(json!({
            "sheet_id": "book",
            "worksheet_index": 0,
            "worksheet_name": "Sheet1",
            "source_range": range,
            "rows": ["Region"],
            "values": [{ "field": "Sales", "agg": "SUM" }],
            "name": "Bad Pivot",
            "mode": "insert",
            "destination": { "type": "new" }
        }))
        .expect("pivot request");
        let error = handle_pivot(
            State(Arc::clone(&state)),
            Some(Extension(SheetUser::verified("u-1", "Tester"))),
            Json(request),
        )
        .await
        .expect_err("invalid pivot range must be refused");
        assert_eq!(error.0, axum::http::StatusCode::BAD_REQUEST);
        let body = error.1;
        assert_eq!(body.0["code"], json!("pivot_invalid_range"));
        let after = drive
            .get_object("gbo", "users/u-1/sheets/book.json")
            .await
            .expect("saved workbook");
        assert_eq!(after, before, "rejected pivot must not persist");
        let session = state
            .sessions
            .get_or_load(&state, "u-1", "book")
            .await
            .expect("session");
        assert_eq!(session.sheet.read().await.worksheets.len(), 1);
    }
}
