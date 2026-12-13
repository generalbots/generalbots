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

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Camera {
    pub id: Uuid,
    pub name: String,
    pub stream_url: String,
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
struct CameraRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    rtsp_url: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    last_seen: DateTime<Utc>,
}

impl From<CameraRow> for Camera {
    fn from(row: CameraRow) -> Self {
        Self {
            id: row.id,
            name: row.name,
            stream_url: row.rtsp_url,
            status: row.status,
            last_seen: row.last_seen.to_rfc3339(),
        }
    }
}

/// Tenant scope of the caller: the bot the request is running for and the
/// organization it belongs to. Both fall back to the nil UUID for the
/// desktop-local identity, which keeps a single-user install consistent while
/// every hosted caller is still separated by the claims-provided ids.
fn cctv_scope(user: &AuthenticatedUser) -> (Uuid, Uuid) {
    (
        user.current_bot_id.unwrap_or_else(Uuid::nil),
        user.organization_id.unwrap_or_else(Uuid::nil),
    )
}

fn database_error(error: impl std::fmt::Display, context: &'static str) -> (StatusCode, String) {
    log::error!("{context}: {error}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Could not read the camera registry".to_string(),
    )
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
        "SELECT id, name, rtsp_url, status, COALESCE(last_seen_at, created_at) AS last_seen \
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
    if name.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Camera name is required".to_string()));
    }
    if stream_url.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Camera stream URL is required".to_string(),
        ));
    }

    let (bot_id, organization_id) = cctv_scope(&user);
    let id = Uuid::new_v4();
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
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.location)
    .execute(&mut conn)
    .map_err(|error| database_error(error, "botvideo::cctv::insert"))?;

    Ok(Json(CameraCreateResponse {
        camera: Camera {
            id,
            name: name.to_string(),
            stream_url: stream_url.to_string(),
            status: "offline".to_string(),
            last_seen: String::new(),
        },
    }))
}

#[derive(Debug, Serialize, Clone)]
pub struct Alert {
    pub id: Uuid,
    pub camera_name: String,
    pub alert_type: String,
    pub severity: String,
    pub timestamp: String,
    pub acknowledged: bool,
}

#[derive(Debug, Serialize)]
pub struct AlertListResponse {
    pub alerts: Vec<Alert>,
}

#[derive(diesel::QueryableByName)]
struct AlertRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    camera_name: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    event_type: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    severity: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    detected_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    acknowledged: bool,
}

pub async fn list_alerts(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<AlertListResponse>, (StatusCode, String)> {
    let (bot_id, organization_id) = cctv_scope(&user);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| database_error(error, "botvideo::cctv::pool"))?;

    let rows: Vec<AlertRow> = diesel::sql_query(
        "SELECT e.id, c.name AS camera_name, e.event_type, e.severity, e.detected_at, \
         (e.acknowledged_at IS NOT NULL) AS acknowledged \
         FROM monitoring_events e \
         LEFT JOIN monitoring_cameras c ON c.id = e.camera_id \
         WHERE e.bot_id = $1 AND e.organization_id = $2 \
         ORDER BY e.detected_at DESC LIMIT 100",
    )
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Uuid, _>(organization_id)
    .load(&mut conn)
    .map_err(|error| database_error(error, "botvideo::cctv::alerts"))?;

    Ok(Json(AlertListResponse {
        alerts: rows
            .into_iter()
            .map(|row| Alert {
                id: row.id,
                camera_name: row.camera_name.unwrap_or_default(),
                alert_type: row.event_type,
                severity: row.severity,
                timestamp: row.detected_at.to_rfc3339(),
                acknowledged: row.acknowledged,
            })
            .collect(),
    }))
}

#[derive(Debug, Serialize)]
pub struct AnalyticsSummary {
    pub cameras_online: u32,
    pub cameras_total: u32,
    pub detections_today: u32,
    pub storage_used: f64,
    pub uptime: f64,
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
    }))
}
