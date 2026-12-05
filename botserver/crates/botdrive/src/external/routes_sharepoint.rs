//! SharePoint browse surface: sites, libraries, lists, columns and rows
//! (#3144).
//!
//! The Integrations window asks "which sites can I reach, what is in this
//! library, what columns does this list have, what are its rows?" — one page at
//! a time. Every answer carries the opaque `next_page_token` Graph returned; the
//! server rebuilds the URL, so a caller can only ever ask for the next page of
//! the same listing.
//!
//! The same contract as OneDrive (#3143): typed failures (`not_connected`,
//! `reconnect_required`, `missing_write_scope`, `provider_denied`), a reconnect
//! endpoint in the body, and no provider detail echoed. The transfer routes
//! live in [`super::routes_sharepoint_transfers`].

use super::access;
use super::config;
use super::routes::{caller_branch, invalid, ApiError, ApiResult};
use super::routes_sharepoint_transfers;
use super::sharepoint::{
    self,
    graph::MAX_COLUMNS,
    types::{ColumnInfo, ColumnMapping, LibraryItem, ListRow, MappingError, PageQuery},
};
use super::surface::{SurfaceCode, SurfaceError};
use crate::external::types::Provider;
use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    Extension, Json,
};
use botcore::shared::state::AppState;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

/// Provider slug used by the job rows and the ledger.
pub(super) const PROVIDER: &str = "sharepoint";
/// The consent endpoint the UI re-opens when a grant is gone.
const CONNECT_ENDPOINT: &str = "/api/external-drives/connect";
/// This provider's own reconnect endpoint, which typed failures point at.
pub(super) const RECONNECT_ENDPOINT: &str = "/api/external-drives/sharepoint/reconnect";

pub fn configure() -> axum::Router<Arc<AppState>> {
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/api/external-drives/sharepoint/sites", get(sites))
        .route(
            "/api/external-drives/sharepoint/libraries",
            get(libraries),
        )
        .route("/api/external-drives/sharepoint/lists", get(lists))
        .route("/api/external-drives/sharepoint/columns", get(columns))
        .route("/api/external-drives/sharepoint/items", get(items))
        .route("/api/external-drives/sharepoint/browse", get(browse))
        .route(
            "/api/external-drives/sharepoint/reconnect",
            post(reconnect),
        )
        .merge(routes_sharepoint_transfers::configure())
}

/// A typed failure, with the reconnect link pointing at this provider.
pub(super) fn typed(error: SurfaceError) -> ApiError {
    let (status, Json(mut body)) = super::routes::surface(error);
    if body.get("reconnect").and_then(Value::as_bool) == Some(true) {
        body["connect_endpoint"] = json!(RECONNECT_ENDPOINT);
    }
    (status, Json(body))
}

/// A mapping failure: `422` with per-field codes. No value is echoed.
pub(super) fn mapping_error(errors: Vec<MappingError>) -> ApiError {
    let mut body = SurfaceError::new(SurfaceCode::InvalidMapping).body();
    body["errors"] = sharepoint::errors_json(&errors);
    (StatusCode::UNPROCESSABLE_ENTITY, Json(body))
}

pub(super) fn require_configured() -> Result<(), ApiError> {
    match config::client_for(Provider::SharePoint) {
        Some(_) => Ok(()),
        None => Err(typed(SurfaceError::new(SurfaceCode::NotConfigured))),
    }
}

/// Validate a required id parameter.
pub(super) fn item_id(value: &str, field: &str) -> Result<String, ApiError> {
    let value = value.trim();
    sharepoint::safe_id(value)
        .map(String::from)
        .ok_or_else(|| invalid(&format!("{field} is not a valid SharePoint id")))
}

fn optional_id(value: Option<&str>, field: &str) -> Result<Option<String>, ApiError> {
    let Some(raw) = value.map(str::trim).filter(|id| !id.is_empty()) else {
        return Ok(None);
    };
    item_id(raw, field).map(Some)
}

fn page_query(page_token: Option<&str>, page_size: Option<u32>) -> Result<PageQuery, ApiError> {
    let page_token = page_token
        .map(str::trim)
        .filter(|token| !token.is_empty());
    if page_token.is_some_and(|token| !sharepoint::safe_page_token(token)) {
        return Err(invalid("page_token is not valid"));
    }
    Ok(PageQuery {
        page_token: page_token.map(String::from),
        page_size: page_size.unwrap_or(0),
    })
}

#[derive(Debug, Deserialize)]
pub struct SitesParams {
    pub q: Option<String>,
    pub page_token: Option<String>,
    pub page_size: Option<u32>,
}

