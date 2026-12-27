//! Media player backend: drive streaming plus persisted playlists.
//!
//! Streaming routes read media bytes from the bot's OtterIO drive bucket
//! (`{bot_id}.gbai/{bot_id}.gbdrive/...`) through `AppState.drive`. Playlist
//! routes persist playlists/items and playback analytics in Postgres via
//! `AppState.conn`.

use async_trait::async_trait;
use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use botcore::shared::state::AppState;

pub mod fixtures;
pub mod playlists;

/// Byte-level access to drive storage used by the streaming handlers.
#[async_trait]
pub trait DriveStore: Send + Sync {
    async fn get_object_bytes(&self, bucket: &str, key: &str) -> Result<Vec<u8>, String>;
}

/// Reads an object from the app's drive repository. Returns `None` when no
/// drive backend is configured (suite without drive) so handlers can answer
/// 503 instead of panicking.
async fn drive_bytes(state: &Arc<AppState>, bucket: &str, key: &str) -> Option<Vec<u8>> {
    let drive = state.drive.as_ref()?;
    drive.get_object(bucket, key).await.ok()
}

/// Drive location for the bot named in the request path.
///
/// An org-hosted bot lives in `{slug}.gborg` with the bot directory as a key
/// prefix, so `{bot}.gbai` + `{bot}.gbdrive/{path}` reads an empty bucket.
fn bot_location(
    state: &Arc<AppState>,
    bot_name: &str,
) -> botbasic_core::utils::BotDriveLocation {
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(e) => {
            log::error!("player: DB unavailable resolving drive location: {e}");
            return botbasic_core::utils::resolve_bot_drive_location(bot_name, None, None);
        }
    };
    botbasic_core::utils::bot_drive_location_for_name(&mut conn, bot_name)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaInfo {
    pub path: String,
    pub filename: String,
    pub mime_type: String,
    pub size: u64,
    pub duration: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub format: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThumbnailInfo {
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub format: String,
}

#[derive(Debug, Deserialize)]
pub struct StreamQuery {
    pub quality: Option<String>,
    pub start: Option<f64>,
    pub end: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct ThumbnailQuery {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub time: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct PlayerError {
    pub error: String,
    pub code: String,
    #[serde(skip)]
    pub status: StatusCode,
}

impl PlayerError {
    fn new(status: StatusCode, error: impl Into<String>, code: impl Into<String>) -> Self {
        Self {
            status,
            error: error.into(),
            code: code.into(),
        }
    }
}

impl IntoResponse for PlayerError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(serde_json::json!({"error": self.error, "code": self.code})),
        )
            .into_response()
    }
}

fn get_mime_type(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "flac" => "audio/flac",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "txt" | "md" => "text/plain; charset=utf-8",
        "csv" => "text/csv",
        "json" => "application/json",
        "html" | "htm" => "text/html; charset=utf-8",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "doc" => "application/msword",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "ppt" => "application/vnd.ms-powerpoint",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        _ => "application/octet-stream",
    }
}

