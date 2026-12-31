//! The decommission manifest endpoint (JSON and CSV).
//!
//! Split from the cutover actions to keep every file under the house limit.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use botcore::shared::state::AppState;
use uuid::Uuid;

use crate::security::auth_api::types::AuthenticatedUser;

use super::api::{authorize, conflict, latest_dryrun, latest_inventory, load_or_default_map};
use super::manifest;
use super::map::MigrationMap;
use super::store;
use super::ApiError;

pub async fn get_manifest(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
    Query(params): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let ctx = authorize(&state, &headers, &user, job_id)?;
    let mut conn = state
        .conn
        .get()
        .map_err(|error| super::api_error_internal("xrm pool", error))?;
    let Some((_, inventory)) = latest_inventory(&mut conn, ctx.job_id)? else {
        return Err(conflict("xrm_inventory_missing"));
    };
    let tables: Vec<String> = inventory
        .tables
        .iter()
        .map(|table| table.table.clone())
        .collect();
    let map: MigrationMap = load_or_default_map(&mut conn, ctx.job_id, &tables)?;
    let dryrun = latest_dryrun(&mut conn, ctx.job_id)?.map(|(_, report)| report);
    let row = store::load_cutover(&mut conn, ctx.job_id)
        .map_err(|error| super::api_error_internal("read cutover", error))?;
    drop(conn);
    let doc = manifest::build(ctx.job_id, &inventory, &map, dryrun.as_ref(), &row).await;
    let format = params.get("format").map(String::as_str).unwrap_or("json");
    if format == "csv" {
        let body = manifest::to_csv(&doc);
        return Ok((
            [
                (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"migration-manifest-{job_id}.csv\""),
                ),
                (header::CACHE_CONTROL, "private, no-store".to_string()),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
            ],
            body,
        )
            .into_response());
    }
    Ok(Json(doc).into_response())
}
