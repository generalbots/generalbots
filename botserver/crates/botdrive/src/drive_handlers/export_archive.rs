use super::*;

use serde::Deserialize;

use std::io::{Seek, Write};

use axum::http::{header, HeaderValue};
use axum::response::{IntoResponse, Response};

/// Maximum number of files a single export may contain.
///
/// GHSA-6fxx-f4xc-mhrq — the archive is built from a folder listing, so the
/// entry count is the first budget that has to be enforced: it bounds the ZIP
/// central directory and stops one request from walking an unbounded tree.
const EXPORT_MAX_ENTRIES: usize = 1_000;

/// Bounds path strings retained before ZIP writing and keeps pathological
/// nested names from consuming the export's memory budget.
const EXPORT_MAX_ENTRY_PATH_BYTES: usize = 4 * 1024;

/// Aggregate bytes read from Drive across the whole export.
///
/// Every object is buffered before it is written into the archive, so this cap
/// limits the sum of all `get_object` reads in one request. It is checked
/// against the declared object size before the read starts and against the
/// real length after it, so an object that lies about its size is still caught.
const EXPORT_MAX_SOURCE_BYTES: u64 = 64 * 1024 * 1024;

/// Aggregate bytes written into the in-memory ZIP.
///
/// The archive stays in memory, so the sink itself refuses to grow past this
/// cap: an over-budget export answers 413 instead of exhausting the heap.
const EXPORT_MAX_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;

/// Extra room for the ZIP central directory written by `finish()`.
///
/// `finish()` writes the directory after the last file; reserving a fixed
/// amount above the archive budget keeps a completed archive inside the sink
/// cap instead of being misreported as a server error.
const EXPORT_DIRECTORY_RESERVE_BYTES: u64 = 256 * 1024;

/// Marker error used by the bounded sink so an over-budget write is never
/// confused with a real I/O failure.
const EXPORT_ARCHIVE_BUDGET_ERROR: &str = "export archive byte budget exceeded";

#[derive(Debug, Deserialize)]
pub struct ExportArchiveBody {
    /// Individual files (paths relative to the caller's scope).
    pub paths: Option<Vec<String>>,
    /// Or a whole folder, exported recursively.
    pub folder: Option<String>,
    pub bucket: Option<String>,
    pub scope: Option<FileScope>,
    pub user_id: Option<String>,
}

/// Whether an archive already holding `count` entries may accept one more.
fn entry_budget_allows(count: usize) -> bool {
    count < EXPORT_MAX_ENTRIES
}

/// ZIP paths are interpreted on multiple operating systems. Refuse names that
/// could become absolute or traverse after extraction, including literal
/// backslashes from object-store keys (which are not separators in Drive).
fn safe_zip_entry_path(path: &str) -> bool {
    if path.is_empty()
        || path.len() > EXPORT_MAX_ENTRY_PATH_BYTES
        || path.starts_with('/')
        || path.contains('\\')
        || path.chars().any(char::is_control)
    {
        return false;
    }
    path.split('/')
        // Reject colons in every segment, not only a drive prefix at the
        // beginning. A nested drive-looking component or NTFS alternate data
        // stream can otherwise be interpreted differently by extractors.
        .all(|part| !part.is_empty() && part != "." && part != ".." && !part.contains(':'))
}

/// Charges `requested` bytes against `consumed`, returning the new total.
///
/// `None` means the charge would cross `cap`; the caller must then fail closed
/// before reading or writing anything further.
fn charge_bytes(consumed: u64, requested: u64, cap: u64) -> Option<u64> {
    consumed
        .checked_add(requested)
        .filter(|total| *total <= cap)
}

fn payload_too_large(detail: &str) -> (StatusCode, Json<serde_json::Value>) {
    err(StatusCode::PAYLOAD_TOO_LARGE, detail)
}

fn source_budget_error() -> (StatusCode, Json<serde_json::Value>) {
    payload_too_large(&format!(
        "Export is larger than the {} MiB source budget; split the selection",
        EXPORT_MAX_SOURCE_BYTES / (1024 * 1024)
    ))
}

fn archive_budget_error() -> (StatusCode, Json<serde_json::Value>) {
    payload_too_large(&format!(
        "Export is larger than the {} MiB archive budget; split the selection",
        EXPORT_MAX_ARCHIVE_BYTES / (1024 * 1024)
    ))
}

/// In-memory ZIP sink with a hard aggregate cap.
///
/// Memory exhaustion is the risk the advisory describes, so the cap lives on
/// the writer: a chunk that would move the cursor past the budget is refused
/// and the flag is set, letting the handler answer 413 instead of truncating.
struct BoundedArchive {
    inner: std::io::Cursor<Vec<u8>>,
    cap: u64,
    exceeded: bool,
}

impl BoundedArchive {
    fn new(cap: u64) -> Self {
        Self {
            inner: std::io::Cursor::new(Vec::new()),
            cap,
            exceeded: false,
        }
    }

