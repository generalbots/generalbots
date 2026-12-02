//! HTTP surface for the recording artefact (#3049).
//!
//! The control routes (start/stop/pause/resume) live in `recording_routes.rs`;
//! this module owns the bytes: list, read, upload, stream and delete. The
//! transcript routes live in `recording_transcript_routes.rs`.
//!
//! Storage is OtterIO drive at `meet/recordings/{recording_id}.webm`. #3049:
//! before this module the room client never captured audio, `Stop` marked the
//! row `ready` with a URL that pointed at an object nobody had written, and the
//! only transcription was a simulated log loop. The room now uploads the audio
//! it captured, `Stop` leaves the row `processing` until that upload lands, and
//! transcription is a real BotModels call over the stored file.

use axum::{
    body::Bytes,
    extract::{Extension, Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::Response,
    Json,
};
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;

use crate::recording_routes::{
    not_found, recording_error, require_host, require_recording_in_room, require_room_member,
    require_room_scope, service_for, server_error, verified_user_id, RouteError,
};
use crate::webinar_types::{RecordingStatus, WebinarRecording};

/// Largest body the upload route accepts. Four hours of Opus audio stays far
/// below it; the cap only stops an unbounded body from being buffered.
pub const MAX_RECORDING_BYTES: usize = 256 * 1024 * 1024;

/// Drive key of a recording's audio, shared by upload, stream and transcription.
pub(crate) fn recording_key(recording_id: Uuid) -> String {
    format!("meet/recordings/{recording_id}.webm")
}

pub(crate) fn bad_request(message: &str) -> RouteError {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({ "error": message })),
    )
}

pub(crate) fn conflict(message: &str) -> RouteError {
    (
        StatusCode::CONFLICT,
        Json(serde_json::json!({ "error": message })),
    )
}

pub(crate) fn unavailable(message: &str) -> RouteError {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({ "error": message })),
    )
}

/// A meeting URL may carry the human meeting code, while `meeting_rooms.id` is
/// the UUIDv5 of that code (`handle_meet_join_htmx::room_id_for`). Accepting
/// both keeps the room page and the API on the same row (#3049).
pub(crate) fn resolve_room_id(room_key: &str) -> Result<Uuid, RouteError> {
    match Uuid::parse_str(room_key) {
        Ok(id) => Ok(id),
        Err(_) => {
            let code = room_key.trim();
            if code.is_empty() {
                return Err(bad_request("Missing meeting id"));
            }
            Ok(Uuid::new_v5(&Uuid::NAMESPACE_OID, code.as_bytes()))
        }
    }
}

