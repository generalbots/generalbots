//! Google Drive transfer jobs: import, export, list and poll (#3142).
//!
//! A transfer is always a job row plus a spawned runner, so a large folder
//! never holds an HTTP request open and the client can show progress. The
//! route validates everything it can prove synchronously — configuration,
//! tenant bucket, write scope, path, conflict policy — so a job that is
//! accepted can only fail on something the provider decides.

use super::access;
use super::gdrive::{
    transfer::{self, ConflictPolicy},
    ExportFormat,
};
use super::routes::{
    authorize_bucket, caller_branch, invalid, surface, validate_prefix, ApiResult,
};
use super::surface::{SurfaceCode, SurfaceError};
use super::transfer_control;
use super::transfer_store::{self, TransferJob};
use super::{config, gdrive_export, gdrive_import};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Extension, Json,
};
use botcore::shared::state::AppState;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

pub fn configure() -> axum::Router<Arc<AppState>> {
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/api/external-drives/gdrive/import", post(create_import))
        .route("/api/external-drives/gdrive/export", post(create_export))
        .route("/api/external-drives/transfers", get(list_transfers))
        .route("/api/external-drives/transfers/:id", get(transfer_status))
}

fn require_configured() -> Result<(), super::routes::ApiError> {
    match config::client_for(crate::external::types::Provider::GoogleDrive) {
        Some(_) => Ok(()),
        None => Err(surface(SurfaceError::new(SurfaceCode::NotConfigured))),
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ImportBody {
    /// Drive file or folder id.
    pub remote_id: String,
    /// Destination GB bucket.
    pub destination_bucket: String,
    /// Destination prefix inside the bucket; empty is the bucket root.
    #[serde(default)]
    pub destination_prefix: Option<String>,
    /// Export format for Google-native items.
    #[serde(default)]
    pub format: Option<String>,
    /// `draft` (default) runs now; `scheduled` leaves a template.
    #[serde(default)]
    pub schedule: Option<String>,
    /// Count and report without writing.
    #[serde(default)]
    pub dry_run: bool,
}

/// `POST /api/external-drives/gdrive/import` — start an import job.
pub async fn create_import(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<ImportBody>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    require_configured()?;
    let remote_id = body.remote_id.trim();
    if remote_id.is_empty() {
        return Err(invalid("remote_id is required"));
    }
    let bucket = body.destination_bucket.trim();
    if bucket.is_empty() {
        return Err(invalid("destination_bucket is required"));
    }
    let branch_id = caller_branch(&state, &user)?;
    authorize_bucket(&state, &user, bucket)?;
    let prefix = validate_prefix(body.destination_prefix.as_deref().unwrap_or(""))?;
    let format = match body
        .format
        .as_deref()
        .map(str::trim)
        .filter(|f| !f.is_empty())
    {
        Some(value) => match ExportFormat::parse(value) {
            Some(format) => Some(format.name().to_string()),
            None => return Err(invalid("format is not supported")),
        },
        None => None,
    };
    let schedule = body
        .schedule
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let next = match schedule {
        Some(value) => transfer_control::next_run(value, Utc::now())
            .map_err(|error| invalid(&error))?,
        None => None,
    };
    if schedule.is_some() && next.is_none() {
        return Err(invalid("schedule has no future firing"));
    }
    // Fail fast on a missing/expired grant instead of creating a job that can
    // only fail on its first request.
    access::gdrive(&state, branch_id).await.map_err(surface)?;
    let destination = if prefix.is_empty() {
        bucket.to_string()
    } else {
        format!("{bucket}/{prefix}")
    };
    let params = serde_json::to_value(&body)
        .map_err(|error| surface(SurfaceError::with_detail(SurfaceCode::InvalidRequest, error.to_string())))?;
    let job_id = {
        let mut conn = super::db::conn(&state.conn)
            .map_err(|e| surface(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
        let job_id = transfer_store::create_job_ext(
            &mut conn,
            branch_id,
            "gdrive",
            "import",
            remote_id,
            &destination,
            schedule,
            &params,
            Some(user.user_id),
        )
        .map_err(|e| surface(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
        if let Some(next) = next {
            transfer_store::set_next_run(&mut conn, job_id, Some(next))
                .map_err(|e| surface(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
        }
        job_id
    };
    if schedule.is_none() {
        let request = gdrive_import::ImportRequest {
            branch_id,
            remote_id: remote_id.to_string(),
            destination_bucket: bucket.to_string(),
            destination_prefix: prefix,
            format,
            dry_run: body.dry_run,
            job_id,
        };
        transfer_control::spawn(job_id, async move {
            gdrive_import::run(state, request).await;
        });
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "job_id": job_id,
            "status": if schedule.is_some() { "scheduled" } else { "running" },
            "direction": "import",
            "schedule": schedule,
            "next_run_at": next,
            "poll": format!("/api/external-drives/transfers/{job_id}"),
        })),
    ))
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ExportBody {
    /// Source GB bucket.
    pub bucket: String,
    /// Source key inside the bucket.
    pub key: String,
    /// Destination Drive folder id; empty means the Drive root.
    #[serde(default)]
    pub folder_id: Option<String>,
    /// Stored name; defaults to the key's last segment.
    #[serde(default)]
    pub name: Option<String>,
    /// MIME type for the remote file.
    #[serde(default)]
    pub mime_type: Option<String>,
    /// Existing Drive file to replace.
    #[serde(default)]
    pub replace_remote_id: Option<String>,
    /// Version the caller saw, for the conflict check.
    #[serde(default)]
    pub expected_version: Option<String>,
    /// `skip` (default), `overwrite` or `keep_both`.
    #[serde(default)]
    pub conflict: Option<String>,
    /// `cron:…`, `every:…` or `once:…`.
    #[serde(default)]
    pub schedule: Option<String>,
}

/// `POST /api/external-drives/gdrive/export` — start an export job.
pub async fn create_export(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<ExportBody>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    require_configured()?;
    let bucket = body.bucket.trim();
    if bucket.is_empty() {
        return Err(invalid("bucket is required"));
    }
    let key = transfer::safe_destination_key("", &body.key).map_err(|issue| {
        let mut response = SurfaceError::new(SurfaceCode::PathRefused).body();
        response["error"] = json!(issue.code());
        (StatusCode::BAD_REQUEST, Json(response))
    })?;
    let branch_id = caller_branch(&state, &user)?;
    authorize_bucket(&state, &user, bucket)?;
    let policy = match body.conflict.as_deref() {
        None => ConflictPolicy::Skip,
        Some(value) => ConflictPolicy::parse(value)
            .ok_or_else(|| invalid("conflict must be skip, overwrite or keep_both"))?,
    };
    if body.expected_version.is_some() && body.replace_remote_id.is_none() {
        return Err(invalid("expected_version requires replace_remote_id"));
    }
    let access = access::gdrive(&state, branch_id).await.map_err(surface)?;
    if !access.connection.can_write() {
        return Err(surface(SurfaceError::new(SurfaceCode::MissingWriteScope)));
    }
    let destination = body
        .folder_id
        .as_deref()
        .map(str::trim)
        .filter(|folder| !folder.is_empty())
        .unwrap_or("root");
    let schedule = body
        .schedule
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let next = match schedule {
        Some(value) => transfer_control::next_run(value, Utc::now())
            .map_err(|error| invalid(&error))?,
        None => None,
    };
    if schedule.is_some() && next.is_none() {
        return Err(invalid("schedule has no future firing"));
    }
    let params = serde_json::to_value(&body)
        .map_err(|error| surface(SurfaceError::with_detail(SurfaceCode::InvalidRequest, error.to_string())))?;
    let job_id = {
        let mut conn = super::db::conn(&state.conn)
            .map_err(|e| surface(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
        let job_id = transfer_store::create_job_ext(
            &mut conn,
            branch_id,
            "gdrive",
            "export",
            &format!("{bucket}/{key}"),
            destination,
            schedule,
            &params,
            Some(user.user_id),
        )
        .map_err(|e| surface(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
        if let Some(next) = next {
            transfer_store::set_next_run(&mut conn, job_id, Some(next))
                .map_err(|e| surface(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
        }
        job_id
    };
    if schedule.is_none() {
        let request = gdrive_export::ExportRequest {
            branch_id,
            bucket: bucket.to_string(),
            key,
            folder_id: body.folder_id.filter(|folder| !folder.trim().is_empty()),
            name: body.name,
            mime_type: body.mime_type,
            replace_remote_id: body.replace_remote_id,
            expected_version: body.expected_version,
            policy,
            job_id,
        };
        transfer_control::spawn(job_id, async move {
            gdrive_export::run(state, request).await;
        });
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "job_id": job_id,
            "status": if schedule.is_some() { "scheduled" } else { "running" },
            "direction": "export",
            "conflict_policy": policy.as_str(),
            "schedule": schedule,
            "next_run_at": next,
            "poll": format!("/api/external-drives/transfers/{job_id}"),
        })),
    ))
}

#[derive(Debug, Deserialize)]
pub struct LimitQuery {
    pub limit: Option<i64>,
}

/// `GET /api/external-drives/transfers` — recent jobs of this branch.
pub async fn list_transfers(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<LimitQuery>,
) -> ApiResult<Json<Value>> {
    let branch_id = caller_branch(&state, &user)?;
    let mut conn = super::db::conn(&state.conn)
        .map_err(|e| surface(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
    let jobs = transfer_store::list_jobs(&mut conn, branch_id, params.limit.unwrap_or(20))
        .map_err(|e| surface(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
    let transfers: Vec<Value> = jobs.iter().map(job_json).collect();
    Ok(Json(json!({ "transfers": transfers })))
}

/// `GET /api/external-drives/transfers/:id` — progress and result.
pub async fn transfer_status(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(job_id): Path<Uuid>,
) -> ApiResult<Json<Value>> {
    let branch_id = caller_branch(&state, &user)?;
    let mut conn = super::db::conn(&state.conn)
        .map_err(|e| surface(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
    let job = transfer_store::get_job(&mut conn, branch_id, job_id)
        .map_err(|e| surface(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?
        .ok_or_else(|| surface(SurfaceError::new(SurfaceCode::NotFound)))?;
    Ok(Json(job_json(&job)))
}

pub(super) fn job_json(job: &TransferJob) -> Value {
    let reconnect = job
        .error_code
        .as_deref()
        .map(|code| {
            matches!(
                code,
                "not_connected" | "reconnect_required" | "missing_write_scope"
            )
        })
        .unwrap_or(false);
    json!({
        "job_id": job.id,
        "provider": job.provider,
        "direction": job.direction,
        "status": job.status,
        "source": job.source,
        "destination": job.destination,
        "total_items": job.total_items,
        "processed_items": job.processed_items,
        "imported_items": job.imported_items,
        "skipped_items": job.skipped_items,
        "failed_items": job.failed_items,
        "bytes": job.bytes,
        "error": job.error_code.as_deref().map(|code| json!({
            "code": code,
            "message": job.error_message,
            "reconnect": reconnect,
            "connect_endpoint": if reconnect {
                Some("/api/external-drives/connect")
            } else {
                None
            },
        })),
        "conflict": job.conflict,
        "report": job.report,
        "schedule": job.schedule,
        "next_run_at": job.next_run_at,
        "paused_reason": job.paused_reason,
        "attempts": job.attempts,
        "max_attempts": job.max_attempts,
        "dead_letter": job.dead_letter,
        "last_run_at": job.last_run_at,
        "created_at": job.created_at,
        "updated_at": job.updated_at,
        "poll": format!("/api/external-drives/transfers/{}", job.id),
    })
}
