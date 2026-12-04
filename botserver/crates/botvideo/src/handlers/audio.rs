use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use std::sync::Arc;

use botsecurity_auth::auth_api::types::AuthenticatedUser;
use uuid::Uuid;

use crate::engine::{child_rejection, require_project, scope_for, VideoEngine};
use crate::requests::*;
use crate::routes::AppState;
use crate::safe_error::SafeErrorResponse;

fn internal_error() -> (StatusCode, axum::Json<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        axum::Json(serde_json::json!(SafeErrorResponse::internal_error())),
    )
}

pub async fn get_audio_tracks(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    if let Err(rejection) = require_project(&engine, &scope, project_id).await {
        return rejection;
    }

    match engine.get_audio_tracks(project_id).await {
        Ok(tracks) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({ "audio_tracks": tracks })),
        ),
        Err(e) => {
            log::error!("Failed to get audio tracks: {e}");
            internal_error()
        }
    }
}

pub async fn add_audio_track(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    axum::Json(req): axum::Json<AddAudioRequest>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    if let Err(rejection) = require_project(&engine, &scope, project_id).await {
        return rejection;
    }

    match engine.add_audio_track(project_id, req).await {
        Ok(track) => (
            StatusCode::CREATED,
            axum::Json(serde_json::json!({ "audio_track": track })),
        ),
        Err(e) => {
            log::error!("Failed to add audio track: {e}");
            internal_error()
        }
    }
}

pub async fn delete_audio_track(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(track_id): Path<Uuid>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    if let Err(error) = engine.owned_project_of_audio_track(&scope, track_id).await {
        return child_rejection(error, "Audio track");
    }

    match engine.delete_audio_track(track_id).await {
        Ok(()) => (StatusCode::NO_CONTENT, axum::Json(serde_json::json!({}))),
        Err(e) => {
            log::error!("Failed to delete audio track: {e}");
            internal_error()
        }
    }
}

pub async fn tts_handler(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    axum::Json(req): axum::Json<TTSRequest>,
) -> impl IntoResponse {
    let scope = match scope_for(&user) {
        Ok(scope) => scope,
        Err(rejection) => return rejection,
    };
    let engine = VideoEngine::new(state.conn.clone());
    // Authorization precedes synthesis: a foreign project must not consume a
    // TTS call or a file in the audio directory.
    if let Err(rejection) = require_project(&engine, &scope, project_id).await {
        return rejection;
    }

    let output_dir =
        std::env::var("VIDEO_AUDIO_DIR").unwrap_or_else(|_| "./audio/video".to_string());

    if let Err(e) = std::fs::create_dir_all(&output_dir) {
        log::error!("Failed to create audio directory: {e}");
        return internal_error();
    }

    let voice = req.voice.as_deref().unwrap_or("alloy");
    let speed = req.speed.unwrap_or(1.0);
    let language = req.language.as_deref().unwrap_or("en");

    match engine
        .text_to_speech(&req.text, voice, speed, language, &output_dir)
        .await
    {
        Ok(tts_response) => match engine
            .add_audio_track(
                project_id,
                AddAudioRequest {
                    name: Some("Narration".to_string()),
                    source_url: tts_response.audio_url.clone(),
                    track_type: Some("narration".to_string()),
                    start_ms: None,
                    duration_ms: Some(tts_response.duration_ms),
                    volume: Some(1.0),
                },
            )
            .await
        {
            Ok(track) => (
                StatusCode::OK,
                axum::Json(serde_json::json!({
                    "audio_url": tts_response.audio_url,
                    "duration_ms": tts_response.duration_ms,
                    "audio_track": track,
                })),
            ),
            Err(e) => {
                log::error!("Failed to add audio track: {e}");
                internal_error()
            }
        },
        Err(e) => {
            log::error!("TTS failed: {e}");
            internal_error()
        }
    }
}
