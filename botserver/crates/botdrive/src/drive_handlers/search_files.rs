use super::*;
use super::list_files::is_sample_key;
use crate::layout_structure::LayoutLocation;
use std::time::{Duration, Instant};

/// #1638 — Drive search across the caller's buckets, matching file names and
/// (bounded) text extracted from the file bodies.
pub async fn search_files(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<SearchQueryParams>,
) -> Result<Json<Vec<FileListItem>>, (StatusCode, Json<serde_json::Value>)> {
    // #1801 — local backend search: walk the allowlisted root on the server's
    // filesystem instead of OtterIO. Without this, the toolbar search in the
    // Home tab (and any local root) returned no matches / an error even
    // though the files were visible in the listing.
    if crate::local_fs::is_local_backend(params.backend.as_deref(), params.bucket.as_deref()) {
        let root =
            crate::local_fs::requested_root(params.root.as_deref(), params.bucket.as_deref());
        let query = params.query.clone().unwrap_or_else(String::new);
        let items = crate::local_fs::search_local_files(root, None, &query)
            .await
            .map_err(|e| err(StatusCode::BAD_REQUEST, &e))?;
        return Ok(Json(items));
    }
    let drive = get_drive(&state)?;
    let scope = params.scope.unwrap_or_else(FileScope::default);
    let uid = effective_uid(&state, &user, params.user_id.as_deref());
    let current_bucket = resolve_bucket(
        &state,
        params.bucket.as_deref(),
        &scope,
        Some(uid.as_str()),
        None,
        &user,
    )?;
    let prefix = resolve_scope_prefix(&scope, &uid);
    let query = params.query.unwrap_or_else(String::new);
    let query_lower = query.trim().to_lowercase();
    if query_lower.is_empty() {
        return Ok(Json(Vec::new()));
    }

    // #1638 — "search everywhere" means every bucket this caller may address,
    // never another tenant's. Without `all_buckets` the old single-bucket
    // behaviour is preserved for callers that ask for it explicitly.
    let search_all = params.all_buckets.unwrap_or(false);
    let mut buckets: Vec<String> = if search_all {
        super::cached_quota::allowed_buckets_for(&state, &user)
    } else {
        vec![current_bucket.clone()]
    };
    buckets.retain(|b| !b.trim().is_empty());
    let mut seen_buckets = std::collections::HashSet::new();
    buckets.retain(|bucket| seen_buckets.insert(bucket.clone()));

    // Global "search everywhere" must find files across the user's allowed
    // buckets (including bot gbdrive conversation artifacts saved by the VM),
    // so do not restrict listing to the scope prefix in that mode. Scoped/single-
    // bucket search keeps the existing prefix behavior.
    let list_prefix: Option<&str> = if search_all || prefix.is_empty() {
        None
    } else {
        Some(&prefix)
    };

    let search_content = params.content.unwrap_or(true);
    // #3102 — a phrase that exists only inside a scan must be the top hit, so
    // a content match outranks a file that merely carries the phrase in its
    // name. The rank travels with the item and the sort is stable, so the
    // listing order survives inside each group.
    let mut hits: Vec<(u8, FileListItem)> = Vec::new();
    let mut content_scanned = 0usize;
    let mut seen_folders: std::collections::HashSet<(String, String)> =
        std::collections::HashSet::new();
    // Search is interactive: bound the body scan instead of hanging a UI
    // request for tens of seconds behind 120 sequential S3 GETs.
    let scan_deadline = Instant::now() + SEARCH_CONTENT_BUDGET;

    for bucket in &buckets {
        // One metadata listing gives keys and sizes (no second LIST call).
        let objects = match drive
            .list_objects_with_metadata(bucket, list_prefix)
            .await
        {
            Ok(objects) => objects,
            Err(e) => {
                warn!("search: listing {bucket} failed: {e}");
                continue;
            }
        };

        // Walk the keys themselves: build_file_list_items collapses nested
        // objects into their top-level folder, so a file inside a folder was
        // invisible to search. Folder markers and parent folders are included
        // as folder rows so a created folder is findable by name too.
        for object in objects {
            let key = object.key;
            if is_sample_key(&key) {
                continue;
            }
            if key.split('/').any(|part| part == ".versions" || part == ".trash") {
                continue;
            }
            for (folder_name, folder_path) in
                super::search_folders::matching_folders(list_prefix, &key, &query_lower)
            {
                if seen_folders.insert((bucket.clone(), folder_path.clone())) {
                    hits.push((
                        1,
                        FileListItem {
                            name: folder_name,
                            path: folder_path,
                            is_dir: true,
                            size: 0,
                            modified: None,
                            is_kb: false,
                            is_public: false,
                            bucket: (buckets.len() > 1).then(|| bucket.clone()),
                            match_kind: Some("name".to_string()),
                            match_location: None,
                        },
                    ));
                }
            }
            if key.ends_with('/') {
                continue;
            }
            let Some(name) = key.rsplit('/').next().filter(|name| !name.is_empty()) else {
                continue;
            };
            let name_match = name.to_lowercase().contains(&query_lower);
            let content = if !name_match
                && search_content
                && content_scanned < SEARCH_MAX_CONTENT_FILES
                && Instant::now() < scan_deadline
            {
                content_scanned += 1;
                object_contains_query(drive.as_ref(), bucket, &key, name, &query_lower).await
            } else {
                ContentMatch::None
            };
            if !name_match && content.is_none() {
                continue;
            }
            // A body match outranks a name-only match; inside each group the
            // listing order is preserved by the stable sort below.
            let (rank, match_kind, match_location) = match content {
                ContentMatch::Layout(location) => (0, "layout", Some(location)),
                ContentMatch::Text => (0, "text", None),
                ContentMatch::None => (1, "name", None),
            };
            hits.push((
                rank,
                FileListItem {
                    name: name.to_string(),
                    path: key.clone(),
                    is_dir: false,
                    size: object.size,
                    modified: None,
                    is_kb: key.contains(".gbkb"),
                    is_public: false,
                    bucket: (buckets.len() > 1).then(|| bucket.clone()),
                    match_kind: Some(match_kind.to_string()),
                    match_location,
                },
            ));
        }
    }

    hits.sort_by_key(|(rank, _)| *rank);
    let filtered: Vec<FileListItem> = hits.into_iter().map(|(_, item)| item).collect();

    Ok(Json(filtered))
}

