//! Shared in-memory Drive and handler helpers for validation enforcement tests.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::extract::{Extension, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use botsheet_core::sessions::SessionStore;
use botsheet_core::types::{
    CellUpdateRequest, CellUpdateResponse, DataValidationRequest, LoadQuery,
};
use serde_json::json;

use crate::auth::SheetUser;
use crate::handlers::create_sheet::{handle_create_sheet, CreateSheetRequest};
use crate::handlers::crud::handle_load_sheet;
use crate::handlers::validation::handle_data_validation;
use crate::handlers::worksheets::{add_worksheet, WorksheetActionRequest};
use crate::state::{DriveOps, SheetState};

#[derive(Default)]
pub(crate) struct MemDrive(Mutex<HashMap<String, Vec<u8>>>);

#[async_trait]
impl DriveOps for MemDrive {
    async fn put_object(
        &self,
        _bucket: &str,
        key: &str,
        body: Vec<u8>,
        _content_type: &str,
    ) -> Result<(), String> {
        match self.0.lock() {
            Ok(mut map) => {
                map.insert(key.to_string(), body);
                Ok(())
            }
            Err(poisoned) => Err(poisoned.to_string()),
        }
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        match self.0.lock() {
            Ok(map) => map.get(key).cloned().ok_or_else(|| format!("404 no such object {key}")),
            Err(poisoned) => Err(poisoned.to_string()),
        }
    }

    async fn list_objects(&self, _bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        match self.0.lock() {
            Ok(map) => Ok(map.keys().filter(|key| key.starts_with(prefix)).cloned().collect()),
            Err(poisoned) => Err(poisoned.to_string()),
        }
    }

    async fn delete_object(&self, _bucket: &str, key: &str) -> Result<(), String> {
        match self.0.lock() {
            Ok(mut map) => {
                map.remove(key);
                Ok(())
            }
            Err(poisoned) => Err(poisoned.to_string()),
        }
    }
}

pub(crate) fn state() -> Arc<SheetState> {
    Arc::new(SheetState {
        drive: Some(Arc::new(MemDrive::default())),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    })
}

pub(crate) fn alice() -> SheetUser {
    SheetUser::verified("u-alice", "Alice")
}

pub(crate) async fn new_sheet(state: &Arc<SheetState>) -> String {
    let Json(created) = handle_create_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(CreateSheetRequest {
            title: Some("Validation fixture".to_string()),
            rows: Some(json!([[ "", "" ], [ "", "" ]])),
            styles: None,
            formats: None,
            merge: None,
            conditional: None,
        }),
    )
    .await
    .expect("create workbook");
    botsheet_core::types::forget_enterprise_policy(&created.id);
    created.id
}

pub(crate) async fn add_second_sheet(state: &Arc<SheetState>, sheet_id: &str) {
    add_worksheet(
        State(state.clone()),
        Some(Extension(alice())),
        HeaderMap::new(),
        Json(WorksheetActionRequest {
            id: sheet_id.to_string(),
            index: None,
            name: Some("Rules".to_string()),
        }),
    )
    .await
    .expect("add second worksheet");
}

pub(crate) fn validation_request(
    sheet_id: &str,
    worksheet_index: usize,
    range: &str,
    validation_type: &str,
) -> DataValidationRequest {
    DataValidationRequest {
        sheet_id: sheet_id.to_string(),
        worksheet_index,
        start_row: 0,
        start_col: 0,
        end_row: 0,
        end_col: 0,
        range: Some(range.to_string()),
        validation_type: validation_type.to_string(),
        kind: None,
        values: None,
        operator: None,
        value1: None,
        value2: None,
        allowed_values: None,
        allow_blank: None,
        advisory: None,
        error_message: None,
    }
}

pub(crate) async fn apply_validation(
    state: &Arc<SheetState>,
    request: DataValidationRequest,
) -> Result<(), (StatusCode, serde_json::Value)> {
    match handle_data_validation(
        State(state.clone()),
        Some(Extension(alice())),
        Json(request),
    )
    .await
    {
        Ok(_) => Ok(()),
        Err((status, Json(body))) => Err((status, body)),
    }
}

pub(crate) fn list_rule(range: &str) -> DataValidationRequest {
    let mut request = validation_request("", 1, range, "list");
    request.allowed_values = Some(vec!["Open".to_string(), "Closed".to_string()]);
    request
}

pub(crate) fn number_rule(range: &str) -> DataValidationRequest {
    let mut request = validation_request("", 1, range, "number");
    request.operator = Some("between".to_string());
    request.value1 = Some("1".to_string());
    request.value2 = Some("10".to_string());
    request
}

pub(crate) fn cell(sheet_id: &str, worksheet_index: usize, row: u32, col: u32, value: &str) -> CellUpdateRequest {
    CellUpdateRequest {
        sheet_id: sheet_id.to_string(),
        worksheet_index,
        row,
        col,
        value: value.to_string(),
        formula: None,
        text: None,
        since: None,
    }
}

pub(crate) async fn load(state: &Arc<SheetState>, sheet_id: &str) -> botsheet_core::types::Spreadsheet {
    let Json(sheet) = handle_load_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        HeaderMap::new(),
        Query(LoadQuery {
            id: Some(sheet_id.to_string()),
        }),
    )
    .await
    .expect("load sheet");
    sheet
}

pub(crate) async fn sequence_and_ops(state: &Arc<SheetState>, sheet_id: &str) -> (u64, usize) {
    let session = state
        .sessions
        .get_or_load(state, "u-alice", sheet_id)
        .await
        .expect("session");
    (session.latest_seq(), session.ops_since(0).len())
}

pub(crate) async fn expect_refusal(
    result: Result<Json<CellUpdateResponse>, (StatusCode, Json<serde_json::Value>)>,
) -> (StatusCode, serde_json::Value) {
    match result {
        Ok(_) => panic!("expected a validation refusal"),
        Err((status, Json(body))) => (status, body),
    }
}

