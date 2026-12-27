//! Saved what-if scenario routes (#4840).
//!
//! Scenarios are stored in the workbook JSON under `scenarios`, so opening the
//! same workbook in another browser or after a restart returns the saved list.
//! The hot registry in `botsheet-core` keeps the list of open workbooks in sync
//! with the save hook, matching the settings and enterprise-policy pattern.

use crate::auth::{resolve_user_id, SheetError, SheetUser};
use crate::handlers::create::internal;
use crate::state::SheetState;
use botsheet_core::types::{
    normalize_scenario, set_workbook_scenarios, workbook_scenarios, SavedScenario, ScenarioError,
    MAX_SCENARIOS,
};
use axum::{
    extract::{Extension, Query, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

const CODE_SHEET_NOT_SAVED: &str = "sheet_not_saved";
const CODE_SCENARIO_REQUIRED: &str = "sheet_scenario_id_required";

#[derive(Debug, Deserialize)]
pub struct ScenariosQuery {
    #[serde(default, alias = "id", alias = "file_id")]
    pub sheet_id: String,
}

#[derive(Debug, Deserialize)]
pub struct ScenarioSaveRequest {
    #[serde(alias = "id", alias = "file_id")]
    pub sheet_id: String,
    pub scenario: SavedScenario,
}

#[derive(Debug, Deserialize)]
pub struct ScenarioDeleteRequest {
    #[serde(alias = "id", alias = "file_id")]
    pub sheet_id: String,
    pub scenario_id: String,
}

#[derive(Debug, Serialize)]
pub struct ScenariosResponse {
    pub success: bool,
    pub sheet_id: String,
    pub scenarios: Vec<SavedScenario>,
}

fn coded_error(status: StatusCode, code: &str, message: &str) -> SheetError {
    (
        status,
        Json(serde_json::json!({
            "success": false,
            "error": message,
            "code": code,
        })),
    )
}

fn scenario_refusal(error: ScenarioError) -> SheetError {
    coded_error(StatusCode::BAD_REQUEST, error.code(), &error.message())
}

async fn require_saved_sheet_id(
    state: &Arc<SheetState>,
    user_id: &str,
    requested: &str,
) -> Result<String, SheetError> {
    let resolved = botsheet_core::state::resolve_sheet_id(state, user_id, requested).await;
    if resolved.is_empty() {
        return Err(coded_error(
            StatusCode::CONFLICT,
            CODE_SHEET_NOT_SAVED,
            "Save the workbook before sharing scenarios.",
        ));
    }
    Ok(resolved)
}

async fn load_writable_session(
    state: &Arc<SheetState>,
    user_id: &str,
    sheet_id: &str,
) -> Result<Arc<botsheet_core::sessions::SheetSession>, SheetError> {
    state
        .sessions
        .get_or_load(state.as_ref(), user_id, sheet_id)
        .await
        .map_err(|error| {
            if crate::handlers::sheet_is_missing(&error) {
                coded_error(StatusCode::NOT_FOUND, "sheet_not_found", "Sheet not found")
            } else {
                crate::handlers::sheet_load_error(error)
            }
        })
}

async fn persist_scenario_change(
    state: &Arc<SheetState>,
    session: &Arc<botsheet_core::sessions::SheetSession>,
    user_id: &str,
    sheet_id: &str,
    previous: Vec<SavedScenario>,
    next: Vec<SavedScenario>,
) -> Result<(), SheetError> {
    let snapshot = {
        let mut sheet = session.sheet.write().await;
        if let Err(error) = botsheet_core::state::ensure_write_allowed(user_id, &sheet) {
            return Err(coded_error(
                StatusCode::FORBIDDEN,
                "sheet_read_only",
                &error,
            ));
        }
        sheet.updated_at = Utc::now();
        sheet.clone()
    };
    set_workbook_scenarios(sheet_id, next);
    if let Err(error) =
        botsheet_core::state::persist_sheet_to_drive(state, &snapshot.owner_id, &snapshot).await
    {
        set_workbook_scenarios(sheet_id, previous);
        return Err(internal(&error));
    }
    Ok(())
}

/// `GET /api/sheet/scenarios?sheet_id=...` — saved scenario list from the
/// workbook document. A brand-new unsaved draft has no shared scenarios.
pub async fn handle_list_scenarios(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Query(query): Query<ScenariosQuery>,
) -> Result<Json<ScenariosResponse>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let requested = query.sheet_id.trim();
    let sheet_id = botsheet_core::state::resolve_sheet_id(&state, &user_id, requested).await;
    if sheet_id.is_empty() {
        return Ok(Json(ScenariosResponse {
            success: true,
            sheet_id: requested.to_string(),
            scenarios: Vec::new(),
        }));
    }
    match state
        .sessions
        .get_or_load(&state, &user_id, &sheet_id)
        .await
    {
        Ok(_session) => Ok(Json(ScenariosResponse {
            success: true,
            scenarios: workbook_scenarios(&sheet_id),
            sheet_id,
        })),
        Err(error) if crate::handlers::sheet_is_missing(&error) => Ok(Json(ScenariosResponse {
            success: true,
            sheet_id: requested.to_string(),
            scenarios: Vec::new(),
        })),
        Err(error) => Err(crate::handlers::sheet_load_error(error)),
    }
}

/// `POST /api/sheet/scenarios/save` — create or update one scenario in the
/// workbook. The server owns normalization, duplicate-name protection, bounds
/// and the scenario-count cap.
pub async fn handle_save_scenario(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<ScenarioSaveRequest>,
) -> Result<Json<ScenariosResponse>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let sheet_id = require_saved_sheet_id(&state, &user_id, &req.sheet_id).await?;
    let session = load_writable_session(&state, &user_id, &sheet_id).await?;

    let previous = workbook_scenarios(&sheet_id);
    let mut normalized = normalize_scenario(req.scenario, &previous)
        .map_err(scenario_refusal)?;
    if normalized.id.is_empty() {
        normalized.id = format!("scenario-{}", Uuid::new_v4());
    }
    let replacing = previous.iter().any(|item| item.id == normalized.id);
    if !replacing && previous.len() >= MAX_SCENARIOS {
        return Err(scenario_refusal(ScenarioError::TooManyScenarios));
    }
    let mut next = previous.clone();
    match next.iter_mut().find(|item| item.id == normalized.id) {
        Some(slot) => *slot = normalized,
        None => next.push(normalized),
    }

    persist_scenario_change(
        &state, &session, &user_id, &sheet_id, previous, next.clone(),
    )
    .await?;
    Ok(Json(ScenariosResponse {
        success: true,
        sheet_id,
        scenarios: next,
    }))
}

