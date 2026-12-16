//! Shared fixtures for the enterprise-policy handler tests (#3197).
//!
//! One in-memory Drive and the two users every case needs; the rule tests and
//! the export/share tests are separate files so each stays under 450 lines.
//!
//! Each rule is exercised through the real handler, so an assertion is about the
//! behaviour a client gets — status, `code`, stored state — not an internal helper.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::extract::{Extension, State};
use axum::Json;
use botsheet_core::sessions::SessionStore;
use botsheet_core::types::{CellUpdateRequest, EnterprisePolicy, PolicyUpdateRequest};
use serde_json::json;

use crate::auth::SheetUser;
use crate::handlers::create_sheet::{handle_create_sheet, CreateSheetRequest};
use crate::handlers::policy::handle_update_policy;
use crate::state::{DriveOps, SheetState};

#[derive(Default)]
pub(crate) struct MemDrive(Mutex<HashMap<String, Vec<u8>>>);

impl MemDrive {
    pub(crate) fn keys(&self) -> Vec<String> {
        let map = match self.0.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut keys: Vec<String> = map.keys().cloned().collect();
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
        let mut map = match self.0.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        map.insert(key.to_string(), body);
        Ok(())
    }

    async fn get_object(&self, _bucket: &str, key: &str) -> Result<Vec<u8>, String> {
        let map = match self.0.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        map.get(key)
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
        let mut map = match self.0.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        map.remove(key);
        Ok(())
    }
}

pub(crate) fn state_with(drive: Arc<MemDrive>) -> Arc<SheetState> {
    Arc::new(SheetState {
        drive: Some(drive),
        on_save: None,
        sessions: SessionStore::default(),
        metrics_collector: Arc::new(botcore::shared::analytics::MetricsCollector::new()),
    })
}

pub(crate) fn alice() -> SheetUser {
    SheetUser::verified("u-alice", "Alice")
}

pub(crate) fn bob() -> SheetUser {
    SheetUser::verified("u-bob", "Bob")
}

pub(crate) async fn new_workbook(state: &Arc<SheetState>) -> String {
    let created = handle_create_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(CreateSheetRequest {
            title: Some("Payroll".to_string()),
            rows: Some(json!([["Name", "Total"], ["North", 1200]])),
            styles: None,
            formats: None,
            merge: None,
            conditional: None,
        }),
    )
    .await
    .expect("workbook created");
    // A fresh workbook starts from the permissive default policy, never from a
    // registry entry left behind by a previous test.
    botsheet_core::types::forget_enterprise_policy(&created.0.id);
    created.0.id
}

pub(crate) fn policy(patch: impl FnOnce(&mut EnterprisePolicy)) -> PolicyUpdateRequest {
    let mut next = EnterprisePolicy::default();
    patch(&mut next);
    PolicyUpdateRequest {
        sheet_id: String::new(),
        policy: serde_json::to_value(next).unwrap_or(json!({})),
        note: None,
    }
}

pub(crate) async fn put_policy(
    state: &Arc<SheetState>,
    sheet_id: &str,
    user: SheetUser,
    request: PolicyUpdateRequest,
) -> Result<EnterprisePolicy, (axum::http::StatusCode, serde_json::Value)> {
    let request = PolicyUpdateRequest {
        sheet_id: sheet_id.to_string(),
        ..request
    };
    match handle_update_policy(State(state.clone()), Some(Extension(user)), Json(request)).await {
        Ok(view) => Ok(view.0.policy),
        Err((status, Json(body))) => Err((status, body)),
    }
}

pub(crate) fn code(body: &serde_json::Value) -> &str {
    body.get("code")
        .and_then(|value| value.as_str())
        .unwrap_or("")
}

pub(crate) fn cell_request(sheet_id: &str, row: u32, col: u32) -> CellUpdateRequest {
    CellUpdateRequest {
        sheet_id: sheet_id.to_string(),
        worksheet_index: 0,
        row,
        col,
        value: "1".to_string(),
        formula: None,
        text: None,
        since: None,
    }
}
