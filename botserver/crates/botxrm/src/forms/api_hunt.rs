//! Hunt dry-run/apply and active-prompt handlers.

use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::Deserialize;
use serde_json::Value;

use crate::CrateState;

use super::api::{bad_request, bot_for_branch, db_err, not_found, scope};
use super::hunt;
use super::prompts;
use super::scan;

#[derive(Debug, Deserialize)]
pub struct HuntRequest {
    pub url: String,
    pub html: Option<String>,
    #[serde(default)]
    pub confirm: bool,
    pub lane: Option<String>,
}

async fn hunt_html(request: &HuntRequest) -> Result<String, (StatusCode, String)> {
    if let Some(html) = request.html.as_ref() {
        return Ok(html.clone());
    }
    scan::fetch_html(&request.url)
        .await
        .map_err(|reason| (StatusCode::BAD_GATEWAY, reason))
}

pub(super) async fn hunt_dry_run(
    Json(request): Json<HuntRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    if request.url.trim().is_empty() {
        return Err(bad_request("url is required"));
    }
    let html = hunt_html(&request).await?;
    let proposal = hunt::analyze(&request.url, &html);
    Ok(Json(serde_json::json!({
        "dry_run": true,
        "written": false,
        "proposal": proposal,
    })))
}

pub(super) async fn hunt_apply(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(request): Json<HuntRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    if !request.confirm {
        return Err(bad_request(
            "confirm=true is required to write the hunt result",
        ));
    }
    if request.url.trim().is_empty() {
        return Err(bad_request("url is required"));
    }
    let html = hunt_html(&request).await?;
    let mut proposal = hunt::analyze(&request.url, &html);
    if let Some(lane) = request.lane.filter(|value| !value.trim().is_empty()) {
        proposal.programme_form.lane = lane.clone();
        proposal.task.lane = lane;
        proposal.task.priority = hunt::lane_priority(&proposal.task.lane);
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let bot_id = bot_for_branch(&mut conn, branch_id);
    let result = hunt::apply(&mut conn, org_id, branch_id, bot_id, &proposal).map_err(db_err)?;
    Ok(Json(serde_json::json!({
        "dry_run": false,
        "written": true,
        "programme_form_id": result.programme_form_id,
        "contact_id": result.contact_id,
        "task_id": result.task_id,
        "evidence": result.evidence,
        "proposal": proposal,
    })))
}

pub(super) async fn active_prompt(
    State(state): State<Arc<CrateState>>,
    Path(slug): Path<String>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let prompt = prompts::load_active(&mut conn, &slug).map_err(db_err)?;
    match prompt {
        Some(prompt) => Ok(Json(serde_json::json!({
            "slug": prompt.slug,
            "version": prompt.version,
            "body": prompt.body,
            "metadata": prompt.metadata,
        }))),
        None => Err(not_found("prompt")),
    }
}