    fn exceeded(&self) -> bool {
        self.exceeded
    }

    fn into_inner(self) -> Vec<u8> {
        self.inner.into_inner()
    }
}

impl Write for BoundedArchive {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let end = self.inner.position().saturating_add(buf.len() as u64);
        if end > self.cap {
            self.exceeded = true;
            return Err(std::io::Error::other(EXPORT_ARCHIVE_BUDGET_ERROR));
        }
        self.inner.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

impl Seek for BoundedArchive {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(pos)
    }
}

fn zip_error(
    error: &zip::result::ZipError,
    exceeded: bool,
) -> (StatusCode, Json<serde_json::Value>) {
    if exceeded {
        archive_budget_error()
    } else {
        err(StatusCode::INTERNAL_SERVER_ERROR, &format!("zip: {error}"))
    }
}

/// Collects the export entry list, enforcing the entry budget while listing so
/// an over-budget folder is refused before any object is downloaded.
fn push_entry(
    entries: &mut Vec<String>,
    entry: String,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if !entry_budget_allows(entries.len()) {
        return Err(payload_too_large(&format!(
            "Export has more than {EXPORT_MAX_ENTRIES} files; split the selection"
        )));
    }
    entries.push(entry);
    Ok(())
}

/// `POST /api/files/export` — one zip archive for a selection of files or a
/// folder (#1639). The archive keeps the folder structure below the requested
/// folder and never escapes the caller's scope prefix.
pub async fn export_archive(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<ExportArchiveBody>,
) -> Result<Response, (StatusCode, Json<serde_json::Value>)> {
    let drive = get_drive(&state)?;
    let scope = req.scope.unwrap_or_else(FileScope::default);
    let uid = effective_uid(&state, &user, req.user_id.as_deref());
    let bucket = resolve_bucket(
        &state,
        req.bucket.as_deref(),
        &scope,
        Some(uid.as_str()),
        None,
        &user,
    )?;
    let prefix = resolve_scope_prefix(&scope, &uid);

    let mut entries: Vec<String> = Vec::new();
    if let Some(folder) = req.folder.as_deref() {
        let folder = normalize_path(folder);
        if folder.is_empty() {
            return Err(err(StatusCode::BAD_REQUEST, "folder is empty"));
        }
        // `folder` arrives relative to the caller's scope while `prefix`
        // already carries users/{uid}/; concatenating both produced a prefix
        // that never matched (user-scope folder downloads returned 400).
        let folder_prefix = format!("{}/", scoped_key(&prefix, &folder).trim_end_matches('/'));
        // GHSA-p3r3-8r4v-hmp2: never export a foreign users/<owner>/ subtree.
        if !crate::tenant_access::path_belongs_to_owner(folder_prefix.trim_end_matches('/'), &uid)
            && !is_platform_admin(&state, &user)
        {
            return Err(err(StatusCode::FORBIDDEN, "Access denied for this path"));
        }
        let keys = drive
            .list_objects(&bucket, Some(&folder_prefix))
            .await
            .map_err(|e| err(StatusCode::BAD_REQUEST, &format!("Folder not found: {e}")))?;
        for key in keys {
            let relative = key.strip_prefix(&folder_prefix).unwrap_or(&key);
            if relative.is_empty() || relative.ends_with('/') {
                continue;
            }
            let entry = format!("{folder}/{relative}");
            if !safe_zip_entry_path(&entry) {
                return Err(err(
                    StatusCode::BAD_REQUEST,
                    "Export contains a file path that is unsafe in archives",
                ));
            }
            push_entry(&mut entries, entry)?;
        }
    }
    for path in req.paths.unwrap_or_else(Vec::new) {
        let path = normalize_path(&path);
        if !path.is_empty() && !path.ends_with('/') {
            if !safe_zip_entry_path(&path) {
                return Err(err(
                    StatusCode::BAD_REQUEST,
                    "Export contains a file path that is unsafe in archives",
                ));
            }
            push_entry(&mut entries, path)?;
        }
    }
    entries.sort();
    entries.dedup();
    if entries.is_empty() {
        return Err(err(StatusCode::BAD_REQUEST, "Nothing to export"));
    }

    let sink_cap = EXPORT_MAX_ARCHIVE_BYTES.saturating_add(EXPORT_DIRECTORY_RESERVE_BYTES);
    // GHSA-6fxx-f4xc-mhrq — the budgets above bound one request, not how many
    // run at once: without this permit N concurrent exports each hold a sink of
    // up to `sink_cap` plus the object being read. The gate queues briefly and
    // then answers 429/507 instead of letting memory pile up.
    let permit = super::export_admission::admit_export(Some(uid.as_str())).await?;
    let mut archive = zip::ZipWriter::new(BoundedArchive::new(sink_cap));
    let mut source_used: u64 = 0;
    for entry in &entries {
        let key = scoped_key(&prefix, entry);
        // Fail closed before buffering: when Drive reports the size, the read
        // only starts if it still fits the aggregate input budget.
        if let Ok(Some(meta)) = drive.get_object_metadata(&bucket, &key).await {
            if charge_bytes(source_used, meta.size, EXPORT_MAX_SOURCE_BYTES).is_none() {
                return Err(source_budget_error());
            }
        }
        let bytes = match drive.get_object(&bucket, &key).await {
            Ok(bytes) => bytes,
            Err(e) => {
                warn!("export: skipping {entry}: {e}");
                continue;
            }
        };
        // Charge the real length: an object that reported a smaller size is
        // still refused before it reaches the archive.
        source_used = match charge_bytes(source_used, bytes.len() as u64, EXPORT_MAX_SOURCE_BYTES) {
            Some(total) => total,
            None => return Err(source_budget_error()),
        };
        let options = zip::write::FileOptions::<()>::default();
        archive
            .start_file(entry.as_str(), options)
            .map_err(|e| {
                let exceeded = archive.get_ref().is_some_and(BoundedArchive::exceeded);
                zip_error(&e, exceeded)
            })?;
        archive.write_all(&bytes).map_err(|e| {
            let exceeded = archive.get_ref().is_some_and(BoundedArchive::exceeded);
            if exceeded {
                archive_budget_error()
            } else {
                err(StatusCode::INTERNAL_SERVER_ERROR, &format!("zip: {e}"))
            }
        })?;
    }
    let exceeded_before_finish = archive.get_ref().is_some_and(BoundedArchive::exceeded);
    let archive_bytes = archive
        .finish()
        .map_err(|e| zip_error(&e, exceeded_before_finish))?
        .into_inner();
    if archive_bytes.len() as u64 > sink_cap {
        return Err(archive_budget_error());
    }
    botlog::safe_info!(
        "exported {} entries from {bucket} as a {} byte archive (class={})",
        entries.len(),
        archive_bytes.len(),
        permit.class().as_str()
    );

    let mut response = archive_bytes.into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"general-bots-export.zip\""),
    );
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_budget_stops_at_the_limit() {
        assert!(entry_budget_allows(0));
        assert!(entry_budget_allows(EXPORT_MAX_ENTRIES - 1));
        assert!(!entry_budget_allows(EXPORT_MAX_ENTRIES));
        assert!(!entry_budget_allows(EXPORT_MAX_ENTRIES + 1));
    }

    #[test]
    fn byte_budget_rejects_any_charge_past_the_cap() {
        assert_eq!(charge_bytes(0, 10, 100), Some(10));
        assert_eq!(charge_bytes(90, 10, 100), Some(100));
        assert_eq!(charge_bytes(91, 10, 100), None);
        assert_eq!(charge_bytes(u64::MAX, 1, u64::MAX), None);
    }

    #[test]
    fn bounded_archive_accepts_writes_up_to_the_cap() {
        let mut sink = BoundedArchive::new(8);
        assert!(sink.write_all(b"12345678").is_ok());
        assert!(!sink.exceeded());
        assert_eq!(sink.inner.into_inner(), b"12345678".to_vec());
    }

    #[test]
    fn bounded_archive_refuses_the_write_that_crosses_the_cap() {
        let mut sink = BoundedArchive::new(8);
        assert!(sink.write_all(b"1234").is_ok());
        let error = sink.write_all(b"56789").expect_err("must fail closed");
        assert_eq!(error.kind(), std::io::ErrorKind::Other);
        assert!(sink.exceeded(), "the sink must flag the budget breach");
        assert_eq!(
            sink.inner.into_inner(),
            b"1234".to_vec(),
            "no partial bytes may be appended past the budget"
        );
    }

    #[test]
    fn zip_export_paths_reject_cross_platform_traversal_and_absolute_names() {
        for unsafe_path in [
            "../secret.txt",
            "site/../secret.txt",
            "site//secret.txt",
            "site/./index.html",
            "site\\..\\secret.txt",
            "C:/secret.txt",
            "C:secret.txt",
            "folder/C:/secret.txt",
            "folder/file.txt:stream",
            "/rooted.txt",
            "site/line\nfeed.txt",
        ] {
            assert!(
                !safe_zip_entry_path(unsafe_path),
                "{unsafe_path:?} must not be written into a ZIP"
            );
        }
        assert!(safe_zip_entry_path("site/index.html"));
        assert!(safe_zip_entry_path("site/..b.txt"));
        assert!(!safe_zip_entry_path(&format!(
            "{}.txt",
            "a".repeat(EXPORT_MAX_ENTRY_PATH_BYTES)
        )));
        assert!(safe_zip_entry_path(&"a".repeat(EXPORT_MAX_ENTRY_PATH_BYTES)));
    }
}
