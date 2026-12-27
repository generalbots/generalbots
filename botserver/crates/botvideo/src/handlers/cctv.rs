use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::Json;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use chrono::{DateTime, Utc};
use diesel::RunQueryDsl;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::routes::AppState;

pub use crate::handlers::cctv_alerts::{list_alerts, update_alert, Alert, AlertListResponse};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Camera {
    pub id: Uuid,
    pub name: String,
    pub stream_url: String,
    pub location: Option<String>,
    pub status: String,
    pub last_seen: String,
}

#[derive(Debug, Deserialize)]
pub struct AddCameraRequest {
    pub name: String,
    pub stream_url: String,
    #[serde(default)]
    pub location: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CameraListResponse {
    pub cameras: Vec<Camera>,
}

#[derive(Debug, Serialize)]
pub struct CameraCreateResponse {
    pub camera: Camera,
}

#[derive(diesel::QueryableByName)]
pub(super) struct CameraRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub(super) id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(super) name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(super) rtsp_url: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub(super) location: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub(super) status: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub(super) last_seen: DateTime<Utc>,
}

impl From<CameraRow> for Camera {
    fn from(row: CameraRow) -> Self {
        Self {
            id: row.id,
            name: row.name,
            stream_url: row.rtsp_url,
            location: row.location,
            status: row.status,
            last_seen: row.last_seen.to_rfc3339(),
        }
    }
}

/// Tenant scope of the caller: the bot the request is running for and the
/// organization it belongs to. Both fall back to the nil UUID for the
/// desktop-local identity, which keeps a single-user install consistent while
/// every hosted caller is still separated by the claims-provided ids.
pub(super) fn cctv_scope(user: &AuthenticatedUser) -> (Uuid, Uuid) {
    (
        user.current_bot_id.unwrap_or_else(Uuid::nil),
        user.organization_id.unwrap_or_else(Uuid::nil),
    )
}

pub(super) fn database_error(
    error: impl std::fmt::Display,
    context: &'static str,
) -> (StatusCode, String) {
    log::error!("{context}: {error}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Could not read the camera registry".to_string(),
    )
}

fn is_rtsp_url(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let rest = if let Some(rest) = lower.strip_prefix("rtsps://") {
        rest
    } else if let Some(rest) = lower.strip_prefix("rtsp://") {
        rest
    } else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    !host.is_empty() && !host.starts_with(':') && !value.chars().any(char::is_whitespace)
}

pub async fn list_cameras(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<CameraListResponse>, (StatusCode, String)> {
    let (bot_id, organization_id) = cctv_scope(&user);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| database_error(error, "botvideo::cctv::pool"))?;

    let rows: Vec<CameraRow> = diesel::sql_query(
        "SELECT id, name, rtsp_url, location, status, \
                COALESCE(last_seen_at, last_frame_at, created_at) AS last_seen \
         FROM monitoring_cameras \
         WHERE bot_id = $1 AND organization_id = $2 \
         ORDER BY created_at ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Uuid, _>(organization_id)
    .load(&mut conn)
    .map_err(|error| database_error(error, "botvideo::cctv::list"))?;

    Ok(Json(CameraListResponse {
        cameras: rows.into_iter().map(Camera::from).collect(),
    }))
}

pub async fn add_camera(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<AddCameraRequest>,
) -> Result<Json<CameraCreateResponse>, (StatusCode, String)> {
    let name = req.name.trim();
    let stream_url = req.stream_url.trim();
    let location = req
        .location
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if name.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Camera name is required".to_string()));
    }
    if name.chars().count() > 200 {
        return Err((
            StatusCode::BAD_REQUEST,
            "Camera name must be 200 characters or fewer".to_string(),
        ));
    }
    if stream_url.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Camera stream URL is required".to_string(),
        ));
    }
    if !is_rtsp_url(stream_url) {
        return Err((
            StatusCode::BAD_REQUEST,
            "Camera stream URL must use rtsp:// or rtsps://".to_string(),
        ));
    }
    if location.is_some_and(|value| value.chars().count() > 200) {
        return Err((
            StatusCode::BAD_REQUEST,
            "Camera location must be 200 characters or fewer".to_string(),
        ));
    }

    let (bot_id, organization_id) = cctv_scope(&user);
    let id = Uuid::new_v4();
    let created_at = Utc::now();
    let mut conn = state
        .conn
        .get()
        .map_err(|error| database_error(error, "botvideo::cctv::pool"))?;

    diesel::sql_query(
        "INSERT INTO monitoring_cameras \
         (id, bot_id, organization_id, name, rtsp_url, location, enabled, status, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, true, 'offline', NOW(), NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Uuid, _>(organization_id)
    .bind::<diesel::sql_types::Text, _>(name)
    .bind::<diesel::sql_types::Text, _>(stream_url)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(location)
    .execute(&mut conn)
    .map_err(|error| database_error(error, "botvideo::cctv::insert"))?;

    Ok(Json(CameraCreateResponse {
        camera: Camera {
            id,
            name: name.to_string(),
            stream_url: stream_url.to_string(),
            location: location.map(str::to_string),
            status: "offline".to_string(),
            last_seen: created_at.to_rfc3339(),
        },
    }))
}

