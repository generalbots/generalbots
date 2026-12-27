//! End-to-end pivot workflow tests (#4213/#4215/#4216).

use super::super::handle_pivot;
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
        self.objects.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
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

fn shared_workbook() -> Spreadsheet {
    let mut data = HashMap::new();
    for (row, values) in [
        (0u32, ["Region", "Sales", "Cost", "OrderID"]),
        (1, ["East", "-40", "5", "X1"]),
        (2, ["West", "80", "12", "X2"]),
        (3, ["East", "50", "4", "X3"]),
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

async fn seeded_state(book: Spreadsheet) -> (Arc<SheetState>, Arc<MemoryDrive>) {
    const KEY: &str = "users/u-1/sheets/book.json";
    let drive = Arc::new(MemoryDrive::default());
    let drive_ops: Arc<dyn DriveOps> = drive.clone();
    let state = Arc::new(SheetState::new(Some(drive_ops)));
    drive
        .put_object(
            "gbo",
            KEY,
            serde_json::to_vec(&book).expect("workbook json"),
            "application/json",
        )
        .await
        .expect("seed workbook");
    (state, drive)
}

async fn call_pivot(
    state: &Arc<SheetState>,
    body: serde_json::Value,
) -> serde_json::Value {
    let request: PivotRequest = serde_json::from_value(body).expect("pivot request");
    let user = SheetUser::verified("u-1", "Tester");
    let Json(answer) = handle_pivot(
        State(Arc::clone(state)),
        Some(Extension(user)),
        Json(request),
    )
    .await
    .expect("pivot succeeds");
    answer
}

async fn saved_workbook(drive: &MemoryDrive) -> Spreadsheet {
    let bytes = drive
        .get_object("gbo", "users/u-1/sheets/book.json")
        .await
        .expect("saved workbook");
    serde_json::from_slice(&bytes).expect("workbook json")
}

#[tokio::test]
async fn preview_is_read_only_and_filters_all_totals_with_multiple_measures() {
    let (state, drive) = seeded_state(shared_workbook()).await;
    let answer = call_pivot(
        &state,
        json!({
            "sheet_id": "book",
            "worksheet_index": 0,
            "worksheet_name": "Sheet1",
            "source_range": "A1:D4",
            "rows": ["Region"],
            "cols": [],
            "values": [
                { "field": "Sales", "agg": "SUM" },
                { "field": "OrderID", "agg": "COUNT" }
            ],
            "filters": [{ "field_id": "col:0", "field": "Region", "operator": "exclude", "values": ["West"] }],
            "mode": "preview",
            "preview": true
        }),
    )
    .await;
    assert_eq!(answer["preview"], json!(true));
    assert_eq!(answer["persisted"], json!(false));
    assert_eq!(answer["result"]["rowKeys"], json!(["East"]));
    assert_eq!(answer["result"]["grandTotal"], json!([10.0, 2.0]));
    assert_eq!(answer["result"]["rowTotals"]["East"], json!([10.0, 2.0]));
    assert_eq!(answer["result"]["filters"][0]["operator"], json!("exclude"));
    let persisted = saved_workbook(&drive).await;
    assert_eq!(persisted.worksheets.len(), 1, "preview creates no worksheet");
}

#[tokio::test]
async fn insert_refresh_and_xlsx_reopen_keep_exact_values_and_native_parts() {
    let (state, drive) = seeded_state(shared_workbook()).await;
    let inserted = call_pivot(
        &state,
        json!({
            "sheet_id": "book",
            "worksheet_index": 0,
            "worksheet_name": "Sheet1",
            "source_range": "A1:D4",
            "rows": ["Region"],
            "cols": [],
            "row_fields": [{ "field_id": "col:0", "field": "Region" }],
            "values": [{ "field": "Sales", "agg": "SUM" }],
            "definition": {
                "rows": [{ "field_id": "col:0", "field": "Region" }],
                "cols": [],
                "values": [{ "field_id": "col:1", "field": "Sales", "agg": "SUM" }],
                "filters": []
            },
            "name": "By Region",
            "mode": "insert",
            "destination": { "type": "new", "start_cell": "A1" },
            "source_version": 7
        }),
    )
    .await;
    assert_eq!(inserted["worksheet_index"], json!(1));
    assert_eq!(inserted["worksheet_name"], json!("By Region"));
    assert_eq!(inserted["save_outcome"], json!("saved"));
    assert_eq!(inserted["native_persistence"], json!(true));
    assert_eq!(inserted["result"]["grandTotal"], json!(90.0));
    let pivot_id = inserted["pivot_id"].as_str().expect("pivot id").to_string();
    let after_insert = saved_workbook(&drive).await;
    assert_eq!(after_insert.worksheets.len(), 2);
    assert_eq!(
        after_insert.worksheets[1].data["1,1"].value.as_deref(),
        Some("10")
    );
    assert_eq!(
        after_insert.worksheets[1].data["2,1"].value.as_deref(),
        Some("80")
    );
    assert_eq!(
        after_insert.worksheets[1].data["3,1"].value.as_deref(),
        Some("90")
    );
    let pivot_model = after_insert.worksheets[1]
        .pivots
        .as_ref()
        .and_then(|pivots| pivots.first())
        .expect("saved pivot definition");
    assert_eq!(pivot_model.source.sheet.as_deref(), Some("Sheet1"));
    assert_eq!(pivot_model.source.range.as_deref(), Some("A1:D4"));
    assert_eq!(pivot_model.fields.len(), 2);

    // Edit B4 from 50 to 60 in the live session, then refresh in place.
    let session = state
        .sessions
        .get_or_load(&state, "u-1", "book")
        .await
        .expect("session");
    {
        let mut sheet = session.sheet.write().await;
        sheet.worksheets[0].data.insert("3,1".to_string(), text("60"));
    }
    let refreshed = call_pivot(
        &state,
        json!({
            "sheet_id": "book",
            "pivot_id": pivot_id,
            "name": "By Region",
            "mode": "refresh",
            "destination": {
                "type": "existing",
                "worksheet_index": 1,
                "worksheet_name": "By Region",
                "start_cell": "A1",
                "overwrite": true
            },
            "preserve_formatting": true
        }),
    )
    .await;
    assert_eq!(refreshed["result"]["grandTotal"], json!(100.0));
    assert_eq!(refreshed["result"]["rowTotals"]["East"], json!(20.0));
    assert_eq!(refreshed["result"]["rowTotals"]["West"], json!(80.0));
    let after_refresh = saved_workbook(&drive).await;
    assert_eq!(after_refresh.worksheets.len(), 2, "refresh creates no new tab");
    assert_eq!(
        after_refresh.worksheets[0].data["3,1"].value.as_deref(),
        Some("60"),
        "source cell stays intact"
    );
    assert_eq!(
        after_refresh.worksheets[1].data["1,1"].value.as_deref(),
        Some("20")
    );
    assert_eq!(
        after_refresh.worksheets[1].data["2,1"].value.as_deref(),
        Some("80")
    );
    assert_eq!(
        after_refresh.worksheets[1].data["3,1"].value.as_deref(),
        Some("100")
    );

    let produced = crate::storage::produce_xlsx(&after_refresh).expect("export");
    let reopened = crate::storage::import_spreadsheet_bytes(
        &produced.bytes,
        "again.xlsx",
        "u-1",
    )
    .expect("reopen xlsx");
    assert_eq!(reopened.worksheets.len(), 2);
    let reopened_pivot = reopened.worksheets[1]
        .pivots
        .as_ref()
        .and_then(|pivots| pivots.first())
        .expect("native pivot survives reopen");
    assert_eq!(reopened_pivot.source.sheet.as_deref(), Some("Sheet1"));
    assert_eq!(reopened_pivot.source.range.as_deref(), Some("A1:D4"));
    assert_eq!(
        reopened.worksheets[1].data["3,1"].value.as_deref(),
        Some("100")
    );
}

#[tokio::test]
async fn refresh_accepts_display_captioned_value_fields_and_updates_placed_cells() {
    let (state, drive) = seeded_state(shared_workbook()).await;
    let inserted = call_pivot(
        &state,
        json!({
            "sheet_id": "book",
            "worksheet_index": 0,
            "worksheet_name": "Sheet1",
            "source_range": "A1:D4",
            "rows": ["Region"],
            "values": [{ "field": "Sales", "agg": "SUM" }],
            "name": "Captioned",
            "mode": "insert",
            "destination": { "type": "new" }
        }),
    )
    .await;
    let pivot_id = inserted["pivot_id"].as_str().expect("pivot id").to_string();
    let session = state.sessions.get_or_load(&state, "u-1", "book").await.expect("session");
    {
        let mut sheet = session.sheet.write().await;
        sheet.worksheets[0].data.insert("3,1".to_string(), text("60"));
    }
    // Reopened saved pivots expose data fields as captions such as
    // "Sales (SUM)". Refresh must resolve the base header and the suffix
    // aggregation instead of rejecting the field as unknown.
    let refreshed = call_pivot(
        &state,
        json!({
            "sheet_id": "book",
            "worksheet_index": 0,
            "worksheet_name": "Sheet1",
            "source_range": "A1:D4",
            "pivot_id": pivot_id,
            "name": "Captioned",
            "mode": "refresh",
            "rows": ["Region"],
            "values": [{ "field": "Sales (SUM)" }],
            "definition": {
                "rows": [{ "field": "Region" }],
                "values": [{ "field": "Sales (SUM)" }]
            },
            "destination": {
                "type": "existing",
                "worksheet_index": 1,
                "worksheet_name": "Captioned",
                "start_cell": "A1",
                "overwrite": true
            }
        }),
    )
    .await;
    assert_eq!(refreshed["result"]["grandTotal"], json!(100.0));
    assert_eq!(refreshed["result"]["rowTotals"]["East"], json!(20.0));
    let after = saved_workbook(&drive).await;
    assert_eq!(after.worksheets[1].data["1,1"].value.as_deref(), Some("20"));
    assert_eq!(after.worksheets[1].data["3,1"].value.as_deref(), Some("100"));
    let produced = crate::storage::produce_xlsx(&after).expect("export");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&produced.bytes)).expect("zip");
    let mut cache_definition = String::new();
    let mut cache_records = String::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("zip entry");
        let name = file.name().unwrap_or_default().to_string();
        if name.starts_with("xl/pivotCache/pivotCacheDefinition") {
            std::io::Read::read_to_string(&mut file, &mut cache_definition).expect("cache xml");
        }
        if name.starts_with("xl/pivotCache/pivotCacheRecords") {
            std::io::Read::read_to_string(&mut file, &mut cache_records).expect("cache xml");
        }
    }
    assert!(
        cache_definition.contains(r#"<n v="60"/>"#),
        "{cache_definition}"
    );
    assert!(cache_records.contains(r#"<x v=""#), "{cache_records}");
    let reopened = crate::storage::import_spreadsheet_bytes(&produced.bytes, "captioned.xlsx", "u-1")
        .expect("reopen xlsx");
    assert_eq!(reopened.worksheets[1].data["3,1"].value.as_deref(), Some("100"));
}

#[tokio::test]
async fn delete_removes_only_the_pivot_sheet_and_is_persisted() {
    let (state, drive) = seeded_state(shared_workbook()).await;
    let inserted = call_pivot(
        &state,
        json!({
            "sheet_id": "book",
            "worksheet_index": 0,
            "worksheet_name": "Sheet1",
            "source_range": "A1:D4",
            "rows": ["Region"],
            "values": [{ "field": "Sales", "agg": "SUM" }],
            "name": "Temporary",
            "mode": "insert",
            "destination": { "type": "new" }
        }),
    )
    .await;
    assert_eq!(saved_workbook(&drive).await.worksheets.len(), 2);
    let deleted = call_pivot(
        &state,
        json!({
            "sheet_id": "book",
            "mode": "delete",
            "deleted": true,
            "pivot_id": inserted["pivot_id"],
            "destination": {
                "type": "existing",
                "worksheet_index": 1,
                "worksheet_name": "Temporary"
            }
        }),
    )
    .await;
    assert_eq!(deleted["deleted"], json!(true));
    assert_eq!(deleted["worksheet_index"], json!(1));
    let after_delete = saved_workbook(&drive).await;
    assert_eq!(after_delete.worksheets.len(), 1);
    assert_eq!(after_delete.worksheets[0].name, "Sheet1");
}