/// Upper bounds for the content scan: a search must not turn into a full
/// bucket download. The newest/biggest documents beyond these limits are
/// still findable by name.
const SEARCH_MAX_CONTENT_FILES: usize = 120;
const SEARCH_MAX_CONTENT_BYTES: usize = 4 * 1024 * 1024;
/// Wall-clock budget for the interactive body scan. Name matches are always
/// complete; body matches stop once the budget is spent instead of hanging.
const SEARCH_CONTENT_BUDGET: Duration = Duration::from_secs(6);
/// Per-object read timeout for body scanning.
const SEARCH_READ_TIMEOUT: Duration = Duration::from_secs(3);

fn is_text_like(ext: &str) -> bool {
    matches!(
        ext,
        "txt"
            | "md"
            | "markdown"
            | "csv"
            | "tsv"
            | "json"
            | "jsonl"
            | "html"
            | "htm"
            | "xml"
            | "yaml"
            | "yml"
            | "toml"
            | "ini"
            | "log"
            | "rs"
            | "js"
            | "ts"
            | "py"
            | "sh"
            | "bas"
            | "sql"
            | "css"
    )
}

/// How an object matched the query. `Text` is a body match read by the plain
/// extractors; `Layout` is a body match the layout parser found inside a scan
/// or a photo (#3102) together with the typed locator that says where the
/// phrase lives. Both outrank a name-only match.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ContentMatch {
    None,
    Text,
    Layout(LayoutLocation),
}

