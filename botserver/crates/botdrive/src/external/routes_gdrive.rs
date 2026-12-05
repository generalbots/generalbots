//! Google Drive browse surface: shared drives and folder pages (#3142).
//!
//! The transfer handlers live in [`crate::external::routes_transfers`]; this
//! file owns the read side and the helpers both routers share. Two boundaries
//! hold for every handler:
//!
//! * the caller's branch decides the connection, exactly like the sync routes;
//! * a GB bucket named in a transfer body is only honored after
//!   [`crate::tenant_access::authorize`] accepts it, so an import cannot be
//!   aimed at another tenant's bucket.

use super::access;
use super::config;
use super::gdrive::{
    self,
    browse::{BrowseItem, BrowseQuery},
    transfer,
};
use super::routes::{caller_branch, ApiError, ApiResult};
use super::surface::{SurfaceCode, SurfaceError};
use axum::{
    extract::{Query, State},
    http::StatusCode,
    Extension, Json,
};
use botcore::shared::state::AppState;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

/// Turn a typed surface failure into the HTTP answer. Provider detail stays in
/// the log.
pub(super) fn surface(error: SurfaceError) -> ApiError {
    log::warn!(
        "external drive gdrive: code={} detail={:?}",
        error.code().code(),
        error.detail()
    );
    (error.status(), Json(error.body()))
}

pub(super) fn invalid(message: &str) -> ApiError {
    let mut body = SurfaceError::new(SurfaceCode::InvalidRequest).body();
    body["error"] = json!(message);
    (StatusCode::BAD_REQUEST, Json(body))
}

pub(super) fn authorize_bucket(
    state: &AppState,
    user: &AuthenticatedUser,
    bucket: &str,
) -> Result<(), ApiError> {
    let user_id = if user.user_id.is_nil() {
        "default".to_string()
    } else {
        user.user_id.to_string()
    };
    let request = crate::tenant_access::BucketRequest::new(&user_id, &state.bucket_name, bucket)
        .with_email(user.email.as_deref());
    match crate::tenant_access::authorize(&state.conn, request) {
        crate::tenant_access::TenantAccess::Allowed => Ok(()),
        crate::tenant_access::TenantAccess::Denied => Err(surface(SurfaceError::with_detail(
            SurfaceCode::ProviderDenied,
            "destination bucket is outside the caller's tenant",
        ))),
    }
}

pub(super) fn validate_prefix(prefix: &str) -> Result<String, ApiError> {
    if prefix.trim().is_empty() {
        return Ok(String::new());
    }
    transfer::safe_destination_key(prefix, "").map_err(|issue| {
        let mut body = SurfaceError::new(SurfaceCode::PathRefused).body();
        body["error"] = json!(issue.code());
        (StatusCode::BAD_REQUEST, Json(body))
    })
}

fn require_configured() -> Result<(), ApiError> {
    match config::client_for(crate::external::types::Provider::GoogleDrive) {
        Some(_) => Ok(()),
        None => Err(surface(SurfaceError::new(SurfaceCode::NotConfigured))),
    }
}

pub fn configure() -> axum::Router<Arc<AppState>> {
    use axum::routing::get;
    axum::Router::new()
        .route(
            "/api/external-drives/gdrive/drives",
            get(list_shared_drives),
        )
        .route("/api/external-drives/gdrive/browse", get(browse_folder))
        .merge(crate::external::routes_transfers::configure())
}

#[derive(Debug, Deserialize)]
pub struct DrivesQuery {
    pub page_token: Option<String>,
    pub page_size: Option<u32>,
}

/// `GET /api/external-drives/gdrive/drives` — shared drives the grant can see.
pub async fn list_shared_drives(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<DrivesQuery>,
) -> ApiResult<Json<Value>> {
    require_configured()?;
    let branch_id = caller_branch(&state, &user)?;
    let access = access::gdrive(&state, branch_id).await.map_err(surface)?;
    let page = gdrive::list_drives(
        &access.http,
        &access.token,
        params.page_token.as_deref(),
        params.page_size.unwrap_or(0),
    )
    .await
    .map_err(|error| surface(SurfaceError::from_sync(&error)))?;
    let drives: Vec<Value> = page
        .drives
        .into_iter()
        .map(|drive| {
            json!({
                "id": drive.id,
                "name": drive.name,
                "kind": drive.kind,
            })
        })
        .collect();
    Ok(Json(json!({
        "drives": drives,
        "next_page_token": page.next_page_token,
    })))
}

#[derive(Debug, Deserialize)]
pub struct BrowseParams {
    pub folder_id: Option<String>,
    pub drive_id: Option<String>,
    pub q: Option<String>,
    pub page_token: Option<String>,
    pub page_size: Option<u32>,
    pub full_text: Option<bool>,
    pub folders_only: Option<bool>,
}

/// `GET /api/external-drives/gdrive/browse` — one folder page.
pub async fn browse_folder(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<BrowseParams>,
) -> ApiResult<Json<Value>> {
    require_configured()?;
    let branch_id = caller_branch(&state, &user)?;
    let access = access::gdrive(&state, branch_id).await.map_err(surface)?;
    let query = BrowseQuery {
        parent_id: Some(
            params
                .folder_id
                .filter(|folder| !folder.trim().is_empty())
                .unwrap_or_else(|| "root".to_string()),
        ),
        drive_id: params.drive_id.filter(|drive| !drive.trim().is_empty()),
        search: params.q.filter(|term| !term.trim().is_empty()),
        page_token: params.page_token.filter(|token| !token.is_empty()),
        page_size: params.page_size.unwrap_or(0),
        full_text: params.full_text.unwrap_or(false),
        folders_only: params.folders_only.unwrap_or(false),
    };
    let page = gdrive::list_children(&access.http, &access.token, &query)
        .await
        .map_err(|error| surface(SurfaceError::from_sync(&error)))?;
    let items: Vec<Value> = page.items.iter().map(item_json).collect();
    Ok(Json(json!({
        "folder_id": query.parent_id,
        "drive_id": query.drive_id,
        "items": items,
        "next_page_token": page.next_page_token,
        "has_more": page.next_page_token.is_some(),
        "can_write": access.connection.can_write(),
    })))
}

fn item_json(item: &BrowseItem) -> Value {
    let formats: Vec<Value> = item
        .export_formats()
        .iter()
        .map(|format| {
            json!({
                "format": format.name(),
                "mime_type": format.mime_type(),
                "extension": format.extension(),
            })
        })
        .collect();
    let owners: Vec<Value> = item
        .owners
        .iter()
        .map(|owner| {
            json!({
                "display_name": owner.display_name,
                "email_address": owner.email_address,
            })
        })
        .collect();
    json!({
        "id": item.id,
        "name": item.name,
        "mime_type": item.mime_type,
        "size_bytes": item.size_bytes,
        "modified_at": item.modified_at,
        "owners": owners,
        "parents": item.parents,
        "shared": item.shared,
        "web_view_link": item.web_view_link,
        "version": item.version,
        "is_folder": item.is_folder,
        "google_native": item.google_native,
        "export_formats": formats,
    })
}
