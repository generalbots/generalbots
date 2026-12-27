//! Designer deployment into the server-owned bot `.gbdialog` folder (#4737).

use diesel::prelude::*;
use serde::Serialize;

use super::records::load_dialog_record;
use super::scope::{ensure_sample_fixture, StoreFailure, StoreResult};
use super::save_document;
use crate::designer_api::drive_location::{
    resolve_default_drive_location, BotDriveLocation,
};
use crate::designer_api::graph::{prepare_graph, safe_bas_file_name, DesignerGraph};
use crate::designer_api::types::{is_confined_drive_key, SaveRequest, ValidationResult};
use crate::DesignerState;

#[derive(Debug, Clone, Serialize)]
pub struct DeployOutcome {
    pub id: String,
    pub name: String,
    pub content: String,
    pub graph: DesignerGraph,
    pub bucket: String,
    pub path: String,
    pub history_id: Option<String>,
    pub validation: ValidationResult,
}

fn deploy_target_key(
    location: &BotDriveLocation,
    requested_path: Option<&str>,
    name: &str,
) -> StoreResult<String> {
    let candidate = match requested_path.map(str::trim).filter(|value| !value.is_empty()) {
        Some(raw) => {
            let trimmed = raw.trim_start_matches('/');
            let looks_like_key = trimmed.contains('/')
                || trimmed.contains('\\')
                || trimmed.contains(".gbapp")
                || trimmed.contains(".gbdialog");
            if looks_like_key {
                trimmed.to_string()
            } else {
                location.dialog_key(&safe_bas_file_name(raw))
            }
        }
        None => location.dialog_key(&safe_bas_file_name(name)),
    };
    let bot_slug = location
        .bot_slug()
        .ok_or_else(|| StoreFailure::code_only("forbidden"))?;
    let app_prefix = location.app_prefix();
    let relative = if let Some(rest) = candidate.strip_prefix(&location.key_prefix) {
        format!("{bot_slug}.gbdialog/{rest}")
    } else if let Some(rest) = candidate.strip_prefix(&app_prefix) {
        format!("{bot_slug}.gbapp/{rest}")
    } else {
        return Err(StoreFailure::code_only("forbidden"));
    };
    let in_dialog = candidate.contains(".gbdialog/");
    let in_app = candidate.contains(".gbapp/");
    if !(in_dialog || in_app)
        || !candidate.to_ascii_lowercase().ends_with(".bas")
        || !location.contains_key(&candidate)
        || !is_confined_drive_key(&relative, bot_slug)
    {
        return Err(StoreFailure::code_only("forbidden"));
    }
    Ok(candidate)
}

pub fn deploy_document(
    state: &DesignerState,
    conn: &mut PgConnection,
    payload: &SaveRequest,
) -> StoreResult<DeployOutcome> {
    ensure_sample_fixture(state, conn);
    let existing_name = match payload
        .id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(id) => load_dialog_record(conn, id)?.map(|record| record.name),
        None => None,
    };
    let prepared = prepare_graph(
        payload.name.as_deref(),
        payload.content.as_deref(),
        payload.nodes.as_ref(),
        payload.connections.as_ref(),
        existing_name.as_deref(),
    )
    .map_err(|_| StoreFailure::code_only("invalid_graph"))?;
    if !prepared.validation.valid {
        return Err(StoreFailure::with_validation(prepared.validation));
    }
    let location = resolve_default_drive_location(state, conn);
    if location.bucket.trim().is_empty() {
        return Err(StoreFailure::code_only("forbidden"));
    }
    let deployed_path = deploy_target_key(&location, payload.path.as_deref(), &prepared.name)?;
    (state.write_to_drive)(
        &location.bucket,
        &deployed_path,
        prepared.content.as_bytes(),
        "text/plain",
    )
    .map_err(|error| StoreFailure::new("drive_unavailable", error))?;
    let saved = save_document(state, conn, payload, Some(&deployed_path), true)?;
    log::info!(
        "Designer deployed {} to {}/{}",
        saved.id,
        location.bucket,
        deployed_path
    );
    Ok(DeployOutcome {
        id: saved.id,
        name: saved.name,
        content: saved.content,
        graph: saved.graph,
        bucket: location.bucket,
        path: deployed_path,
        history_id: saved.history_id,
        validation: saved.validation,
    })
}