impl ContentMatch {
    fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

/// True for the formats the layout parser can read: a PDF without a text
/// layer and every still image. A PDF that does have a text layer still goes
/// through the ordinary extractor first; the layout parser is its fallback.
/// The set is shared with the knowledge-base ingestion path (#3102), so one
/// list decides which files the parser is asked about.
fn is_layout_ext(name: &str) -> bool {
    crate::layout_ingest::is_layout_candidate(name)
}

#[cfg(feature = "drive")]
fn extract_pdf(path: &std::path::Path) -> String {
    match crate::vectordb::extract_pdf_text_sync(path) {
        Ok(text) => text,
        Err(e) => {
            log::warn!("PDF text extraction failed: {:?}", e);
            String::new()
        }
    }
}
#[cfg(not(feature = "drive"))]
fn extract_pdf(path: &std::path::Path) -> String {
    let _ = path;
    String::new()
}

#[cfg(feature = "drive")]
fn extract_docx(path: &std::path::Path) -> String {
    match crate::vectordb::extract_docx_text_sync(path) {
        Ok(text) => text,
        Err(e) => {
            log::warn!("DOCX text extraction failed: {:?}", e);
            String::new()
        }
    }
}
#[cfg(not(feature = "drive"))]
fn extract_docx(path: &std::path::Path) -> String {
    let _ = path;
    String::new()
}

#[cfg(feature = "sheet")]
fn extract_xlsx(path: &std::path::Path) -> String {
    match crate::vectordb::extract_xlsx_text_sync(path) {
        Ok(text) => text,
        Err(e) => {
            log::warn!("XLSX text extraction failed: {:?}", e);
            String::new()
        }
    }
}
#[cfg(not(feature = "sheet"))]
fn extract_xlsx(path: &std::path::Path) -> String {
    let _ = path;
    String::new()
}

/// True when the object's body contains the query. Text formats are read
/// directly; PDF/DOCX/XLSX go through the same extractors the indexer uses,
/// via a short-lived temp file. When those find nothing and the layout parser
/// can read the format, it reads the scan or the photo directly from the same
/// bytes (#3102). Any failure is a non-match, never an error that aborts the
/// whole search.
async fn object_contains_query(
    drive: &dyn botlib::traits::DriveRepository,
    bucket: &str,
    key: &str,
    name: &str,
    query_lower: &str,
) -> ContentMatch {
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    let office = matches!(ext.as_str(), "pdf" | "docx" | "xlsx");
    let layout = is_layout_ext(name);
    if !is_text_like(&ext) && !office && !layout {
        return ContentMatch::None;
    }
    let bytes = match tokio::time::timeout(SEARCH_READ_TIMEOUT, drive.get_object(bucket, key)).await
    {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(e)) => {
            warn!("search: reading {bucket}/{key} failed: {e}");
            return ContentMatch::None;
        }
        Err(_) => {
            warn!("search: reading {bucket}/{key} timed out");
            return ContentMatch::None;
        }
    };
    if bytes.is_empty() || bytes.len() > SEARCH_MAX_CONTENT_BYTES {
        return ContentMatch::None;
    }
    if is_text_like(&ext) {
        return if String::from_utf8_lossy(&bytes)
            .to_lowercase()
            .contains(query_lower)
        {
            ContentMatch::Text
        } else {
            ContentMatch::None
        };
    }

    let tmp = std::env::temp_dir().join(format!("gb-search-{}.{ext}", uuid::Uuid::new_v4()));
    if tokio::fs::write(&tmp, &bytes).await.is_err() {
        return ContentMatch::None;
    }
    let path = tmp.clone();
    let extracted = tokio::task::spawn_blocking(move || {
        let text = match ext.as_str() {
            "pdf" => extract_pdf(&path),
            "docx" => extract_docx(&path),
            "xlsx" => extract_xlsx(&path),
            _ => String::new(),
        };
        if let Err(e) = std::fs::remove_file(&path) {
            log::warn!(
                "Failed to remove temporary search file {}: {e}",
                path.display()
            );
        }
        text
    })
    .await;
    let text = match extracted {
        Ok(text) => text,
        Err(e) => {
            log::warn!("Background text extraction task failed: {:?}", e);
            String::new()
        }
    };
    if text.to_lowercase().contains(query_lower) {
        return ContentMatch::Text;
    }