fn get_format(path: &str) -> String {
    path.rsplit('.')
        .next()
        .unwrap_or("unknown")
        .to_uppercase()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RangeRequest {
    None,
    Partial { start: usize, end: usize },
    Unsatisfiable,
}

/// Parses one `Range: bytes=...` request. Multi-range and non-bytes headers are
/// ignored (full 200 response); malformed single ranges answer 416.
pub(crate) fn parse_range(header_value: Option<&str>, len: usize) -> RangeRequest {
    let Some(raw) = header_value else {
        return RangeRequest::None;
    };
    let Some(spec) = raw.trim().strip_prefix("bytes=") else {
        return RangeRequest::None;
    };
    let spec = spec.trim();
    if spec.is_empty() || spec.contains(',') {
        return RangeRequest::None;
    }
    let Some((start_raw, end_raw)) = spec.split_once('-') else {
        return RangeRequest::Unsatisfiable;
    };
    if len == 0 {
        return RangeRequest::Unsatisfiable;
    }
    if start_raw.is_empty() {
        let Ok(suffix) = end_raw.trim().parse::<usize>() else {
            return RangeRequest::Unsatisfiable;
        };
        if suffix == 0 {
            return RangeRequest::Unsatisfiable;
        }
        let start = len.saturating_sub(suffix);
        return RangeRequest::Partial { start, end: len - 1 };
    }
    let Ok(start) = start_raw.trim().parse::<usize>() else {
        return RangeRequest::Unsatisfiable;
    };
    if start >= len {
        return RangeRequest::Unsatisfiable;
    }
    let end = if end_raw.trim().is_empty() {
        len - 1
    } else {
        match end_raw.trim().parse::<usize>() {
            Ok(end) => end.min(len - 1),
            Err(_) => return RangeRequest::Unsatisfiable,
        }
    };
    if end < start {
        return RangeRequest::Unsatisfiable;
    }
    RangeRequest::Partial { start, end }
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

async fn get_file_info(
    State(state): State<Arc<AppState>>,
    Path((bot_id, path)): Path<(String, String)>,
) -> Result<Json<MediaInfo>, PlayerError> {
    let filename = path.rsplit('/').next().unwrap_or(&path).to_string();
    let mime_type = get_mime_type(&path).to_string();
    let format = get_format(&path);

    // Fetch the object so `size` reflects the real file. Missing files
    // surface an honest error instead of a fake zero-byte entry.
    let loc = bot_location(&state, &bot_id);
    let full_path = loc.key_for(&path);
    let bytes = drive_bytes(&state, &loc.bucket, &full_path)
        .await
        .ok_or_else(|| {
            PlayerError::new(
                StatusCode::NOT_FOUND,
                "Failed to get file",
                "FILE_NOT_FOUND",
            )
        })?;

    let info = MediaInfo {
        path: format!("{bot_id}/{path}"),
        filename,
        mime_type,
        size: bytes.len() as u64,
        duration: None,
        width: None,
        height: None,
        format,
    };

    Ok(Json(info))
}

async fn stream_file(
    State(state): State<Arc<AppState>>,
    Path((bot_id, path)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response<Body>, PlayerError> {
    let mime_type = get_mime_type(&path);
    let loc = bot_location(&state, &bot_id);
    let full_path = loc.key_for(&path);

    let bytes = drive_bytes(&state, &loc.bucket, &full_path)
        .await
        .ok_or_else(|| {
            PlayerError::new(
                StatusCode::NOT_FOUND,
                "Failed to get file",
                "FILE_NOT_FOUND",
            )
        })?;

    let range_header = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok());
    let (status, body_bytes, content_range) = match parse_range(range_header, bytes.len()) {
        RangeRequest::Partial { start, end } => (
            StatusCode::PARTIAL_CONTENT,
            bytes[start..=end].to_vec(),
            Some(format!("bytes {start}-{end}/{}", bytes.len())),
        ),
        RangeRequest::Unsatisfiable => {
            return Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_TYPE, mime_type)
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CONTENT_RANGE, format!("bytes */{}", bytes.len()))
                .body(Body::empty())
                .map_err(response_error);
        }
        RangeRequest::None => (StatusCode::OK, bytes, None),
    };

    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime_type)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, body_bytes.len().to_string());
    if let Some(content_range) = content_range {
        builder = builder.header(header::CONTENT_RANGE, content_range);
    }
    builder.body(Body::from(body_bytes)).map_err(response_error)
}

fn response_error(error: axum::http::Error) -> PlayerError {
    PlayerError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        botsecurity_core::error_sanitizer::log_and_sanitize(
            &error,
            "botplayer::lib",
            None,
        )
        .message,
        "RESPONSE_ERROR",
    )
}

async fn get_thumbnail(
    Path((_, path)): Path<(String, String)>,
    Query(query): Query<ThumbnailQuery>,
) -> Result<Response<Body>, PlayerError> {
    let width = query.width.unwrap_or(320);
    let height = query.height.unwrap_or(180);

    let filename = escape_xml(path.rsplit('/').next().unwrap_or(&path));
    let placeholder = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">
<rect width="100%" height="100%" fill="#374151"/>
<text x="50%" y="50%" text-anchor="middle" dy="0.3em" fill="#9CA3AF" font-family="sans-serif" font-size="14">
{filename}
</text>
</svg>"##
    );

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/svg+xml")
        .header(header::CACHE_CONTROL, "public, max-age=3600")
        .body(Body::from(placeholder))
        .map_err(response_error)
}

async fn get_supported_formats(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Json<serde_json::Value> {
    fixtures::ensure_for_request(&state, &headers).await;
    Json(serde_json::json!({
        "video": ["mp4", "webm", "ogv", "mov", "m4v"],
        "audio": ["mp3", "wav", "ogg", "oga", "m4a", "aac", "flac", "opus"],
        "document": ["pdf", "txt", "md", "csv", "json", "html", "htm"],
        "image": ["png", "jpg", "jpeg", "gif", "svg", "webp", "avif", "bmp"],
        "presentation": ["pptx", "odp"]
    }))
}

/// Builds the full player router (streaming + playlists) with `AppState`.
pub fn configure_player_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/player/formats", get(get_supported_formats))
        .route("/api/player/fixtures/seed", post(fixtures::seed_fixture))
        .route("/api/player/:bot_id/info/*path", get(get_file_info))
        .route("/api/player/:bot_id/stream/*path", get(stream_file))
        .route("/api/player/:bot_id/thumbnail/*path", get(get_thumbnail))
        .route(
            "/api/player/playlists",
            get(playlists::list_playlists).post(playlists::create_playlist),
        )
        .route(
            "/api/player/playlists/:id",
            get(playlists::get_playlist)
                .patch(playlists::update_playlist)
                .delete(playlists::delete_playlist),
        )
        .route(
            "/api/player/playlists/:id/items",
            post(playlists::add_item),
        )
        .route(
            "/api/player/playlists/:id/items/:item_id",
            delete(playlists::remove_item),
        )
        .route(
            "/api/player/playlists/:id/reorder",
            put(playlists::reorder_items),
        )
        .route(
            "/api/player/playlists/:id/analytics",
            get(playlists::playlist_analytics),
        )
        .route("/api/player/playbacks", post(playlists::record_playback))
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod media_tests;
