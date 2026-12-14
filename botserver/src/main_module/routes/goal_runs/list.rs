//! `GET /api/goals/runs?objective_id=…` (#1705, #3632).
//!
//! The list is scoped to the objective's owner or tenant, so an objective id
//! from another tenant yields no runs. The run-level mutations live in
//! `handlers`; keeping the list here keeps both files under the size limit.

use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use botcore::shared::state::AppState;
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};

use super::authz::caller_scope;
use super::types::{api_error_db, run_json, ApiError, RunRow, RUN_COLUMNS, RUN_FROM};

#[derive(Debug, Deserialize)]
pub(super) struct ListQuery {
    objective_id: String,
}

pub(super) async fn list(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Value>, ApiError> {
    let locale = botcore::i18n::locale_from_headers(&headers);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    let caller = caller_scope(&headers, &mut conn)?;
    let rows = diesel::sql_query(format!(
        "{RUN_COLUMNS}{RUN_FROM} WHERE r.objective_id = $1::uuid \
           AND (o.owner_id = $2 \
                OR ($3::uuid IS NOT NULL AND o.branch_id = $3) \
                OR ($4::uuid IS NOT NULL AND o.org_id = $4)) \
         ORDER BY r.created_at DESC LIMIT 50"
    ))
    .bind::<diesel::sql_types::Text, _>(&query.objective_id)
    .bind::<diesel::sql_types::Uuid, _>(caller.user)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(caller.branch)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(caller.org)
    .load::<RunRow>(&mut conn)
    .map_err(|error| api_error_db(&locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    Ok(Json(json!({
        "runs": rows.iter().map(run_json).collect::<Vec<_>>(),
    })))
}