/// `GET /api/external-drives/sharepoint/sites` — sites, or one search.
pub async fn sites(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<SitesParams>,
) -> ApiResult<Json<Value>> {
    require_configured()?;
    let branch_id = caller_branch(&state, &user)?;
    let query = page_query(params.page_token.as_deref(), params.page_size)?;
    let access = access::sharepoint(&state, branch_id).await.map_err(typed)?;
    let page = sharepoint::fetch_sites(&access.http, &access.token, &query, params.q.as_deref())
        .await
        .map_err(|error| typed(error))?;
    Ok(Json(json!({
        "sites": page.items.iter().map(site_json).collect::<Vec<Value>>(),
        "next_page_token": page.next_page_token,
        "has_more": page.next_page_token.is_some(),
        "can_write": access.connection.can_write(),
    })))
}

#[derive(Debug, Deserialize)]
pub struct SiteParams {
    pub site_id: String,
    pub page_token: Option<String>,
    pub page_size: Option<u32>,
}

/// `GET /api/external-drives/sharepoint/libraries` — site document libraries.
pub async fn libraries(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<SiteParams>,
) -> ApiResult<Json<Value>> {
    require_configured()?;
    let branch_id = caller_branch(&state, &user)?;
    let site_id = item_id(&params.site_id, "site_id")?;
    let query = page_query(params.page_token.as_deref(), params.page_size)?;
    let access = access::sharepoint(&state, branch_id).await.map_err(typed)?;
    let page = sharepoint::fetch_libraries(&access.http, &access.token, &site_id, &query)
        .await
        .map_err(typed)?;
    Ok(Json(json!({
        "site_id": site_id,
        "libraries": page.items.iter().map(|library| json!({
            "id": library.id,
            "name": library.name,
            "web_url": library.web_url,
            "drive_type": library.drive_type,
        })).collect::<Vec<Value>>(),
        "next_page_token": page.next_page_token,
        "has_more": page.next_page_token.is_some(),
        "browse_endpoint": "/api/external-drives/sharepoint/browse",
    })))
}

/// `GET /api/external-drives/sharepoint/lists` — every list, libraries included.
pub async fn lists(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<SiteParams>,
) -> ApiResult<Json<Value>> {
    require_configured()?;
    let branch_id = caller_branch(&state, &user)?;
    let site_id = item_id(&params.site_id, "site_id")?;
    let query = page_query(params.page_token.as_deref(), params.page_size)?;
    let access = access::sharepoint(&state, branch_id).await.map_err(typed)?;
    let page = sharepoint::fetch_lists(&access.http, &access.token, &site_id, &query)
        .await
        .map_err(typed)?;
    Ok(Json(json!({
        "site_id": site_id,
        "lists": page.items.iter().map(list_json).collect::<Vec<Value>>(),
        "next_page_token": page.next_page_token,
        "has_more": page.next_page_token.is_some(),
    })))
}

#[derive(Debug, Deserialize)]
pub struct ListParams {
    pub site_id: String,
    pub list_id: String,
    pub page_token: Option<String>,
    pub page_size: Option<u32>,
}

/// `GET /api/external-drives/sharepoint/columns` — the list schema.
pub async fn columns(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<ListParams>,
) -> ApiResult<Json<Value>> {
    require_configured()?;
    let branch_id = caller_branch(&state, &user)?;
    let site_id = item_id(&params.site_id, "site_id")?;
    let list_id = item_id(&params.list_id, "list_id")?;
    let access = access::sharepoint(&state, branch_id).await.map_err(typed)?;
    let columns =
        sharepoint::fetch_columns(&access.http, &access.token, &site_id, &list_id)
            .await
            .map_err(typed)?;
    Ok(Json(json!({
        "site_id": site_id,
        "list_id": list_id,
        "columns": columns.iter().map(column_json).collect::<Vec<Value>>(),
        "truncated": columns.len() >= MAX_COLUMNS,
    })))
}

/// `GET /api/external-drives/sharepoint/items` — list rows with paging.
pub async fn items(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<ListParams>,
) -> ApiResult<Json<Value>> {
    require_configured()?;
    let branch_id = caller_branch(&state, &user)?;
    let site_id = item_id(&params.site_id, "site_id")?;
    let list_id = item_id(&params.list_id, "list_id")?;
    let query = page_query(params.page_token.as_deref(), params.page_size)?;
    let access = access::sharepoint(&state, branch_id).await.map_err(typed)?;
    let columns = sharepoint::fetch_columns(&access.http, &access.token, &site_id, &list_id)
        .await
        .map_err(typed)?;
    let page = sharepoint::fetch_rows(
        &access.http,
        &access.token,
        &site_id,
        &list_id,
        &query,
    )
    .await
    .map_err(typed)?;
    let visible: Vec<&ColumnInfo> = columns.iter().filter(|column| !column.hidden).collect();
    Ok(Json(json!({
        "site_id": site_id,
        "list_id": list_id,
        "columns": visible.iter().map(|column| column_json(column)).collect::<Vec<Value>>(),
        "items": page.items.iter().map(|row| row_json(row, &visible)).collect::<Vec<Value>>(),
        "next_page_token": page.next_page_token,
        "has_more": page.next_page_token.is_some(),
        "can_write": access.connection.can_write(),
    })))
}

