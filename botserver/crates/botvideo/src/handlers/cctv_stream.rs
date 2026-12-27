use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use axum::Json;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::Serialize;
use std::sync::Arc;
use uuid::Uuid;

use super::cctv::{cctv_scope, database_error, CameraRow};
use crate::routes::AppState;

const FRESH_FRAME_SECONDS: i64 = 90;

#[derive(Debug, Serialize)]
pub struct CameraStreamResponse {
    pub camera_id: Uuid,
    pub name: String,
    pub state: String,
    pub live: bool,
    pub playable_url: Option<String>,
    pub reason_code: Option<String>,
    pub last_seen: String,
}

fn browser_playable(stream_url: &str) -> Option<String> {
    let lower = stream_url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return None;
    }
    let scheme_end = stream_url.find("://").map(|index| index + 3)?;
    let rest = &stream_url[scheme_end..];
    let authority_end = rest.find('/').unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.contains('@') {
        return None;
    }
    Some(stream_url.to_string())
}

pub async fn get_camera_stream(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(camera_id): Path<Uuid>,
) -> Result<Json<CameraStreamResponse>, (StatusCode, String)> {
    let (bot_id, organization_id) = cctv_scope(&user);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| database_error(error, "botvideo::cctv::pool"))?;

    let row = diesel::sql_query(
        "SELECT id, name, rtsp_url, location, status, \
                COALESCE(last_seen_at, last_frame_at, created_at) AS last_seen \
         FROM monitoring_cameras \
         WHERE id = $1 AND bot_id = $2 AND organization_id = $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(camera_id)
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Uuid, _>(organization_id)
    .get_result::<CameraRow>(&mut conn)
    .optional()
    .map_err(|error| database_error(error, "botvideo::cctv::stream"))?;

    let row = match row {
        Some(row) => row,
        None => return Err((StatusCode::NOT_FOUND, "Camera not found".to_string())),
    };

    let status = row.status.to_ascii_lowercase();
    let age = (Utc::now() - row.last_seen).num_seconds();
    let fresh = age < FRESH_FRAME_SECONDS;
    let live = status != "offline" && fresh;
    let state_name = if live {
        "live"
    } else if status == "online" {
        "stale"
    } else {
        "offline"
    };
    let playable_url = if live {
        browser_playable(&row.rtsp_url)
    } else {
        None
    };
    let reason_code = if live {
        None
    } else if state_name == "stale" {
        Some("stale".to_string())
    } else {
        Some("offline".to_string())
    };

    Ok(Json(CameraStreamResponse {
        camera_id: row.id,
        name: row.name,
        state: state_name.to_string(),
        live,
        playable_url,
        reason_code,
        last_seen: row.last_seen.to_rfc3339(),
    }))
}

#[derive(Debug, Serialize)]
pub struct RecordingItem {
    pub id: Uuid,
    pub camera_id: Option<Uuid>,
    pub camera_name: String,
    pub title: String,
    pub event_type: Option<String>,
    pub severity: Option<String>,
    pub captured_at: String,
    pub thumbnail_path: Option<String>,
    pub file_size: Option<i64>,
    pub playable: bool,
}

#[derive(Debug, Serialize)]
pub struct ClipItem {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub format: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub gbdrive_path: Option<String>,
    pub available: bool,
    pub download_url: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RecordingListResponse {
    pub recordings: Vec<RecordingItem>,
    pub clips: Vec<ClipItem>,
}

#[derive(diesel::QueryableByName)]
struct RecordingRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    camera_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    camera_name: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    event_type: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    severity: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    captured_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    thumbnail_path: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::BigInt>)]
    file_size: Option<i64>,
}

#[derive(diesel::QueryableByName)]
struct ClipRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    project_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    format: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    completed_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    gbdrive_path: Option<String>,
}

fn export_is_available(export_id: Uuid, format: &str) -> bool {
    let path = format!(
        "{}/{}.{}",
        crate::render::export_output_dir(),
        export_id,
        format
    );
    std::path::Path::new(&path).is_file()
}

pub async fn list_recordings(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<RecordingListResponse>, (StatusCode, String)> {
    let (bot_id, organization_id) = cctv_scope(&user);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| database_error(error, "botvideo::cctv::pool"))?;

    let recordings: Vec<RecordingRow> = diesel::sql_query(
        "SELECT s.id, s.camera_id, c.name AS camera_name, e.event_type, e.severity, \
                s.captured_at, s.thumbnail_path, s.file_size \
           FROM monitoring_snapshots s \
           JOIN monitoring_cameras c ON c.id = s.camera_id \
           LEFT JOIN monitoring_events e ON e.id = s.event_id \
          WHERE c.bot_id = $1 AND c.organization_id = $2 \
          ORDER BY s.captured_at DESC LIMIT 100",
    )
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Uuid, _>(organization_id)
    .load(&mut conn)
    .map_err(|error| database_error(error, "botvideo::cctv::recordings"))?;

    let clip_rows: Vec<ClipRow> = match crate::engine::ProjectScope::from_user(&user) {
        Some(scope) => diesel::sql_query(
            "SELECT x.id, x.project_id, p.name, x.format, x.status, x.created_at, \
                    x.completed_at, x.gbdrive_path \
               FROM video_exports x \
               JOIN video_projects p ON p.id = x.project_id \
              WHERE p.organization_id = $1 AND p.created_by = $2 \
              ORDER BY x.created_at DESC LIMIT 50",
        )
        .bind::<diesel::sql_types::Uuid, _>(scope.organization_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.user_id)
        .load(&mut conn)
        .map_err(|error| database_error(error, "botvideo::cctv::clips"))?,
        None => Vec::new(),
    };

    Ok(Json(RecordingListResponse {
        recordings: recordings
            .into_iter()
            .map(|row| RecordingItem {
                id: row.id,
                camera_id: row.camera_id,
                camera_name: row.camera_name.unwrap_or_default(),
                title: row
                    .event_type
                    .clone()
                    .unwrap_or_else(|| "recording".to_string()),
                event_type: row.event_type,
                severity: row.severity,
                captured_at: row.captured_at.to_rfc3339(),
                thumbnail_path: row.thumbnail_path,
                file_size: row.file_size,
                playable: false,
            })
            .collect(),
        clips: clip_rows
            .into_iter()
            .map(|row| {
                let available = row.status == "completed"
                    && export_is_available(row.id, &row.format);
                ClipItem {
                    id: row.id,
                    project_id: row.project_id,
                    name: row.name,
                    format: row.format,
                    status: row.status,
                    created_at: row.created_at,
                    completed_at: row.completed_at,
                    gbdrive_path: row.gbdrive_path,
                    available,
                    download_url: available
                        .then(|| format!("/api/video/exports/{}/download", row.id)),
                }
            })
            .collect(),
    }))
}

#[cfg(test)]
mod tests {
    use super::browser_playable;

    #[test]
    fn only_credential_free_http_streams_are_browser_playable() {
        assert_eq!(
            browser_playable("https://camera.invalid/live.m3u8"),
            Some("https://camera.invalid/live.m3u8".to_string())
        );
        assert_eq!(browser_playable("rtsp://camera.invalid/lobby"), None);
        assert_eq!(browser_playable("https://user:pass@camera.invalid/live"), None);
    }
}
