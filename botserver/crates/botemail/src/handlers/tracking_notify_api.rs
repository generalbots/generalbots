//! Sender preferences for "possible open" notifications (#3469).
//!
//! The per-message choice lives on the tracking row; this endpoint stores the
//! cross-message mute and quiet hours, so the sender can stop notifications
//! without revoking tracking.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use std::sync::Arc;

use crate::models::{extract_user_from_session, AppState};
use crate::tracking_notify::{load_prefs, save_prefs, NotificationPrefs};

pub struct PrefError(pub StatusCode, pub &'static str);

impl IntoResponse for PrefError {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}

pub async fn get_notification_prefs(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<NotificationPrefs>, PrefError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| PrefError(StatusCode::UNAUTHORIZED, "Authentication required"))?;
    let pool = state.pool.clone();
    let prefs = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| format!("DB connection error: {error}"))?;
        Ok::<_, String>(load_prefs(&mut conn, user_id))
    })
    .await
    .map_err(|error| {
        log::warn!("Notification preference task failed: {error}");
        PrefError(StatusCode::INTERNAL_SERVER_ERROR, "Preferences unavailable")
    })?
    .map_err(|error| {
        log::warn!("Notification preference query failed: {error}");
        PrefError(StatusCode::INTERNAL_SERVER_ERROR, "Preferences unavailable")
    })?;
    Ok(Json(prefs))
}

#[derive(Debug, Deserialize)]
pub struct PrefRequest {
    #[serde(default)]
    pub muted_until: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default)]
    pub quiet_start: Option<u32>,
    #[serde(default)]
    pub quiet_end: Option<u32>,
    #[serde(default)]
    pub quiet_offset_minutes: Option<i32>,
}

pub async fn save_notification_prefs(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(request): Json<PrefRequest>,
) -> Result<Json<NotificationPrefs>, PrefError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| PrefError(StatusCode::UNAUTHORIZED, "Authentication required"))?;
    let pool = state.pool.clone();
    let prefs = tokio::task::spawn_blocking(move || -> Result<NotificationPrefs, String> {
        let mut conn = pool
            .get()
            .map_err(|error| format!("DB connection error: {error}"))?;
        let mut prefs = load_prefs(&mut conn, user_id);
        if let Some(until) = request.muted_until {
            prefs.muted_until = Some(until);
        }
        if let Some(start) = request.quiet_start {
            prefs.quiet_start = Some(start.min(23));
        }
        if let Some(end) = request.quiet_end {
            prefs.quiet_end = Some(end.min(23));
        }
        if let Some(offset) = request.quiet_offset_minutes {
            prefs.quiet_offset_minutes = offset.clamp(-720, 840);
        }
        save_prefs(&mut conn, user_id, &prefs)
            .map_err(|error| format!("preference write failed: {error}"))?;
        Ok(prefs)
    })
    .await
    .map_err(|error| {
        log::warn!("Notification preference save task failed: {error}");
        PrefError(StatusCode::INTERNAL_SERVER_ERROR, "Preferences not saved")
    })?
    .map_err(|error| {
        log::warn!("Notification preference save failed: {error}");
        PrefError(StatusCode::INTERNAL_SERVER_ERROR, "Preferences not saved")
    })?;
    botlog::safe_info!("Mail notification preferences saved");
    Ok(Json(prefs))
}
