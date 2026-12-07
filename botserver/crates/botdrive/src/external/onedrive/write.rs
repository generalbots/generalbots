//! OneDrive writes addressed by folder id, with the `If-Match` conflict guard
//! (#3143).
//!
//! The generic upload path ([`crate::external::onedrive_upload`]) addresses the
//! drive root or the app folder by *path*. The Integrations window exports into
//! a folder the user picked in the tree, so the request has to be addressed by
//! that folder's id — `PUT /me/drive/items/{folder}:/{name}:/content` — and an
//! overwrite has to carry the version the caller saw (`If-Match`), which is what
//! turns a concurrent edit into a `412` instead of a silent data loss.
//!
//! Everything here is pure data so the URL/header construction is asserted
//! without a network.

use super::super::onedrive_upload::sanitize_name;
use super::super::surface::{SurfaceCode, SurfaceError};
use super::super::types::{Provider, SyncError};
use super::super::upload::UploadedFile;
use super::browse::safe_item_id;
use super::delta::{percent_encode, GRAPH_BASE};
use std::time::Duration;

/// Upload attempts before a throttled write is reported as failed.
const UPLOAD_ATTEMPTS: u32 = 2;
/// Longest backoff before retrying an upload, seconds.
const MAX_BACKOFF_SECS: u64 = 20;

/// A prepared Graph upload. `if_match` is `None` for a create and for an
/// unconditional replace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderUpload {
    /// Always `PUT` for a simple upload.
    pub method: &'static str,
    /// Absolute URL.
    pub url: String,
    /// `Content-Type` header for the body.
    pub content_type: String,
    /// `If-Match` header; the version the caller saw.
    pub if_match: Option<String>,
    /// Raw file bytes.
    pub body: Vec<u8>,
}

/// Normalize an entity/content tag into an `If-Match` value. Graph accepts the
/// tags as returned (they include surrounding quotes); an empty value means
/// "no version check".
fn if_match_value(version: Option<&str>) -> Option<String> {
    version
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(String::from)
}

/// Build the upload request.
///
/// * `replace_remote_id` switches to the item endpoint (an update);
/// * otherwise the file is created inside `folder_id`, or at the drive root
///   when no folder is named;
/// * the name is folded into one segment, so a caller-supplied `a/b` cannot
///   create an unintended folder.
///
/// `None` means the caller named an id that is not addressable; the route
/// reports that as `invalid_request` before a job is created.
pub fn build_upload(
    folder_id: Option<&str>,
    name: &str,
    mime_type: &str,
    bytes: &[u8],
    replace_remote_id: Option<&str>,
    if_match: Option<&str>,
) -> Option<FolderUpload> {
    let name = sanitize_name(name);
    let content_type = if mime_type.trim().is_empty() {
        "application/octet-stream".to_string()
    } else {
        mime_type.trim().to_string()
    };
    let (url, if_match) = match replace_remote_id.filter(|id| !id.trim().is_empty()) {
        Some(id) => (
            format!(
                "{GRAPH_BASE}/me/drive/items/{}/content",
                percent_encode(safe_item_id(id)?)
            ),
            if_match_value(if_match),
        ),
        None => {
            let base = match folder_id.map(str::trim).filter(|id| !id.is_empty()) {
                Some(folder) => format!(
                    "{GRAPH_BASE}/me/drive/items/{}:",
                    percent_encode(safe_item_id(folder)?)
                ),
                None => format!("{GRAPH_BASE}/me/drive/root:"),
            };
            (
                format!("{base}/{name}:/content", name = percent_encode(&name)),
                None,
            )
        }
    };
    Some(FolderUpload {
        method: "PUT",
        url,
        content_type,
        if_match,
        body: bytes.to_vec(),
    })
}

/// Send a prepared upload with a bounded throttle retry, and parse the item
/// Graph stored.
pub async fn send(
    http: &reqwest::Client,
    access_token: &str,
    upload: &FolderUpload,
    fallback_name: &str,
) -> Result<UploadedFile, SurfaceError> {
    let mut last = SurfaceError::new(SurfaceCode::RateLimited);
    for attempt in 0..UPLOAD_ATTEMPTS {
        match send_once(http, access_token, upload, fallback_name).await {
            Ok(file) => return Ok(file),
            Err(failure) if failure.code() == SurfaceCode::RateLimited => {
                let secs = SyncError::RateLimited(None)
                    .backoff_secs(attempt)
                    .min(MAX_BACKOFF_SECS);
                log::warn!("OneDrive upload rate-limited; retrying in {secs}s");
                tokio::time::sleep(Duration::from_secs(secs)).await;
                last = failure;
            }
            Err(failure) => return Err(failure),
        }
    }
    Err(last)
}

