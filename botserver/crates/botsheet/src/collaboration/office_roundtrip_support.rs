//! In-memory Drive and handler helpers for the Q03/Q01 Sheets round-trip tests.
//!
//! Every helper calls the same handler a client calls; only `DriveOps` is
//! replaced with a hash map, so save, export, cold reopen and tenant
//! boundaries are exercised without a database or browser.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::extract::{Extension, Query, State};
use axum::http::HeaderMap;
use axum::Json;

use botsheet_core::sessions::SessionStore;

use crate::auth::{SheetError, SheetUser};
use crate::handlers::cell_ops::handle_update_cell;
use crate::handlers::crud::{handle_load_sheet, handle_save_sheet};
use crate::state::{DriveOps, SheetState};
use crate::types::{
    CellUpdateRequest, CellUpdateResponse, LoadQuery, SaveRequest, Spreadsheet,
};

#[derive(Default)]
pub(crate) struct MemDrive(Mutex<HashMap<String, Vec<u8>>>);

impl MemDrive {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Vec<u8>>> {
        match self.0.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    pub(crate) fn bytes(&self, key: &str) -> Option<Vec<u8>> {
        self.lock().get(key).cloned()
    }

    pub(crate) fn keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.lock().keys().cloned().collect();
        keys.sort();
        keys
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
        self.lock().insert(key.to_string(), body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        self.lock()
            .get(key)
            .cloned()
            .ok_or_else(|| format!("404 no such object {key}"))
    }

    async fn list_objects(&self, _bucket: &str, prefix: &str) -> Result<Vec<String>, String> {
        Ok(self
            .keys()
            .into_iter()
            .filter(|key| key.starts_with(prefix))
            .collect())
    }

    async fn delete_object(&self, _bucket: &str, key: &str) -> Result<(), String> {
        self.lock().remove(key);
        Ok(())
    }
}

pub(crate) fn state_with(drive: &Arc<MemDrive>) -> Arc<SheetState> {
    Arc::new(SheetState {
        drive: Some(drive.clone()),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    })
}

pub(crate) fn state() -> (Arc<SheetState>, Arc<MemDrive>) {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(&drive);
    (state, drive)
}

pub(crate) fn alice() -> SheetUser {
    SheetUser::verified("u-alice", "Alice")
}

pub(crate) fn bob() -> SheetUser {
    SheetUser::verified("u-bob", "Bob")
}

pub(crate) fn cell_at(sheet: &Spreadsheet, row: u32, col: u32) -> (Option<String>, Option<String>) {
    let Some(cell) = sheet
        .worksheets
        .first()
        .and_then(|worksheet| worksheet.data.get(&format!("{row},{col}")))
    else {
        return (None, None);
    };
    (cell.value.clone(), cell.formula.clone())
}

pub(crate) async fn load_as(
    state: &Arc<SheetState>,
    user: &SheetUser,
    sheet_id: &str,
) -> Result<Spreadsheet, SheetError> {
    let Json(sheet) = handle_load_sheet(
        State(state.clone()),
        Some(Extension(user.clone())),
        HeaderMap::new(),
        Query(LoadQuery {
            id: Some(sheet_id.to_string()),
        }),
    )
    .await?;
    Ok(sheet)
}

pub(crate) async fn edit_cell(
    state: &Arc<SheetState>,
    user: &SheetUser,
    sheet_id: &str,
    row: u32,
    col: u32,
    value: &str,
    since: Option<u64>,
) -> Result<CellUpdateResponse, SheetError> {
    let Json(response) = handle_update_cell(
        State(state.clone()),
        Some(Extension(user.clone())),
        Json(CellUpdateRequest {
            sheet_id: sheet_id.to_string(),
            worksheet_index: 0,
            row,
            col,
            value: value.to_string(),
            formula: None,
            text: None,
            since,
        }),
    )
    .await?;
    Ok(response)
}

pub(crate) async fn save_flush(
    state: &Arc<SheetState>,
    user: &SheetUser,
    sheet_id: &str,
) -> Result<serde_json::Value, SheetError> {
    let Json(body) = handle_save_sheet(
        State(state.clone()),
        Some(Extension(user.clone())),
        Json(SaveRequest {
            id: Some(sheet_id.to_string()),
            name: Some("Q3 Plan".to_string()),
            worksheets: Vec::new(),
            action: None,
        }),
    )
    .await?;
    Ok(body)
}

pub(crate) fn workbook_key(sheet_id: &str) -> String {
    format!("users/u-alice/sheets/{sheet_id}.json")
}