/// `POST /api/sheet/scenarios/delete` — remove one scenario from the workbook.
/// Deleting an id twice is idempotent so stale tabs do not error.
pub async fn handle_delete_scenario(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<ScenarioDeleteRequest>,
) -> Result<Json<ScenariosResponse>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let sheet_id = require_saved_sheet_id(&state, &user_id, &req.sheet_id).await?;
    let target_id = req.scenario_id.trim();
    if target_id.is_empty() {
        return Err(coded_error(
            StatusCode::BAD_REQUEST,
            CODE_SCENARIO_REQUIRED,
            "Scenario id is required.",
        ));
    }
    let session = load_writable_session(&state, &user_id, &sheet_id).await?;
    let previous = workbook_scenarios(&sheet_id);
    let next: Vec<SavedScenario> = previous
        .iter()
        .filter(|item| item.id != target_id)
        .cloned()
        .collect();
    if next.len() == previous.len() {
        return Ok(Json(ScenariosResponse {
            success: true,
            sheet_id,
            scenarios: previous,
        }));
    }

    persist_scenario_change(
        &state, &session, &user_id, &sheet_id, previous, next.clone(),
    )
    .await?;
    Ok(Json(ScenariosResponse {
        success: true,
        sheet_id,
        scenarios: next,
    }))
}

#[cfg(test)]
#[path = "scenarios_tests.rs"]
mod tests;