#[derive(Debug, Serialize)]
pub struct AnalyticsSummary {
    pub cameras_online: u32,
    pub cameras_total: u32,
    pub detections_today: u32,
    pub storage_used: f64,
    pub uptime: f64,
    pub unacknowledged_alerts: u32,
    pub recordings_total: u32,
}

#[derive(diesel::QueryableByName)]
struct CountsRow {
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    total_count: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    online_count: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    detection_count: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    storage_bytes: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    unacknowledged_count: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    recordings_count: i64,
}

pub async fn get_analytics_summary(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<AnalyticsSummary>, (StatusCode, String)> {
    let (bot_id, organization_id) = cctv_scope(&user);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| database_error(error, "botvideo::cctv::pool"))?;

    let counts: CountsRow = diesel::sql_query(
        "SELECT \
           (SELECT COUNT(*) FROM monitoring_cameras WHERE bot_id = $1 AND organization_id = $2) AS total_count, \
           (SELECT COUNT(*) FROM monitoring_cameras WHERE bot_id = $1 AND organization_id = $2 AND status = 'online') AS online_count, \
           (SELECT COUNT(*) FROM monitoring_events WHERE bot_id = $1 AND organization_id = $2 AND detected_at >= date_trunc('day', NOW())) AS detection_count, \
           (SELECT COUNT(*) FROM monitoring_events WHERE bot_id = $1 AND organization_id = $2 AND acknowledged_at IS NULL) AS unacknowledged_count, \
           (SELECT COUNT(*) FROM monitoring_snapshots s \
              JOIN monitoring_cameras c ON c.id = s.camera_id \
              WHERE c.bot_id = $1 AND c.organization_id = $2) AS recordings_count, \
           (SELECT CAST(COALESCE(SUM(s.file_size), 0) AS BIGINT) FROM monitoring_snapshots s \
              JOIN monitoring_cameras c ON c.id = s.camera_id \
              WHERE c.bot_id = $1 AND c.organization_id = $2) AS storage_bytes",
    )
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Uuid, _>(organization_id)
    .get_result(&mut conn)
    .map_err(|error| database_error(error, "botvideo::cctv::analytics"))?;

    let uptime = if counts.total_count > 0 {
        counts.online_count as f64 / counts.total_count as f64 * 100.0
    } else {
        0.0
    };

    Ok(Json(AnalyticsSummary {
        cameras_online: u32::try_from(counts.online_count).unwrap_or(0),
        cameras_total: u32::try_from(counts.total_count).unwrap_or(0),
        detections_today: u32::try_from(counts.detection_count).unwrap_or(0),
        storage_used: counts.storage_bytes as f64 / 1_000_000_000.0,
        uptime: (uptime * 10.0).round() / 10.0,
        unacknowledged_alerts: u32::try_from(counts.unacknowledged_count).unwrap_or(0),
        recordings_total: u32::try_from(counts.recordings_count).unwrap_or(0),
    }))
}

#[cfg(test)]
mod tests {
    use super::is_rtsp_url;

    #[test]
    fn camera_urls_require_an_rtsp_scheme_and_host() {
        assert!(is_rtsp_url("rtsp://camera.invalid/lobby"));
        assert!(is_rtsp_url("rtsps://user:pass@camera.invalid:322/stream"));
        assert!(!is_rtsp_url("http://camera.invalid/lobby"));
        assert!(!is_rtsp_url("rtsp:///no-host"));
        assert!(!is_rtsp_url("rtsp://"));
        assert!(!is_rtsp_url("rtsp://camera.invalid/has space"));
    }
}
