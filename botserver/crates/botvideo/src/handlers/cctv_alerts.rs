use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use axum::Json;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use super::cctv::{cctv_scope, database_error};
use crate::routes::AppState;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Alert {
    pub id: Uuid,
    pub camera_id: Option<Uuid>,
    pub camera_name: String,
    pub alert_type: String,
    pub event_type: String,
    pub severity: String,
    pub timestamp: String,
    pub description: Option<String>,
    pub snapshot_url: Option<String>,
    pub acknowledged: bool,
}

#[derive(Debug, Serialize)]
pub struct AlertListResponse {
    pub alerts: Vec<Alert>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateAlertRequest {
    #[serde(default)]
    pub acknowledged: Option<bool>,
    #[serde(default)]
    pub status: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AlertUpdateResponse {
    pub alert: Alert,
}

#[derive(diesel::QueryableByName)]
struct AlertRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    camera_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    camera_name: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    event_type: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    severity: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    detected_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    description: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    snapshot_url: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    acknowledged: bool,
}

impl From<AlertRow> for Alert {
    fn from(row: AlertRow) -> Self {
        Self {
            id: row.id,
            camera_id: row.camera_id,
            camera_name: row.camera_name.unwrap_or_default(),
            alert_type: row.event_type.clone(),
            event_type: row.event_type,
            severity: row.severity,
            timestamp: row.detected_at.to_rfc3339(),
            description: row.description,
            snapshot_url: row.snapshot_url,
            acknowledged: row.acknowledged,
        }
    }
}

const ALERT_SELECT: &str = "SELECT e.id, e.camera_id, c.name AS camera_name, e.event_type, \
    e.severity, e.detected_at, e.description, e.snapshot_url, \
    (e.acknowledged_at IS NOT NULL) AS acknowledged \
    FROM monitoring_events e \
    LEFT JOIN monitoring_cameras c ON c.id = e.camera_id";

pub async fn list_alerts(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<AlertListResponse>, (StatusCode, String)> {
    let (bot_id, organization_id) = cctv_scope(&user);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| database_error(error, "botvideo::cctv::pool"))?;

    let sql = format!(
        "{ALERT_SELECT} WHERE e.bot_id = $1 AND e.organization_id = $2 \
         ORDER BY e.detected_at DESC LIMIT 100"
    );
    let rows: Vec<AlertRow> = diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .bind::<diesel::sql_types::Uuid, _>(organization_id)
        .load(&mut conn)
        .map_err(|error| database_error(error, "botvideo::cctv::alerts"))?;

    Ok(Json(AlertListResponse {
        alerts: rows.into_iter().map(Alert::from).collect(),
    }))
}

fn requested_state(req: &UpdateAlertRequest) -> Result<bool, (StatusCode, String)> {
    if let Some(acknowledged) = req.acknowledged {
        return Ok(acknowledged);
    }
    let status = req
        .status
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_ascii_lowercase();
    match status.as_str() {
        "acknowledged" | "ack" | "resolved" | "closed" | "reviewed" => Ok(true),
        "open" | "new" | "pending" | "unacknowledged" => Ok(false),
        _ => Err((
            StatusCode::BAD_REQUEST,
            "Alert status must be acknowledged or open".to_string(),
        )),
    }
}

pub async fn update_alert(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(alert_id): Path<Uuid>,
    Json(req): Json<UpdateAlertRequest>,
) -> Result<Json<AlertUpdateResponse>, (StatusCode, String)> {
    let acknowledged = requested_state(&req)?;
    let (bot_id, organization_id) = cctv_scope(&user);
    let mut conn = state
        .conn
        .get()
        .map_err(|error| database_error(error, "botvideo::cctv::pool"))?;

    let updated = diesel::sql_query(
        "WITH changed AS ( \
           UPDATE monitoring_events \
              SET acknowledged_at = CASE WHEN $3 THEN COALESCE(acknowledged_at, NOW()) ELSE NULL END \
            WHERE id = $1 AND bot_id = $2 AND organization_id = $4 \
            RETURNING id, camera_id, event_type, severity, detected_at, description, snapshot_url, acknowledged_at \
         ) \
         SELECT e.id, e.camera_id, c.name AS camera_name, e.event_type, e.severity, \
                e.detected_at, e.description, e.snapshot_url, \
                (e.acknowledged_at IS NOT NULL) AS acknowledged \
           FROM changed e \
           LEFT JOIN monitoring_cameras c ON c.id = e.camera_id",
    )
    .bind::<diesel::sql_types::Uuid, _>(alert_id)
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .bind::<diesel::sql_types::Bool, _>(acknowledged)
    .bind::<diesel::sql_types::Uuid, _>(organization_id)
    .get_result::<AlertRow>(&mut conn)
    .optional()
    .map_err(|error| database_error(error, "botvideo::cctv::alert_update"))?;

    match updated {
        Some(row) => Ok(Json(AlertUpdateResponse {
            alert: Alert::from(row),
        })),
        None => Err((StatusCode::NOT_FOUND, "Alert not found".to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::{requested_state, UpdateAlertRequest};

    #[test]
    fn alert_updates_accept_boolean_and_status_forms() {
        let boolean = UpdateAlertRequest {
            acknowledged: Some(false),
            status: None,
        };
        assert_eq!(requested_state(&boolean), Ok(false));
        let status = UpdateAlertRequest {
            acknowledged: None,
            status: Some("acknowledged".to_string()),
        };
        assert_eq!(requested_state(&status), Ok(true));
        let reopen = UpdateAlertRequest {
            acknowledged: None,
            status: Some("open".to_string()),
        };
        assert_eq!(requested_state(&reopen), Ok(false));
        let invalid = UpdateAlertRequest {
            acknowledged: None,
            status: Some("unknown".to_string()),
        };
        assert!(requested_state(&invalid).is_err());
    }
}
