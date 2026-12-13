//! Compose capabilities for the Mail UI (#3485/#3468/#3469).
//!
//! The composer must not show a Tone control when the organisation switched AI
//! edits off, and must not offer tracking when the deployment has no usable
//! HTTPS origin. This read-only endpoint answers both before the user clicks.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;
use std::sync::Arc;

use crate::handlers::tracking::configured_origin;
use crate::models::{extract_user_from_session, AppState};

#[derive(Debug, Serialize)]
pub struct ComposeCapabilities {
    pub tone_edits: bool,
    pub ai_available: bool,
    pub tracking: bool,
    pub tracking_origin: Option<String>,
    pub notifications: bool,
}

pub struct CapabilityError(pub StatusCode, pub &'static str);

impl IntoResponse for CapabilityError {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}

pub async fn compose_capabilities(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<ComposeCapabilities>, CapabilityError> {
    extract_user_from_session(&headers)
        .map_err(|_| CapabilityError(StatusCode::UNAUTHORIZED, "Authentication required"))?;
    let tone_edits = (state.secrets_provider)("email-tone-edits")
        .map(|value| !value.trim().eq_ignore_ascii_case("false"))
        .unwrap_or(true);
    let ai_available = (state.secrets_provider)("email-tone-ai")
        .map(|value| !value.trim().eq_ignore_ascii_case("false"))
        .unwrap_or(true)
        && std::env::var("BOT_EMAIL_LLM_URL")
            .map(|url| !url.trim().is_empty())
            .unwrap_or(false);
    let mode = (state.secrets_provider)("email-tracking-mode")
        .unwrap_or_else(|_| "off".to_string());
    let master = (state.secrets_provider)("email-read-pixel")
        .map(|value| value.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let origin = configured_origin(&state);
    let tracking = master && mode.trim().eq_ignore_ascii_case("opt-in") && origin.is_some();
    Ok(Json(ComposeCapabilities {
        tone_edits,
        ai_available,
        tracking,
        tracking_origin: origin,
        notifications: tracking,
    }))
}