async fn send_once(
    http: &reqwest::Client,
    access_token: &str,
    upload: &FolderUpload,
    fallback_name: &str,
) -> Result<UploadedFile, SurfaceError> {
    let mut request = http
        .put(&upload.url)
        .bearer_auth(access_token)
        .header(reqwest::header::CONTENT_TYPE, &upload.content_type);
    if let Some(version) = upload.if_match.as_deref() {
        request = request.header(reqwest::header::IF_MATCH, version);
    }
    let res = request
        .body(upload.body.clone())
        .send()
        .await
        .map_err(|e| SurfaceError::with_detail(SurfaceCode::ProviderError, e.to_string()))?;
    let status = res.status();
    let body = match res.text().await {
        Ok(text) => text,
        Err(e) => {
            log::warn!("OneDrive upload response body unreadable: {:?}", e);
            String::new()
        }
    };
    if !status.is_success() {
        log::warn!(
            "OneDrive upload failed: status={} body={}",
            status.as_u16(),
            botlib::text::truncate_with_suffix(body.trim(), 300, "…")
        );
        return Err(write_failure(status.as_u16()));
    }
    let json: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| SurfaceError::with_detail(SurfaceCode::ProviderError, e.to_string()))?;
    let (remote_id, name, link, bytes) =
        super::super::onedrive_upload::parse_upload(&json, fallback_name, upload.body.len());
    if remote_id.is_empty() {
        return Err(SurfaceError::with_detail(
            SurfaceCode::ProviderError,
            "the provider returned no item id",
        ));
    }
    Ok(UploadedFile {
        provider: Provider::OneDrive.as_str(),
        remote_id,
        name,
        web_view_link: link,
        bytes,
    })
}

/// Map a Graph write rejection onto the typed surface vocabulary. `412` is the
/// version guard firing and `409` a same-name collision: both are conflicts the
/// operator resolves, not upstream failures.
fn write_failure(status: u16) -> SurfaceError {
    match status {
        401 | 403 => SurfaceError::new(SurfaceCode::MissingWriteScope),
        409 | 412 => SurfaceError::new(SurfaceCode::Conflict),
        429 => SurfaceError::new(SurfaceCode::RateLimited),
        404 => SurfaceError::new(SurfaceCode::NotFound),
        413 => SurfaceError::new(SurfaceCode::TooLarge),
        other => SurfaceError::with_detail(SurfaceCode::ProviderError, format!("graph {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_create_in_a_folder_is_addressed_by_the_folder_id() {
        let upload = build_upload(
            Some("folder-9"),
            "report.pdf",
            "application/pdf",
            b"x",
            None,
            None,
        );
        let upload = match upload {
            Some(upload) => upload,
            None => panic!("a valid folder id must build"),
        };
        assert_eq!(upload.method, "PUT");
        assert!(upload
            .url
            .ends_with("/me/drive/items/folder-9:/report.pdf:/content"));
        assert_eq!(upload.content_type, "application/pdf");
        assert!(upload.if_match.is_none());
        assert_eq!(upload.body, b"x");
    }

    #[test]
    fn a_root_create_and_an_overwrite_carry_different_guards() {
        let root = build_upload(None, "notes.txt", "", b"y", None, Some("ignored"));
        let root = match root {
            Some(upload) => upload,
            None => panic!("the root is always addressable"),
        };
        assert!(root.url.ends_with("/me/drive/root:/notes.txt:/content"));
        assert_eq!(root.content_type, "application/octet-stream");
        assert!(root.if_match.is_none(), "a create is never conditional");

        let replace = build_upload(
            Some("folder-9"),
            "notes.txt",
            "text/plain",
            b"z",
            Some("item-1"),
            Some("\"cTag-7\""),
        );
        let replace = match replace {
            Some(upload) => upload,
            None => panic!("a valid item id must build"),
        };
        assert!(replace.url.ends_with("/me/drive/items/item-1/content"));
        assert_eq!(replace.if_match.as_deref(), Some("\"cTag-7\""));
    }

    #[test]
    fn a_name_cannot_create_a_folder_and_an_id_cannot_escape() {
        let upload = build_upload(Some("folder-9"), "a/b.txt", "", b"x", None, None);
        let upload = match upload {
            Some(upload) => upload,
            None => panic!("a valid folder id must build"),
        };
        assert!(upload.url.ends_with(":/a-b.txt:/content"));
        assert!(!upload.url.contains(":/a/b"));

        assert!(build_upload(Some("../secret"), "a.txt", "", b"x", None, None).is_none());
        assert!(build_upload(None, "a.txt", "", b"x", Some("item/1"), None).is_none());
    }
}
