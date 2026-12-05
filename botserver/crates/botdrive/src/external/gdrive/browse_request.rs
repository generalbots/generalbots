//! Network half of the Drive browser (#3142): the paged GETs.
//!
//! Split from [`super::browse`] so the query builder and the parsers stay pure
//! and testable. Every failure is classified by the existing sync vocabulary;
//! the route maps it onto a typed [`super::super::surface::SurfaceError`].

use super::browse::{
    build_list_url, parse_browse_page, parse_drive_page, parse_item, BrowseItem, BrowsePage,
    BrowseQuery, DrivePage, DRIVES_FIELDS, ITEM_FIELDS,
};
use super::parse::{classify_status, percent_encode, truncate, DRIVE_API};
use crate::external::types::SyncError;
use serde_json::Value;

/// Fetch one page of a folder listing.
pub async fn list_children(
    http: &reqwest::Client,
    access_token: &str,
    query: &BrowseQuery,
) -> Result<BrowsePage, SyncError> {
    let json = get_json(http, access_token, &build_list_url(query)).await?;
    Ok(parse_browse_page(&json))
}

/// Fetch one page of shared drives the grant can see.
pub async fn list_drives(
    http: &reqwest::Client,
    access_token: &str,
    page_token: Option<&str>,
    page_size: u32,
) -> Result<DrivePage, SyncError> {
    let size = match page_size {
        0 => super::browse::DEFAULT_PAGE_SIZE,
        other => other.min(super::browse::MAX_PAGE_SIZE),
    };
    let mut url = format!(
        "{DRIVE_API}/drives?pageSize={size}&fields={}",
        percent_encode(DRIVES_FIELDS)
    );
    if let Some(token) = page_token.filter(|token| !token.is_empty()) {
        url.push_str(&format!("&pageToken={}", percent_encode(token)));
    }
    let json = get_json(http, access_token, &url).await?;
    Ok(parse_drive_page(&json))
}

/// Metadata for one file or folder. `Ok(None)` means 404: the item exists
/// somewhere but not in this grant, which is a normal answer for a stale id.
pub async fn file_metadata(
    http: &reqwest::Client,
    access_token: &str,
    file_id: &str,
) -> Result<Option<BrowseItem>, SyncError> {
    let url = format!(
        "{DRIVE_API}/files/{}?fields={}&supportsAllDrives=true",
        percent_encode(file_id),
        percent_encode(ITEM_FIELDS)
    );
    let res = http
        .get(&url)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| SyncError::Transient(format!("metadata request failed: {e}")))?;
    let status = res.status();
    let body = match res.text().await {
        Ok(text) => text,
        Err(e) => {
            log::warn!("Google Drive error response body unreadable: {:?}", e);
            String::new()
        }
    };
    if status.as_u16() == 404 {
        return Ok(None);
    }
    if !status.is_success() {
        return Err(classify_status(status.as_u16(), &body));
    }
    let json: Value = serde_json::from_str(&body)
        .map_err(|e| SyncError::Transient(format!("metadata response unreadable: {e}")))?;
    Ok(parse_item(&json))
}

/// Shared JSON GET: the provider body is only ever read for classification and
/// is never forwarded to a client.
pub(super) async fn get_json(
    http: &reqwest::Client,
    access_token: &str,
    url: &str,
) -> Result<Value, SyncError> {
    let res = http
        .get(url)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| SyncError::Transient(format!("drive request failed: {e}")))?;
    let status = res.status();
    let body = match res.text().await {
        Ok(text) => text,
        Err(e) => {
            log::warn!("Google Drive error response body unreadable: {:?}", e);
            String::new()
        }
    };
    if !status.is_success() {
        let error = classify_status(status.as_u16(), &body);
        log::warn!(
            "Google Drive browse {} failed: {}",
            status.as_u16(),
            truncate(&body)
        );
        return Err(error);
    }
    serde_json::from_str(&body)
        .map_err(|e| SyncError::Transient(format!("drive response unreadable: {e}")))
}
