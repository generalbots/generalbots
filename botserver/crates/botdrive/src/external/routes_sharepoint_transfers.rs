//! SharePoint transfer jobs: list → CSV and CSV → list (#3144).
//!
//! Both directions are a job row plus a spawned runner, so a list with
//! thousands of rows never holds an HTTP request open and the Integrations
//! window can poll the same `transfers/:id` endpoint the Google Drive and
//! OneDrive surfaces use (`202` + `status`).
//!
//! Everything that can be proved synchronously is proved before a job exists:
//! ids, tenant bucket, key, write scope, CSV size and — the part this surface
//! adds — the **column mapping**. A mapping that names a missing or read-only
//! column answers a typed `422 invalid_mapping` with per-field codes instead of
//! failing halfway through a write.

use super::access;
use super::routes::{authorize_bucket, caller_branch, invalid, ApiError, ApiResult};
use super::routes_sharepoint::{
    item_id, mapping_error, parse_mapping, require_configured, typed, MappingBody, PROVIDER,
};
use super::sharepoint::{self, job};
use super::surface::{SurfaceCode, SurfaceError};
use super::transfer_rules::{self, ConflictPolicy};
use super::transfer_store;
use super::{sharepoint_export, sharepoint_import};
use axum::{extract::State, http::StatusCode, Extension, Json};
use botcore::shared::state::AppState;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

pub fn configure() -> axum::Router<Arc<AppState>> {
    use axum::routing::post;
    axum::Router::new()
        .route(
            "/api/external-drives/sharepoint/import",
            post(create_import),
        )
        .route(
            "/api/external-drives/sharepoint/export",
            post(create_export),
        )
}

#[derive(Debug, Deserialize)]
pub struct ImportBody {
    /// SharePoint site id.
    pub site_id: String,
    /// List id.
    pub list_id: String,
    /// Destination GB bucket.
    pub destination_bucket: String,
    /// Destination CSV key.
    #[serde(default)]
    pub destination_key: Option<String>,
    /// Columns to include; empty means every visible column.
    #[serde(default)]
    pub mapping: Vec<MappingBody>,
    /// `skip` (default), `overwrite` or `keep_both` for the destination CSV.
    #[serde(default)]
    pub conflict: Option<String>,
    /// Validate and count; write nothing.
    #[serde(default)]
    pub dry_run: bool,
    /// Rejected: SharePoint scheduling needs a mapping lookup and is not
    /// replayable from a stored body.
    #[serde(default)]
    pub schedule: Option<String>,
}

/// `POST /api/external-drives/sharepoint/import` — list rows → GB CSV.
pub async fn create_import(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<ImportBody>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    require_configured()?;
    if body.schedule.as_deref().map(str::trim).is_some_and(|s| !s.is_empty()) {
        return Err(invalid(
            "scheduling is available for Google Drive and OneDrive file jobs; \
             start a SharePoint job on demand",
        ));
    }
    let site_id = item_id(&body.site_id, "site_id")?;
    let list_id = item_id(&body.list_id, "list_id")?;
    let bucket = body.destination_bucket.trim();
    authorize_bucket(&state, &user, bucket)?;
    let key =
        transfer_rules::safe_destination_key("", body.destination_key.as_deref().unwrap_or(""))
            .map_err(|issue| {
                let mut response = SurfaceError::new(SurfaceCode::PathRefused).body();
                response["error"] = json!(issue.code());
                (StatusCode::BAD_REQUEST, Json(response))
            })?;
    let branch_id = caller_branch(&state, &user)?;
    let policy = parse_policy(body.conflict.as_deref())?;
    let access = access::sharepoint(&state, branch_id).await.map_err(typed)?;
    let columns = sharepoint::fetch_columns(&access.http, &access.token, &site_id, &list_id)
        .await
        .map_err(typed)?;
    let requested = parse_mapping(&body.mapping);
    let mappings = if requested.is_empty() {
        Vec::new()
    } else {
        sharepoint::validate_selection(&columns, &requested).map_err(mapping_error)?
    };
    let job_id = create_job(
        &state,
        branch_id,
        "import",
        &format!("{site_id}/{list_id}"),
        &format!("{bucket}/{key}"),
    )?;
    let request = sharepoint_import::ImportRequest {
        branch_id,
        site_id,
        list_id,
        destination_bucket: bucket.to_string(),
        destination_key: key,
        mappings,
        policy,
        dry_run: body.dry_run,
        job_id,
    };
    let task_state = state.clone();
    tokio::spawn(async move {
        sharepoint_import::run(task_state, request).await;
    });
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "job_id": job_id,
            "status": "running",
            "provider": PROVIDER,
            "direction": "import",
            "conflict_policy": policy.as_str(),
            "dry_run": body.dry_run,
            "poll": format!("/api/external-drives/transfers/{job_id}"),
        })),
    ))
}

