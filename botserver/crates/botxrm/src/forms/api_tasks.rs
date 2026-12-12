//! Task queue handlers.

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::CrateState;

use super::api::{bad_request, db_err, not_found, scope};
use super::tasks::{self, XrmTask};

#[derive(Debug, Deserialize)]
pub struct TaskQuery {
    #[serde(rename = "type")]
    pub task_type: Option<String>,
    pub status: Option<String>,
}

pub(super) async fn list_tasks(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<TaskQuery>,
) -> Result<Json<Vec<XrmTask>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let rows = tasks::list(
        &mut conn,
        org_id,
        branch_id,
        query.task_type.as_deref(),
        query.status.as_deref(),
    )
    .map_err(db_err)?;
    Ok(Json(rows))
}

#[derive(Debug, Default, Deserialize)]
pub struct ClaimRequest {
    pub browser_session_id: Option<String>,
}

pub(super) async fn claim_task(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    payload: Option<Json<ClaimRequest>>,
) -> Result<Json<XrmTask>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let session = payload.and_then(|Json(payload)| payload.browser_session_id);
    let task = tasks::claim(&mut conn, org_id, branch_id, id, session.as_deref())
        .map_err(|_| not_found("task"))?;
    Ok(Json(task))
}

#[derive(Debug, Default, Deserialize)]
pub struct DoneRequest {
    pub evidence: Option<Value>,
}

pub(super) async fn done_task(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    payload: Option<Json<DoneRequest>>,
) -> Result<Json<XrmTask>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let evidence = payload.and_then(|Json(payload)| payload.evidence);
    let task =
        tasks::done(&mut conn, org_id, branch_id, id, evidence).map_err(|_| not_found("task"))?;
    Ok(Json(task))
}

#[derive(Debug, Deserialize)]
pub struct BlockRequest {
    pub blocker: String,
    pub reason: Option<String>,
}

pub(super) async fn block_task(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(request): Json<BlockRequest>,
) -> Result<Json<XrmTask>, (StatusCode, String)> {
    if request.blocker.trim().is_empty() {
        return Err(bad_request("blocker is required"));
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let (org_id, branch_id) = scope(&headers, &mut conn);
    let task = tasks::block(
        &mut conn,
        org_id,
        branch_id,
        id,
        request.blocker.trim(),
        request.reason.as_deref(),
    )
    .map_err(|_| not_found("task"))?;
    Ok(Json(task))
}
