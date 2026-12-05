//! Download helpers for the Drive import job (#3142).
//!
//! A Google-native item is fetched through `files.export`; a blob through
//! `files.get?alt=media`. Both can answer `403 rateLimitExceeded`, so the
//! download is wrapped in the sync vocabulary's backoff, capped so one job
//! cannot sleep for the whole retry window.

use super::access::GdriveAccess;
use super::gdrive::{
    self,
    transfer::{self, TransferError},
    BrowseItem,
};
use super::surface::{SurfaceCode, SurfaceError};
use super::types::SyncError;
use std::time::Duration;

/// Download attempts before a rate-limited item is reported as failed.
const DOWNLOAD_ATTEMPTS: u32 = 3;
/// Longest single backoff inside a job, seconds.
const MAX_BACKOFF_SECS: u64 = 30;

/// URL, stored name and MIME type for one item's bytes. Pure.
pub(super) fn download_target(
    item: &BrowseItem,
    requested_format: Option<&str>,
) -> Result<(String, String, String), (SurfaceCode, String)> {
    let mime = item
        .mime_type
        .clone()
        .unwrap_or_else(|| "application/octet-stream".to_string());
    if !item.google_native {
        return Ok((
            gdrive::media_download_url(&item.id),
            item.name.clone(),
            mime,
        ));
    }
    let format =
        transfer::resolve_export_format(&mime, requested_format).map_err(|error| match error {
            TransferError::UnsupportedFormat { requested, .. } => (
                SurfaceCode::InvalidRequest,
                requested.unwrap_or_else(|| mime.clone()),
            ),
            TransferError::Path(issue) => (SurfaceCode::PathRefused, issue.code().to_string()),
        })?;
    match format {
        Some(format) => Ok((
            gdrive::export_url(&item.id, format),
            gdrive::export_file_name(&item.name, format),
            format.mime_type().to_string(),
        )),
        None => Ok((
            gdrive::media_download_url(&item.id),
            item.name.clone(),
            mime,
        )),
    }
}

/// Validate and join one folder segment onto the relative path. The provider's
/// own names are filterable input too: a `..` or a control character is a
/// refusal, not something to silently rewrite.
pub(super) fn join_relative(parent: &str, name: &str) -> Result<String, SurfaceError> {
    let candidate = if parent.is_empty() {
        name.to_string()
    } else {
        format!("{parent}/{name}")
    };
    transfer::safe_destination_key("", &candidate)
        .map_err(|issue| SurfaceError::with_detail(SurfaceCode::PathRefused, issue.code()))
}

/// Download one item's bytes with a bounded rate-limit backoff.
pub(super) async fn download_with_retry(
    access: &GdriveAccess,
    url: &str,
) -> Result<Vec<u8>, SyncError> {
    let mut last = SyncError::RateLimited(None);
    for attempt in 0..DOWNLOAD_ATTEMPTS {
        match request_bytes(&access.http, &access.token, url).await {
            Ok(bytes) => return Ok(bytes),
            Err(error @ SyncError::RateLimited(_)) if attempt + 1 < DOWNLOAD_ATTEMPTS => {
                let secs = error.backoff_secs(attempt).min(MAX_BACKOFF_SECS);
                log::warn!(
                    "gdrive download rate-limited; retrying in {secs}s (attempt {})",
                    attempt + 1
                );
                tokio::time::sleep(Duration::from_secs(secs)).await;
                last = error;
            }
            Err(error) => return Err(error),
        }
    }
    Err(last)
}

async fn request_bytes(
    http: &reqwest::Client,
    access_token: &str,
    url: &str,
) -> Result<Vec<u8>, SyncError> {
    let res = http
        .get(url)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| SyncError::Transient(format!("download request failed: {e}")))?;
    let status = res.status();
    if !status.is_success() {
        let body = match res.text().await {
            Ok(text) => text,
            Err(e) => {
                log::warn!("Google Drive error response body unreadable: {:?}", e);
                String::new()
            }
        };
        return Err(gdrive::classify_status(status.as_u16(), &body));
    }
    res.bytes()
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|e| SyncError::Transient(format!("download body failed: {e}")))
}
