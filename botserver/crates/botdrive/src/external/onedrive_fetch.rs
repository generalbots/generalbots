//! Download helpers for the OneDrive import job (#3143).
//!
//! Graph serves an item's bytes from `items/{id}/content`, answering `302` to a
//! short-lived pre-authenticated URL; the shared client follows it and drops the
//! bearer token on the cross-host hop. Throttling answers `429`
//! (`Retry-After`), and `503` is transient, so the download is retried with a
//! capped backoff instead of failing a whole folder on one busy item.

use super::access::OnedriveAccess;
use super::onedrive::{self, BrowseItem};
use super::surface::{SurfaceCode, SurfaceError};
use super::types::SyncError;
use std::time::Duration;

/// Download attempts before a rate-limited item is reported as failed.
const DOWNLOAD_ATTEMPTS: u32 = 3;
/// Longest single backoff inside a job, seconds.
const MAX_BACKOFF_SECS: u64 = 30;

/// The URL for one item's bytes. Pure, and refused for an id that cannot be
/// placed in a path.
pub(super) fn download_url(item: &BrowseItem) -> Result<String, SurfaceError> {
    onedrive::build_content_url(&item.id)
        .ok_or_else(|| SurfaceError::with_detail(SurfaceCode::InvalidRequest, item.id.clone()))
}

/// Download one item with a bounded rate-limit backoff.
pub(super) async fn download_with_retry(
    access: &OnedriveAccess,
    url: &str,
) -> Result<Vec<u8>, SyncError> {
    let mut last = SyncError::RateLimited(None);
    for attempt in 0..DOWNLOAD_ATTEMPTS {
        match request_bytes(&access.http, &access.token, url).await {
            Ok(bytes) => return Ok(bytes),
            Err(error @ SyncError::RateLimited(_)) if attempt + 1 < DOWNLOAD_ATTEMPTS => {
                let secs = error.backoff_secs(attempt).min(MAX_BACKOFF_SECS);
                log::warn!(
                    "OneDrive download rate-limited; retrying in {secs}s (attempt {})",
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
                log::warn!("OneDrive error response body unreadable: {:?}", e);
                String::new()
            }
        };
        return Err(onedrive::classify_status(status.as_u16(), &body));
    }
    res.bytes()
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|e| SyncError::Transient(format!("download body failed: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str) -> BrowseItem {
        BrowseItem {
            id: id.to_string(),
            name: "report.pdf".to_string(),
            ..BrowseItem::default()
        }
    }

    #[test]
    fn a_download_is_addressed_by_item_id() {
        let url = download_url(&item("01ABC!9")).ok();
        assert_eq!(
            url.as_deref(),
            Some("https://graph.microsoft.com/v1.0/me/drive/items/01ABC%219/content")
        );
    }

    #[test]
    fn an_id_that_cannot_be_in_a_path_is_refused() {
        let refused = download_url(&item("../other-item"));
        assert_eq!(
            refused.err().map(|error| error.code()),
            Some(SurfaceCode::InvalidRequest)
        );
    }
}
