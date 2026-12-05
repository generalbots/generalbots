//! Network half of the OneDrive browser (#3143): the paged GETs.
//!
//! Split from [`super::browse`] so the URL builders and the parsers stay pure
//! and testable. Every failure is classified by the existing sync vocabulary
//! ([`super::delta::classify_status`]); the route maps it onto a typed
//! [`crate::external::surface::SurfaceError`].

use super::browse::{
    build_browse_url, build_item_url, build_shared_url, parse_item, parse_page, BrowsePage,
    BrowseQuery,
};
use super::delta::{classify_status, truncate};
use super::BrowseItem;
use crate::external::types::SyncError;
use serde_json::Value;

/// Fetch one page of a folder listing or a search.
pub async fn list_items(
    http: &reqwest::Client,
    access_token: &str,
    query: &BrowseQuery,
) -> Result<BrowsePage, SyncError> {
    let json = get_json(http, access_token, &build_browse_url(query)).await?;
    Ok(parse_page(&json, query.folders_only))
}

/// Fetch one page of the items other accounts shared with this one.
pub async fn list_shared(
    http: &reqwest::Client,
    access_token: &str,
    page_token: Option<&str>,
    page_size: u32,
) -> Result<BrowsePage, SyncError> {
    let json = get_json(http, access_token, &build_shared_url(page_token, page_size)).await?;
    Ok(parse_page(&json, false))
}

/// Metadata for one item. `Ok(None)` means 404: the item exists somewhere but
/// not in this grant, which is a normal answer for a stale id.
pub async fn item_metadata(
    http: &reqwest::Client,
    access_token: &str,
    item_id: &str,
) -> Result<Option<BrowseItem>, SyncError> {
    let url = build_item_url(item_id)
        .ok_or_else(|| SyncError::Permanent("item id is not addressable".to_string()))?;
    let json = match get_json_or_404(http, access_token, &url).await? {
        Some(json) => json,
        None => return Ok(None),
    };
    Ok(parse_item(&json))
}

/// Shared JSON GET: the provider body is only ever read for classification and
/// is never forwarded to a client.
async fn get_json(
    http: &reqwest::Client,
    access_token: &str,
    url: &str,
) -> Result<Value, SyncError> {
    get_json_or_404(http, access_token, url)
        .await?
        .ok_or_else(|| SyncError::Permanent("the provider item does not exist".to_string()))
}

async fn get_json_or_404(
    http: &reqwest::Client,
    access_token: &str,
    url: &str,
) -> Result<Option<Value>, SyncError> {
    let res = http
        .get(url)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| SyncError::Transient(format!("graph request failed: {e}")))?;
    let status = res.status();
    let body = match res.text().await {
        Ok(text) => text,
        Err(e) => {
            log::warn!("OneDrive browse error response body unreadable: {:?}", e);
            String::new()
        }
    };
    if status.as_u16() == 404 {
        return Ok(None);
    }
    if !status.is_success() {
        let error = classify_status(status.as_u16(), &body);
        log::warn!(
            "OneDrive browse {} failed: {}",
            status.as_u16(),
            truncate(&body)
        );
        return Err(error);
    }
    serde_json::from_str(&body)
        .map(Some)
        .map_err(|e| SyncError::Transient(format!("graph response unreadable: {e}")))
}
