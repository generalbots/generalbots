//! `GET /api/goals/runs/:id/checkpoints` (#3226).
//!
//! Reads the checkpoint ledger of one run, newest first. The rows come from
//! `goal_run_checkpoints` (migration `6.9.21`), so history survives a restart
//! and a duplicate slot cannot appear twice. Each row carries the slot, start
//! and finish instants, the attempt outcome, the machine reason, an output
//! excerpt and the value the work reported.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use botanalytics::goals::{checkpoint_page, RunStore};
use botcore::shared::state::AppState;
use serde::Deserialize;
use serde_json::{json, Value};

use super::store::PgRunStore;
use super::types::{api_error_db, ApiError};

#[derive(Debug, Deserialize)]
pub(super) struct CheckpointQuery {
    limit: Option<i64>,
}

pub(super) async fn list(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<CheckpointQuery>,
) -> Result<Json<Value>, ApiError> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    // #3632 — the ledger may reveal another tenant's program output, so the
    // run is authorized before it is read.
    {
        let mut conn = state
            .conn
            .get()
            .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
        super::authz::authorize_run(&mut conn, &headers, &id, &locale)?;
    }
    let limit = checkpoint_page(query.limit);
    let store = PgRunStore::new(state.conn.clone());
    let rows = store.list_checkpoints(&id, limit).await.map_err(|error| {
        log::warn!("goal run checkpoints read failed: {error}");
        api_error_db(
            &locale,
            StatusCode::INTERNAL_SERVER_ERROR,
            "goal run checkpoints unavailable",
        )
    })?;
    Ok(Json(json!({ "run_id": id, "checkpoints": rows })))
}
