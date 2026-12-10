//! OneDrive file surface: browse, shared items, import, export and the
//! reconnect link (#3143).
//!
//! Same contract as the Google Drive surface (#3142), because the Integrations
//! window is one window: a folder page, a job accepted with `202` and a shared
//! `transfers/:id` poll, typed codes (`not_connected`, `reconnect_required`,
//! `missing_write_scope`, `path_refused`, `version_conflict`), and no provider
//! detail in any body.
//!
//! The shared helpers — typed failures, parameter validation, tenant bucket
//! authorization, prefix validation — live in [`crate::external::routes`]; the
//! transfer rows are the same `external_drive_transfers` table, keyed by the
//! `onedrive` provider slug.

use super::access;
use super::config;
use super::onedrive::{
    self,
    transfer::{self, ConflictPolicy},
    BrowseItem, BrowseQuery,
};
use super::routes::{
    authorize_bucket, caller_branch, invalid, validate_prefix, ApiError, ApiResult,
};
use super::surface::{SurfaceCode, SurfaceError};
use super::transfer_store;
use super::{onedrive_export, onedrive_import, transfer_control};
use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    Extension, Json,
};
use botcore::shared::state::AppState;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;

/// Provider slug used by the job rows and the import ledger.
const PROVIDER: &str = "onedrive";
/// The consent endpoint the UI re-opens when a grant is gone.
const CONNECT_ENDPOINT: &str = "/api/external-drives/connect";
/// This provider's own reconnect endpoint, which the typed failures point at.
const RECONNECT_ENDPOINT: &str = "/api/external-drives/onedrive/reconnect";

/// The typed failure, with the reconnect link pointing at this provider's
/// endpoint. The provider detail still stays in the log.
fn typed(error: SurfaceError) -> ApiError {
    let (status, Json(mut body)) = super::routes::surface(error);
    if body.get("reconnect").and_then(Value::as_bool) == Some(true) {
        body["connect_endpoint"] = json!(RECONNECT_ENDPOINT);
    }
    (status, Json(body))
}

fn require_configured() -> Result<(), ApiError> {
    match config::client_for(crate::external::types::Provider::OneDrive) {
        Some(_) => Ok(()),
        None => Err(typed(SurfaceError::new(SurfaceCode::NotConfigured))),
    }
}

pub fn configure() -> axum::Router<Arc<AppState>> {
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/api/external-drives/onedrive/browse", get(browse))
        .route("/api/external-drives/onedrive/shared", get(shared))
        .route("/api/external-drives/onedrive/import", post(create_import))
        .route("/api/external-drives/onedrive/export", post(create_export))
        .route("/api/external-drives/onedrive/reconnect", post(reconnect))
}

#[derive(Debug, Deserialize)]
pub struct BrowseParams {
    pub folder_id: Option<String>,
    pub q: Option<String>,
    pub page_token: Option<String>,
    pub page_size: Option<u32>,
    pub folders_only: Option<bool>,
}

/// `GET /api/external-drives/onedrive/browse` — one folder page or a search.
pub async fn browse(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<BrowseParams>,
) -> ApiResult<Json<Value>> {
    require_configured()?;
    let branch_id = caller_branch(&state, &user)?;
    let search = params.q.filter(|term| !term.trim().is_empty());
    let folder = optional_item_id(params.folder_id.as_deref(), "folder_id")?;
    let folder_id = if search.is_some() {
        folder
    } else {
        Some(folder.unwrap_or_else(|| "root".to_string()))
    };
    let page_token = params
        .page_token
        .as_deref()
        .map(str::trim)
        .filter(|token| !token.is_empty());
    if page_token.is_some_and(|token| !onedrive::safe_page_token(token)) {
        return Err(invalid("page_token is not valid"));
    }
    let access = access::onedrive(&state, branch_id).await.map_err(typed)?;
    let query = BrowseQuery {
        folder_id,
        search,
        page_token: page_token.map(String::from),
        page_size: params.page_size.unwrap_or(0),
        folders_only: params.folders_only.unwrap_or(false),
    };
    let searching = query.is_search();
    let page = onedrive::list_items(&access.http, &access.token, &query)
        .await
        .map_err(|error| typed(SurfaceError::from_sync(&error)))?;
    Ok(Json(json!({
        "folder_id": query.folder_id,
        "query": query.search,
        "search": searching,
        "items": page.items.iter().map(item_json).collect::<Vec<Value>>(),
        "next_page_token": page.next_page_token,
        "has_more": page.next_page_token.is_some(),
        "can_write": access.connection.can_write(),
    })))
}

#[derive(Debug, Deserialize)]
pub struct SharedParams {
    pub page_token: Option<String>,
    pub page_size: Option<u32>,
}