#[derive(Debug, Deserialize)]
pub struct BrowseParams {
    pub drive_id: String,
    pub folder_id: Option<String>,
    pub page_token: Option<String>,
    pub page_size: Option<u32>,
}

/// `GET /api/external-drives/sharepoint/browse` — one library folder page.
pub async fn browse(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<BrowseParams>,
) -> ApiResult<Json<Value>> {
    require_configured()?;
    let branch_id = caller_branch(&state, &user)?;
    let drive_id = item_id(&params.drive_id, "drive_id")?;
    let folder_id = optional_id(params.folder_id.as_deref(), "folder_id")?;
    let query = page_query(params.page_token.as_deref(), params.page_size)?;
    let access = access::sharepoint(&state, branch_id).await.map_err(typed)?;
    let page = sharepoint::fetch_library_items(
        &access.http,
        &access.token,
        &drive_id,
        folder_id.as_deref(),
        &query,
    )
    .await
    .map_err(typed)?;
    Ok(Json(json!({
        "drive_id": drive_id,
        "folder_id": folder_id,
        "items": page.items.iter().map(library_item_json).collect::<Vec<Value>>(),
        "next_page_token": page.next_page_token,
        "has_more": page.next_page_token.is_some(),
        "can_write": access.connection.can_write(),
    })))
}

/// `POST /api/external-drives/sharepoint/reconnect` — fresh consent URL.
pub async fn reconnect(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let provider = Provider::SharePoint;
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
    let authorize = crate::external::onedrive::authorize_url_with_scopes(
        &client.tenant_id,
        &client.client_id,
        &redirect_uri,
        &token,
        Some(challenge.as_str()),
        provider.scopes(),
    );
    Ok(Json(json!({
        "provider": PROVIDER,
        "connected": false,
        "authorize_url": authorize,
        "redirect_uri": redirect_uri,
        "connect_endpoint": CONNECT_ENDPOINT,
    })))
}

pub(super) fn header_str(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn site_json(site: &sharepoint::Site) -> Value {
    json!({
        "id": site.id,
        "name": site.name,
        "display_name": site.display_name,
        "web_url": site.web_url,
        "last_modified": site.last_modified,
    })
}

fn list_json(list: &sharepoint::ListInfo) -> Value {
    json!({
        "id": list.id,
        "name": list.name,
        "display_name": list.display_name,
        "description": list.description,
        "web_url": list.web_url,
        "template": list.template,
        "is_library": list.is_library(),
    })
}

fn column_json(column: &ColumnInfo) -> Value {
    json!({
        "internal_name": column.internal_name,
        "display_name": column.display_name,
        "kind": column.kind.code(),
        "required": column.required,
        "read_only": column.read_only,
        "hidden": column.hidden,
        "choices": column.choices,
    })
}

fn row_json(row: &ListRow, columns: &[&ColumnInfo]) -> Value {
    let cells: Vec<Value> = columns
        .iter()
        .map(|column| {
            json!({
                "column": column.internal_name,
                "display_name": column.display_name,
                "kind": column.kind.code(),
                "value": row.fields.get(&column.internal_name).cloned().unwrap_or(Value::Null),
            })
        })
        .collect();
    json!({
        "id": row.id,
        "e_tag": row.e_tag,
        "version": row.version(),
        "modified_at": row.modified_at,
        "created_at": row.created_at,
        "web_url": row.web_url,
        "fields": row.fields,
        "cells": cells,
    })
}

fn library_item_json(item: &LibraryItem) -> Value {
    json!({
        "id": item.id,
        "name": item.name,
        "size_bytes": item.size_bytes,
        "is_folder": item.is_folder,
        "mime_type": item.mime_type,
        "modified_at": item.modified_at,
        "web_url": item.web_url,
        "e_tag": item.e_tag,
    })
}

/// Parse a caller mapping body into the internal shape.
pub(super) fn parse_mapping(raw: &[MappingBody]) -> Vec<ColumnMapping> {
    raw.iter()
        .filter(|entry| !entry.source.trim().is_empty() && !entry.target.trim().is_empty())
        .map(|entry| ColumnMapping {
            source: entry.source.trim().to_string(),
            target: entry.target.trim().to_string(),
            key: entry.key.unwrap_or(false),
        })
        .collect()
}

/// One mapping entry as the client sends it.
#[derive(Debug, Clone, Deserialize)]
pub struct MappingBody {
    pub source: String,
    pub target: String,
    #[serde(default)]
    pub key: Option<bool>,
}
