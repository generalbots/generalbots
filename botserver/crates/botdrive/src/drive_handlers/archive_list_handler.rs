//! #4663 — Archive inspection endpoints:
//! `GET /api/files/archive`, `GET /api/files/archive/entry` and the format
//! matrix `GET /api/files/archive/formats`.

use super::archive_common::*;
use super::archive_safe::*;
use super::archive_service;
use super::archive_types::*;
use super::*;
use axum::http::{header, HeaderValue};
use axum::response::{IntoResponse, Response};

#[derive(serde::Deserialize)]
pub struct ArchiveListQuery {
    pub bucket: Option<String>,
    pub path: String,
    pub scope: Option<FileScope>,
    pub user_id: Option<String>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub folder: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct ArchiveEntryQuery {
    pub bucket: Option<String>,
    pub path: String,
    pub entry: String,
    pub scope: Option<FileScope>,
    pub user_id: Option<String>,
    pub download: Option<bool>,
}

pub async fn archive_formats() -> Json<serde_json::Value> {
    Json(archive_service::format_matrix_json())
}

pub async fn archive_list(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<ArchiveListQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let (_resolved, clean, data) = read_archive_source(
        &state,
        &user,
        query.bucket.as_deref(),
        &query.path,
        query.scope.as_ref(),
        query.user_id.as_deref(),
    )
    .await?;
    let summary = archive_service::summarize(&clean, &data);
    let folder_filter = match query.folder.as_deref() {
        Some(raw) if !raw.trim().is_empty() => Some(
            safe_folder_path(raw).map_err(archive_issue_response)?,
        ),
        _ => None,
    };
    let all_entries = summary.entries.clone();
    let filtered: Vec<ArchiveEntry> = match folder_filter.as_deref() {
        Some(folder) => {
            let prefix = format!("{folder}/");
            all_entries
                .into_iter()
                .filter(|entry| entry.name == folder || entry.name.starts_with(&prefix))
                .collect()
        }
        None => all_entries,
    };
    let total = filtered.len();
    let page_size = query
        .page_size
        .unwrap_or(ARCHIVE_LIST_PAGE_DEFAULT)
        .clamp(1, ARCHIVE_LIST_PAGE_MAX) as usize;
    let page = query.page.unwrap_or(1).max(1) as usize;
    let start = page.saturating_sub(1).saturating_mul(page_size);
    let slice: Vec<ArchiveEntry> = filtered.into_iter().skip(start).take(page_size).collect();
    let has_more = start.saturating_add(slice.len()) < total;
    let mut value = serde_json::to_value(&summary).map_err(|error| {
        warn!("archive summary serialization failed: {error}");
        err(StatusCode::INTERNAL_SERVER_ERROR, "Archive summary unavailable")
    })?;
    if let Some(object) = value.as_object_mut() {
        object.insert("entries".to_string(), serde_json::json!(slice));
        object.insert("page".to_string(), serde_json::json!(page));
        object.insert("pageSize".to_string(), serde_json::json!(page_size));
        object.insert("totalEntries".to_string(), serde_json::json!(total));
        object.insert("hasMore".to_string(), serde_json::json!(has_more));
        object.insert("folder".to_string(), serde_json::json!(folder_filter));
    }
    Ok(Json(value))
}

fn preview_mime(name: &str) -> Option<&'static str> {
    let ext = name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "txt" | "log" | "md" | "markdown" | "csv" | "tsv" | "json" | "xml" | "yaml"
        | "yml" | "toml" | "ini" | "cfg" | "conf" | "js" | "mjs" | "ts" | "py" | "rs"
        | "go" | "java" | "c" | "cpp" | "h" | "hpp" | "css" | "bas" | "sql" | "sh"
        | "bat" | "html" | "htm" => Some("text/plain; charset=utf-8"),
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "bmp" => Some("image/bmp"),
        _ => None,
    }
}

pub async fn archive_entry(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<ArchiveEntryQuery>,
) -> Result<Response, (StatusCode, Json<serde_json::Value>)> {
    let (_resolved, clean, data) = read_archive_source(
        &state,
        &user,
        query.bucket.as_deref(),
        &query.path,
        query.scope.as_ref(),
        query.user_id.as_deref(),
    )
    .await?;
    let found = archive_service::read_entry(&clean, &data, &query.entry)
        .map_err(archive_issue_response)?;
    if found.directory {
        return Err(err(StatusCode::BAD_REQUEST, "Archive entry is a folder"));
    }
    let filename = found
        .name
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or("download")
        .to_string();
    let download = query.download.unwrap_or(false);
    let preview = if download { None } else { preview_mime(&found.name) };
    let mut response = found.data.into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Some(mime) = preview {
        if let Ok(value) = HeaderValue::from_str(mime) {
            headers.insert(header::CONTENT_TYPE, value);
        }
        headers.insert(
            header::CONTENT_DISPOSITION,
            HeaderValue::from_str(&format!("inline; filename=\"{}\"", filename.replace('"', "")))
                .unwrap_or_else(|_| HeaderValue::from_static("inline")),
        );
    } else {
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/octet-stream"),
        );
        if let Ok(value) =
            HeaderValue::from_str(&botsecurity_core::content_disposition::attachment_disposition(&filename))
        {
            headers.insert(header::CONTENT_DISPOSITION, value);
        }
    }
    Ok(response)
}