    // No text layer: the ordinary extractors answer with nothing. Read the
    // same bytes with the layout parser so a scan-only phrase is still a hit,
    // and hand the answer the locator that says which section or table holds
    // it (the typed fallback ladder lives in `layout_structure`).
    if !layout {
        return ContentMatch::None;
    }
    match crate::layout_ingest::layout_hit(&bytes, name).await {
        Some(hit) if hit.text.to_lowercase().contains(query_lower) => {
            let location = crate::layout_ingest::locate(&hit, query_lower)
                .unwrap_or_else(|| hit.structure.whole_document());
            ContentMatch::Layout(location)
        }
        _ => ContentMatch::None,
    }
}

#[cfg(test)]
mod search_content_tests {
    use super::{is_layout_ext, is_text_like};

    #[test]
    fn text_formats_are_scanned() {
        for ext in ["txt", "md", "csv", "json", "html", "rs", "bas"] {
            assert!(is_text_like(ext), "{ext} should be treated as text");
        }
    }

    #[test]
    fn binary_formats_are_not_read_as_text() {
        for ext in ["png", "jpg", "zip", "mp4", "exe"] {
            assert!(!is_text_like(ext), "{ext} must not be read as text");
        }
    }

    /// #3102 — the formats the layout parser can read are offered to it: a
    /// scanned PDF has no text layer and a receipt photo is an image. The
    /// same list decides what the knowledge-base ingestion parses.
    #[test]
    fn scans_and_photos_reach_the_layout_parser() {
        for name in [
            "contract.pdf",
            "receipt.png",
            "photo.jpg",
            "IMG_1.jpeg",
            "page.tif",
            "page.tiff",
            "board.bmp",
            "diagram.webp",
        ] {
            assert!(is_layout_ext(name), "{name} should reach the layout parser");
        }
        for name in ["manual.docx", "data.xlsx", "archive.zip", "clip.mp4"] {
            assert!(
                !is_layout_ext(name),
                "{name} must not reach the layout parser"
            );
        }
    }

    /// #4244 — internal sample mirrors (`.sample/<owner>/<run>/...`) never
    /// match ordinary search or listings, while a real user folder named
    /// `Sample` stays visible.
    #[test]
    fn sample_mirror_keys_are_hidden_but_real_sample_folders_survive() {
        use super::is_sample_key;
        for hidden in [
            ".sample",
            ".sample/",
            ".sample/owner/run/Turmas/Plano.pdf",
            "users/u1/.sample/owner/run/file.xlsx",
        ] {
            assert!(is_sample_key(hidden), "{hidden} must stay hidden");
        }
        for visible in [
            "users/u1/Sample/Turmas/Plano.pdf",
            "users/u1/sample-workday.docx",
            "users/u1/my.sample/file.txt",
            "users/u1/.sample-report/file.txt",
        ] {
            assert!(!is_sample_key(visible), "{visible} must remain visible");
        }
    }

    /// A body match outranks a name-only match, so a phrase that exists only
    /// inside the scan is the first hit.
    #[test]
    fn a_body_match_outranks_a_name_only_match() {
        let mut hits: Vec<(u8, &str)> = vec![
            (1, "scan-of-meeting.pdf"),
            (0, "notes.txt"),
            (1, "q3-report.pdf"),
        ];
        hits.sort_by_key(|(rank, _)| *rank);
        assert_eq!(hits.first().map(|(_, name)| *name), Some("notes.txt"));
        assert_eq!(hits.len(), 3, "a match is never dropped by the ranking");
    }
}