/// `GET /api/external-drives/onedrive/shared` — items other accounts shared.
pub async fn shared(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<SharedParams>,
) -> ApiResult<Json<Value>> {
    require_configured()?;
    let branch_id = caller_branch(&state, &user)?;
    let page_token = params
        .page_token
        .as_deref()
        .map(str::trim)
        .filter(|token| !token.is_empty());
    if page_token.is_some_and(|token| !onedrive::safe_page_token(token)) {
        return Err(invalid("page_token is not valid"));
    }
    let access = access::onedrive(&state, branch_id).await.map_err(typed)?;
    let page = onedrive::list_shared(
        &access.http,
        &access.token,
        page_token,
        params.page_size.unwrap_or(0),
    )
    .await
    .map_err(|error| typed(SurfaceError::from_sync(&error)))?;
    Ok(Json(json!({
        "items": page.items.iter().map(item_json).collect::<Vec<Value>>(),
        "next_page_token": page.next_page_token,
        "has_more": page.next_page_token.is_some(),
        "can_write": access.connection.can_write(),
    })))
}

fn item_json(item: &BrowseItem) -> Value {
    json!({
        "id": item.id,
        "name": item.name,
        "size_bytes": item.size_bytes,
        "mime_type": item.mime_type,
        "modified_at": item.modified_at,
        "created_at": item.created_at,
        "parent_id": item.parent_id,
        "web_url": item.web_url,
        "e_tag": item.e_tag,
        "c_tag": item.c_tag,
        "version": item.version(),
        "is_folder": item.is_folder,
        "is_office": item.is_office,
        "shared": item.shared,
        "preview": {
            "kind": item.preview.code(),
            "inline": item.preview.inline(),
        },
        "download": format!("/api/external-drives/download/onedrive/{}", item.id),
    })
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ImportBody {
    /// OneDrive file or folder id.
    pub remote_id: String,
    /// Destination GB bucket.
    pub destination_bucket: String,
    /// Destination prefix inside the bucket; empty is the bucket root.
    #[serde(default)]
    pub destination_prefix: Option<String>,
    /// `cron:…`, `every:…` or `once:…`.
    #[serde(default)]
    pub schedule: Option<String>,
}

/// `POST /api/external-drives/onedrive/import` — start an import job.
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
    let remote_id = onedrive::safe_item_id(remote_id)
        .ok_or_else(|| invalid("remote_id is not a valid OneDrive item id"))?;
    let bucket = body.destination_bucket.trim();
    if bucket.is_empty() {
        return Err(invalid("destination_bucket is required"));
    }
    let branch_id = caller_branch(&state, &user)?;
    authorize_bucket(&state, &user, bucket)?;
    let prefix = validate_prefix(body.destination_prefix.as_deref().unwrap_or(""))?;
    // Fail fast on a missing/expired grant instead of creating a job that can
    // only fail on its first request.
    access::onedrive(&state, branch_id).await.map_err(typed)?;
    let destination = if prefix.is_empty() {
        bucket.to_string()
    } else {
        format!("{bucket}/{prefix}")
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
    let params = serde_json::to_value(&body)
        .map_err(|error| typed(SurfaceError::with_detail(SurfaceCode::InvalidRequest, error.to_string())))?;
    let job_id = {
        let mut conn = super::db::conn(&state.conn)
            .map_err(|e| typed(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
        let job_id = transfer_store::create_job_ext(
            &mut conn,
            branch_id,
            PROVIDER,
            "import",
            remote_id,
            &destination,
            schedule,
            &params,
            Some(user.user_id),
        )
        .map_err(|e| typed(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
        if let Some(next) = next {
            transfer_store::set_next_run(&mut conn, job_id, Some(next))
                .map_err(|e| typed(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
        }
        job_id
    };
    if schedule.is_none() {
        let request = onedrive_import::ImportRequest {
            branch_id,
            remote_id: remote_id.to_string(),
            destination_bucket: bucket.to_string(),
            destination_prefix: prefix,
            job_id,
        };
        transfer_control::spawn(job_id, async move {
            onedrive_import::run(state, request).await;
        });
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "job_id": job_id,
            "status": if schedule.is_some() { "scheduled" } else { "running" },
            "provider": PROVIDER,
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
    /// Destination OneDrive folder id; empty means the drive root.
    #[serde(default)]
    pub folder_id: Option<String>,
    /// Stored name; defaults to the key's last segment.
    #[serde(default)]
    pub name: Option<String>,
    /// MIME type for the remote file.
    #[serde(default)]
    pub mime_type: Option<String>,
    /// Existing OneDrive file to replace.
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

/// `POST /api/external-drives/onedrive/export` — start an export job.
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
    let folder_id = optional_item_id(body.folder_id.as_deref(), "folder_id")?;
    let replace_remote_id =
        optional_item_id(body.replace_remote_id.as_deref(), "replace_remote_id")?;
    let branch_id = caller_branch(&state, &user)?;
    authorize_bucket(&state, &user, bucket)?;
    let policy = match body.conflict.as_deref() {
        None => ConflictPolicy::Skip,
        Some(value) => ConflictPolicy::parse(value)
            .ok_or_else(|| invalid("conflict must be skip, overwrite or keep_both"))?,
    };
    if body.expected_version.is_some() && replace_remote_id.is_none() {
        return Err(invalid("expected_version requires replace_remote_id"));
    }
    let access = access::onedrive(&state, branch_id).await.map_err(typed)?;
    if !access.connection.can_write() {
        return Err(typed(SurfaceError::new(SurfaceCode::MissingWriteScope)));
    }
    let destination = folder_id.as_deref().unwrap_or("root");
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
        .map_err(|error| typed(SurfaceError::with_detail(SurfaceCode::InvalidRequest, error.to_string())))?;
    let job_id = {
        let mut conn = super::db::conn(&state.conn)
            .map_err(|e| typed(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
        let job_id = transfer_store::create_job_ext(
            &mut conn,
            branch_id,
            PROVIDER,
            "export",
            &format!("{bucket}/{key}"),
            destination,
            schedule,
            &params,
            Some(user.user_id),
        )
        .map_err(|e| typed(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
        if let Some(next) = next {
            transfer_store::set_next_run(&mut conn, job_id, Some(next))
                .map_err(|e| typed(SurfaceError::with_detail(SurfaceCode::ProviderError, e)))?;
        }
        job_id
    };
    if schedule.is_none() {
        let request = onedrive_export::ExportRequest {
            branch_id,
            bucket: bucket.to_string(),
            key,
            folder_id,
            name: body.name,
            mime_type: body.mime_type,
            replace_remote_id,
            expected_version: body.expected_version,
            policy,
            job_id,
        };
        transfer_control::spawn(job_id, async move {
            onedrive_export::run(state, request).await;
        });
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "job_id": job_id,
            "status": if schedule.is_some() { "scheduled" } else { "running" },
            "provider": PROVIDER,
            "direction": "export",
            "conflict_policy": policy.as_str(),
            "schedule": schedule,
            "next_run_at": next,
            "poll": format!("/api/external-drives/transfers/{job_id}"),
        })),
    ))
}

/// Validate an optional item id coming from a query or a body. `None` or an
/// empty value means "not provided"; anything else must be addressable.
fn optional_item_id(value: Option<&str>, field: &str) -> Result<Option<String>, ApiError> {
    let Some(raw) = value.map(str::trim).filter(|id| !id.is_empty()) else {
        return Ok(None);
    };
    onedrive::safe_item_id(raw)
        .map(|id| Some(id.to_string()))
        .ok_or_else(|| invalid(&format!("{field} is not a valid OneDrive item id")))
}

/// `POST /api/external-drives/onedrive/reconnect` — hand the client a fresh
/// consent URL for this provider. This is the endpoint a `reconnect_required`
/// answer points at, so the UI never has to know which deployment hosts OAuth.
pub async fn reconnect(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let provider = crate::external::types::Provider::OneDrive;
    let client = config::client_for(provider)
        .ok_or_else(|| typed(SurfaceError::new(SurfaceCode::NotConfigured)))?;
    let branch_id = caller_branch(&state, &user)?;
    let base = config::base_from_headers(
        &headers,
        header_str(&headers, "x-forwarded-host").as_deref(),
        header_str(&headers, "x-forwarded-proto").as_deref(),
    )
    .or_else(|| config::base_from_headers(&headers, None, None));
    let redirect_uri = config::redirect_uri(base.as_deref());
    let verifier = crate::external::crypto::code_verifier();
    let challenge = crate::external::crypto::code_challenge(&verifier);
    let token = crate::external::crypto::state_token_with_verifier(
        branch_id,
        provider,
        Some(verifier.as_str()),
    );
    let authorize = onedrive::authorize_url_with_pkce(
        &client.tenant_id,
        &client.client_id,
        &redirect_uri,
        &token,
        Some(challenge.as_str()),
    );
    Ok(Json(json!({
        "provider": PROVIDER,
        "connected": false,
        "authorize_url": authorize,
        "redirect_uri": redirect_uri,
        "connect_endpoint": CONNECT_ENDPOINT,
    })))
}

fn header_str(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}