/// `GET /api/meet/rooms/:id/recordings`
pub async fn list_recordings(
    State(state): State<Arc<AppState>>,
    Path(room_key): Path<String>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<Vec<WebinarRecording>>, RouteError> {
    let room_id = resolve_room_id(&room_key)?;
    require_room_member(&state, &headers, &user, room_id).await?;
    service_for(&state)
        .list_recordings(room_id)
        .await
        .map(Json)
        .map_err(recording_error)
}

/// `GET /api/meet/rooms/:id/recordings/:recording_id`
pub async fn get_recording(
    State(state): State<Arc<AppState>>,
    Path((room_key, recording_id)): Path<(String, Uuid)>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<WebinarRecording>, RouteError> {
    let room_id = resolve_room_id(&room_key)?;
    require_room_member(&state, &headers, &user, room_id).await?;
    require_recording_in_room(&state, room_id, recording_id).await?;
    service_for(&state)
        .get_recording(recording_id)
        .await
        .map(Json)
        .map_err(recording_error)
}

/// `DELETE /api/meet/rooms/:id/recordings/:recording_id`
pub async fn delete_recording(
    State(state): State<Arc<AppState>>,
    Path((room_key, recording_id)): Path<(String, Uuid)>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, RouteError> {
    let room_id = resolve_room_id(&room_key)?;
    let caller = verified_user_id(&user)?;
    require_room_scope(&state, &headers, &user, room_id).await?;
    require_recording_in_room(&state, room_id, recording_id).await?;
    require_host(&state, room_id, caller).await?;

    if let Some(drive) = state.drive.as_ref() {
        let bucket = state.bucket_name.clone();
        let key = recording_key(recording_id);
        if let Err(e) = drive.delete_object(&bucket, &key).await {
            log::warn!("Meet: could not delete recording {recording_id} from drive: {e}");
        }
    }

    service_for(&state)
        .delete_recording(recording_id)
        .await
        .map_err(recording_error)?;
    Ok(Json(
        serde_json::json!({ "success": true, "message": "Recording deleted" }),
    ))
}

#[derive(Debug, serde::Deserialize)]
pub struct FileQuery {
    #[serde(default)]
    pub download: Option<String>,
}

/// `GET /api/meet/rooms/:id/recordings/:recording_id/file`
pub async fn get_recording_file(
    State(state): State<Arc<AppState>>,
    Path((room_key, recording_id)): Path<(String, Uuid)>,
    Query(query): Query<FileQuery>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Response, RouteError> {
    let room_id = resolve_room_id(&room_key)?;
    require_room_member(&state, &headers, &user, room_id).await?;
    require_recording_in_room(&state, room_id, recording_id).await?;

    let recording = service_for(&state)
        .get_recording(recording_id)
        .await
        .map_err(recording_error)?;
    if recording.status != RecordingStatus::Ready {
        return Err(conflict("Recording is not ready yet"));
    }

    let drive = state
        .drive
        .as_ref()
        .ok_or_else(|| unavailable("Drive unavailable"))?;
    let bucket = state.bucket_name.clone();
    let bytes = drive
        .get_object(&bucket, &recording_key(recording_id))
        .await
        .map_err(|e| {
            log::error!("Failed to read recording {recording_id} from drive: {e}");
            not_found("Recording file not found")
        })?;

    let wants_download = query
        .download
        .as_deref()
        .is_some_and(|value| matches!(value, "1" | "true"));
    let disposition = if wants_download {
        format!("attachment; filename=\"recording-{recording_id}.webm\"")
    } else {
        "inline".to_string()
    };

    let mut response = Response::new(axum::body::Body::from(bytes));
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static("video/webm"));
    match HeaderValue::from_str(&disposition) {
        Ok(value) => {
            response
                .headers_mut()
                .insert(header::CONTENT_DISPOSITION, value);
        }
        Err(e) => log::warn!("Meet: invalid content-disposition for {recording_id}: {e}"),
    }
    Ok(response)
}

/// `POST /api/meet/rooms/:id/recordings/:recording_id/upload`
///
/// The room client captures the mixed meeting audio with `MediaRecorder` and
/// posts the Blob here; the bytes go to drive so the stream and transcription
/// routes have an object to read.
pub async fn upload_recording(
    State(state): State<Arc<AppState>>,
    Path((room_key, recording_id)): Path<(String, Uuid)>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<WebinarRecording>, RouteError> {
    let room_id = resolve_room_id(&room_key)?;
    let caller = verified_user_id(&user)?;
    require_room_scope(&state, &headers, &user, room_id).await?;
    require_recording_in_room(&state, room_id, recording_id).await?;
    require_host(&state, room_id, caller).await?;

    if body.is_empty() {
        return Err(bad_request("The uploaded recording is empty"));
    }
    if body.len() > MAX_RECORDING_BYTES {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(serde_json::json!({ "error": "Recording exceeds the upload limit" })),
        ));
    }

    let recording = service_for(&state)
        .get_recording(recording_id)
        .await
        .map_err(recording_error)?;
    if recording.status == RecordingStatus::Recording {
        return Err(conflict("Stop the recording before uploading it"));
    }
    if recording.status != RecordingStatus::Processing {
        return Err(conflict("This recording already has an uploaded file"));
    }

    let drive = state
        .drive
        .as_ref()
        .ok_or_else(|| unavailable("Drive unavailable, so the recording cannot be stored"))?;
    let bucket = state.bucket_name.clone();
    let size = body.len() as u64;
    drive
        .put_object(&bucket, &recording_key(recording_id), body.to_vec(), None)
        .await
        .map_err(|e| {
            log::error!("Failed to store recording {recording_id} in drive: {e}");
            server_error("Could not store the recording")
        })?;

    service_for(&state)
        .finalize_upload(recording_id, size)
        .await
        .map(Json)
        .map_err(recording_error)
}
