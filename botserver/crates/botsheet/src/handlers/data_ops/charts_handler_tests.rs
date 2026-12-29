//! #4204 — chart create/update validation refuses bad input without mutating
//! the workbook.

use super::{handle_create_chart, handle_update_chart};
use crate::auth::SheetUser;
use crate::types::{ChartRequest, Spreadsheet, UpdateChartRequest};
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
        (0u32, ["Region", "Sales", "Cost"]),
        (1, ["East", "-40", "5"]),
        (2, ["West", "80", "12"]),
        (3, ["East", "50", "4"]),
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

async fn saved_bytes(drive: &MemoryDrive) -> Vec<u8> {
    drive
        .get_object("gbo", "users/u-1/sheets/book.json")
        .await
        .expect("saved workbook")
}

fn user() -> Option<Extension<SheetUser>> {
    Some(Extension(SheetUser::verified("u-1", "Tester")))
}

fn create_request(chart_type: &str, data_range: &str) -> ChartRequest {
    serde_json::from_value(json!({
        "sheet_id": "book",
        "worksheet_index": 0,
        "chart_type": chart_type,
        "title": "Bad Chart",
        "data_range": data_range,
    }))
    .expect("chart request")
}

#[tokio::test]
async fn create_without_options_defaults_to_visible_legend_and_grid() {
    let (state, drive) = seeded_state().await;
    let created = handle_create_chart(
        State(Arc::clone(&state)),
        user(),
        Json(create_request("column", "A1:C4")),
    )
    .await;
    assert!(created.is_ok(), "default chart create succeeds");
    let saved: Spreadsheet =
        serde_json::from_slice(&saved_bytes(&drive).await).expect("saved workbook json");
    let chart = saved.worksheets[0]
        .charts
        .as_ref()
        .and_then(|charts| charts.first())
        .expect("chart saved");
    assert!(chart.options.show_legend);
    assert!(chart.options.show_grid);
    assert!(!chart.options.stacked);
    assert_eq!(
        chart
            .definition
            .as_ref()
            .and_then(|definition| definition.legend_position.as_deref()),
        Some("r")
    );
}

#[tokio::test]
async fn invalid_chart_requests_are_refused_with_typed_400_and_zero_mutation() {
    let (state, drive) = seeded_state().await;
    let before = saved_bytes(&drive).await;
    for (chart_type, range, expected_code) in [
        ("column", "NOTARANGE", "chart_invalid_range"),
        ("column", "C4:A1", "chart_invalid_range"),
        ("column", "A1:A1", "chart_empty_range"),
        ("pie3d", "A1:C4", "chart_invalid_type"),
    ] {
        let error = handle_create_chart(
            State(Arc::clone(&state)),
            user(),
            Json(create_request(chart_type, range)),
        )
        .await
        .expect_err("invalid chart request must be refused");
        assert_eq!(error.0, axum::http::StatusCode::BAD_REQUEST);
        let body = error.1;
        assert_eq!(body.0["code"], json!(expected_code));
        assert!(body.0["error"].as_str().is_some());
        assert_eq!(saved_bytes(&drive).await, before, "rejection must not persist");
        let session = state
            .sessions
            .get_or_load(&state, "u-1", "book")
            .await
            .expect("session");
        let charts = session.sheet.read().await.worksheets[0]
            .charts
            .clone()
            .unwrap_or_default();
        assert!(charts.is_empty(), "rejection must not push a chart");
    }
    let created = handle_create_chart(
        State(Arc::clone(&state)),
        user(),
        Json(serde_json::from_value(json!({
            "sheet_id": "book",
            "worksheet_index": 0,
            "chart_type": "column",
            "title": "Valid Chart",
            "data_range": "A1:C4",
            "options": {
                "show_grid": false,
                "show_legend": false,
                "stacked": false
            }
        }))
        .expect("valid chart request")),
    )
    .await;
    assert!(created.is_ok(), "valid chart request still succeeds");
    let saved: Spreadsheet =
        serde_json::from_slice(&saved_bytes(&drive).await).expect("saved workbook json");
    let chart = saved.worksheets[0]
        .charts
        .as_ref()
        .and_then(|charts| charts.first())
        .expect("chart saved");
    assert!(!chart.options.show_grid);
    assert!(!chart.options.show_legend);
    assert!(!chart.options.stacked);
    assert_eq!(
        chart
            .definition
            .as_ref()
            .and_then(|definition| definition.legend_position.as_deref()),
        None,
        "hidden legend is absent from the saved definition"
    );
    let chart_id = chart.id.clone();
    let before_update = saved_bytes(&drive).await;
    for (chart_type, range) in [(Some("pie3d"), None), (None, Some("C4:A1")), (None, Some("A1:A1"))] {
        let mut body = json!({
            "sheet_id": "book",
            "worksheet_index": 0,
            "chart_id": chart_id.clone(),
        });
        if let Some(chart_type) = chart_type {
            body["chart_type"] = json!(chart_type);
        }
        if let Some(range) = range {
            body["data_range"] = json!(range);
        }
        let request: UpdateChartRequest =
            serde_json::from_value(body).expect("update request");
        let error = handle_update_chart(
            State(Arc::clone(&state)),
            user(),
            Json(request),
        )
        .await
        .expect_err("invalid update must be refused");
        assert_eq!(error.0, axum::http::StatusCode::BAD_REQUEST);
        assert_eq!(saved_bytes(&drive).await, before_update, "update rejection must not persist");
    }
}