#[derive(Debug, Deserialize)]
pub struct ExportBody {
    /// Source GB bucket.
    pub bucket: String,
    /// Source CSV key.
    pub key: String,
    /// SharePoint site id.
    pub site_id: String,
    /// List id.
    pub list_id: String,
    /// CSV header → internal name. Empty means "match headers to columns".
    #[serde(default)]
    pub mapping: Vec<MappingBody>,
    /// `skip` (default), `overwrite` or `keep_both` for an existing row.
    #[serde(default)]
    pub conflict: Option<String>,
    /// Version the caller saw; a different stored version is a conflict.
    #[serde(default)]
    pub expected_version: Option<String>,
    /// Validate every row; write nothing.
    #[serde(default)]
    pub dry_run: bool,
    /// Rejected: SharePoint scheduling needs a mapping lookup and is not
    /// replayable from a stored body.
    #[serde(default)]
    pub schedule: Option<String>,
}

/// `POST /api/external-drives/sharepoint/export` — GB CSV → list rows.
pub async fn create_export(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<ExportBody>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    require_configured()?;
    if body.schedule.as_deref().map(str::trim).is_some_and(|s| !s.is_empty()) {
        return Err(invalid(
            "scheduling is available for Google Drive and OneDrive file jobs; \
             start a SharePoint job on demand",
        ));
    }
    let bucket = body.bucket.trim();
    if bucket.is_empty() {
        return Err(invalid("bucket is required"));
    }
    let key = transfer_rules::safe_destination_key("", &body.key).map_err(|issue| {
        let mut response = SurfaceError::new(SurfaceCode::PathRefused).body();
        response["error"] = json!(issue.code());
        (StatusCode::BAD_REQUEST, Json(response))
    })?;
    let site_id = item_id(&body.site_id, "site_id")?;
    let list_id = item_id(&body.list_id, "list_id")?;
    let branch_id = caller_branch(&state, &user)?;
    authorize_bucket(&state, &user, bucket)?;
    let policy = parse_policy(body.conflict.as_deref())?;
    let access = access::sharepoint(&state, branch_id).await.map_err(typed)?;
    if !access.connection.can_write() {
        return Err(typed(SurfaceError::new(SurfaceCode::MissingWriteScope)));
    }
    let drive = state
        .drive
        .clone()
        .ok_or_else(|| typed(SurfaceError::new(SurfaceCode::DriveUnavailable)))?;
    let bytes = drive.get_object(bucket, &key).await.map_err(|e| {
        typed(SurfaceError::with_detail(
            SurfaceCode::NotFound,
            e.to_string(),
        ))
    })?;
    if bytes.len() > sharepoint::csv_io::MAX_CSV_BYTES {
        return Err(typed(SurfaceError::new(SurfaceCode::TooLarge)));
    }
    let table = sharepoint::csv_io::parse(&bytes).map_err(|error| {
        let mut failure = SurfaceError::new(SurfaceCode::InvalidRequest).body();
        failure["error"] = json!(error.code());
        (StatusCode::BAD_REQUEST, Json(failure))
    })?;
    let columns = sharepoint::fetch_columns(&access.http, &access.token, &site_id, &list_id)
        .await
        .map_err(typed)?;
    let requested = parse_mapping(&body.mapping);
    let mappings =
        job::resolve_mappings(&columns, &requested, &table.headers).map_err(mapping_error)?;
    let job_id = create_job(
        &state,
        branch_id,
        "export",
        &format!("{bucket}/{key}"),
        &format!("{site_id}/{list_id}"),
    )?;
    let request = sharepoint_export::ExportRequest {
        branch_id,
        bucket: bucket.to_string(),
        key,
        site_id,
        list_id,
        mappings,
        policy,
        expected_version: body
            .expected_version
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty()),
        dry_run: body.dry_run,
        job_id,
    };
    let task_state = state.clone();
    tokio::spawn(async move {
        sharepoint_export::run(task_state, request).await;
    });
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "job_id": job_id,
            "status": "running",
            "provider": PROVIDER,
            "direction": "export",
            "conflict_policy": policy.as_str(),
            "dry_run": body.dry_run,
            "poll": format!("/api/external-drives/transfers/{job_id}"),
        })),
    ))
}

fn parse_policy(value: Option<&str>) -> Result<ConflictPolicy, ApiError> {
    match value {
        None => Ok(ConflictPolicy::Skip),
        Some(value) => ConflictPolicy::parse(value)
            .ok_or_else(|| invalid("conflict must be skip, overwrite or keep_both")),
    }
}

fn create_job(
    state: &AppState,
    branch_id: Uuid,
    direction: &str,
    source: &str,
    destination: &str,
) -> Result<Uuid, ApiError> {
    let mut conn = super::db::conn(&state.conn)
        .map_err(|e| typed(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
    transfer_store::create_job(
        &mut conn,
        branch_id,
        PROVIDER,
        direction,
        source,
        destination,
    )
    .map_err(|e| typed(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))
}
