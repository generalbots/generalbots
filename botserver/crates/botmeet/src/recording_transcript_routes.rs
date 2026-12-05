//! Transcription of a stored meeting recording (#3049).
//!
//! Reads the audio from OtterIO drive and posts it to BotModels through the
//! shared speech client (`crate::stt`), then stores the recognized text in
//! `meeting_transcriptions`. Before this module the only "transcription" was a
//! simulated progress loop that answered with the invented sentence
//! "Welcome to this webinar session." and persisted nothing.

use axum::{
    extract::{Extension, Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;

use crate::recording_file_routes::{conflict, recording_key, resolve_room_id, unavailable};
use crate::recording_routes::{
    not_found, recording_error, require_host, require_recording_in_room, require_room_member,
    server_error, service_for, verified_user_id, RouteError,
};
use crate::stt::{upload_name_for, SttEndpoint};
use crate::webinar_types::RecordingStatus;

/// The org, bot and branch that own a room, needed by the transcript row's
/// tenant columns. The branch is also what the Minutes transcripts reader
/// scopes on (#3049).
async fn room_owner(
    state: &Arc<AppState>,
    room_id: Uuid,
) -> Result<(Uuid, Uuid, Uuid), RouteError> {
    use botschema::meeting_rooms::dsl::{bot_id, branch_id, id, meeting_rooms, org_id};

    let pool = state.conn.clone();
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| format!("Failed to acquire connection: {e}"))?;
        meeting_rooms
            .filter(id.eq(room_id))
            .select((org_id, bot_id, branch_id))
            .first::<(Uuid, Uuid, Uuid)>(&mut conn)
            .optional()
            .map_err(|e| format!("Failed to query room owner: {e}"))
    })
    .await;

    match result {
        Ok(Ok(Some(owner))) => Ok(owner),
        Ok(Ok(None)) => Err(not_found("Meeting room not found")),
        Ok(Err(e)) => Err(server_error(&e)),
        Err(e) => Err(server_error(&e.to_string())),
    }
}

/// The transcript of one recording, as the room UI renders it.
#[derive(Debug, serde::Serialize)]
pub struct RecordingTranscript {
    pub recording_id: Uuid,
    pub text: String,
    pub language: Option<String>,
    pub confidence: Option<f64>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// `POST /api/meet/rooms/:id/recordings/:recording_id/transcribe`
pub async fn transcribe_recording(
    State(state): State<Arc<AppState>>,
    Path((room_key, recording_id)): Path<(String, Uuid)>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<RecordingTranscript>, RouteError> {
    let room_id = resolve_room_id(&room_key)?;
    let caller = verified_user_id(&user)?;
    require_room_member(&state, &headers, &user, room_id).await?;
    require_host(&state, room_id, caller).await?;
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
        .ok_or_else(|| unavailable("Drive is unavailable, so the recording cannot be read"))?;
    let bucket = state.bucket_name.clone();
    let key = recording_key(recording_id);
    let audio = drive.get_object(&bucket, &key).await.map_err(|e| {
        log::error!("Could not read recording {recording_id} for transcription: {e}");
        not_found("Recording audio not found")
    })?;
    if audio.is_empty() {
        return Err(not_found("Recording audio not found"));
    }

    let (org_id, bot_id, room_branch) = room_owner(&state, room_id).await?;
    let endpoint = SttEndpoint::resolve(&state, bot_id)
        .ok_or_else(|| unavailable("Speech-to-text is disabled for this bot"))?;
    let result = endpoint
        .transcribe(&audio, &upload_name_for(&key), None)
        .await
        .map_err(|e| {
            log::error!("Transcription of recording {recording_id} failed: {e}");
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({
                    "error": "Speech-to-text could not transcribe this recording"
                })),
            )
        })?;

    let text = result.text.trim().to_string();
    if text.is_empty() {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({
                "error": "No speech was recognized in this recording"
            })),
        ));
    }

    let pool = state.conn.clone();
    let stored_text = text.clone();
    let stored_language = result.language.clone();
    // The Minutes "Transcrições" reader is branch-scoped with the caller's
    // verified JWT claim, so persist that same branch. Rooms created through
    // `/api/meet/create` keep a nil branch, which is why the room alone cannot
    // scope the row (#3049).
    let branch_id = botsecurity::tenant::branch_from_claims(&headers)
        .filter(|branch| !branch.is_nil())
        .or((!room_branch.is_nil()).then_some(room_branch))
        .unwrap_or_else(Uuid::nil);
    let metadata = serde_json::json!({
        "recording_id": recording_id,
        "duration_seconds": recording.duration_seconds,
        "confidence": result.confidence,
    });
    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| format!("Failed to acquire connection: {e}"))?;
        diesel::sql_query(
            "INSERT INTO meeting_transcriptions \
             (id, room_id, recording_id, org_id, bot_id, branch_id, content, start_time, end_time, \
              confidence, language, is_final, metadata) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, 0, 0, NULL, $8, true, $9::jsonb)",
        )
        .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
        .bind::<diesel::sql_types::Uuid, _>(room_id)
        .bind::<diesel::sql_types::Uuid, _>(recording_id)
        .bind::<diesel::sql_types::Uuid, _>(org_id)
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .bind::<diesel::sql_types::Text, _>(stored_text)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(stored_language)
        .bind::<diesel::sql_types::Jsonb, _>(metadata)
        .execute(&mut conn)
        .map_err(|e| format!("Failed to store transcription: {e}"))
    })
    .await
    .map_err(|e| server_error(&e.to_string()))?
    .map_err(|e| server_error(&e))?;

    log::info!("Transcribed recording {recording_id}");
    Ok(Json(RecordingTranscript {
        recording_id,
        text,
        language: result.language,
        confidence: result.confidence,
        created_at: chrono::Utc::now(),
    }))
}

/// `GET /api/meet/rooms/:id/recordings/:recording_id/transcription`
pub async fn get_transcription(
    State(state): State<Arc<AppState>>,
    Path((room_key, recording_id)): Path<(String, Uuid)>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<RecordingTranscript>, RouteError> {
    let room_id = resolve_room_id(&room_key)?;
    require_room_member(&state, &headers, &user, room_id).await?;
    require_recording_in_room(&state, room_id, recording_id).await?;

    let pool = state.conn.clone();
    let result = tokio::task::spawn_blocking(move || {
        #[derive(QueryableByName)]
        struct Row {
            #[diesel(sql_type = diesel::sql_types::Text)]
            content: String,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
            language: Option<String>,
            #[diesel(sql_type = diesel::sql_types::Timestamptz)]
            created_at: chrono::DateTime<chrono::Utc>,
        }

        let mut conn = pool
            .get()
            .map_err(|e| format!("Failed to acquire connection: {e}"))?;
        diesel::sql_query(
            "SELECT content, language, created_at FROM meeting_transcriptions \
             WHERE recording_id = $1 ORDER BY created_at DESC LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(recording_id)
        .get_result::<Row>(&mut conn)
        .optional()
        .map_err(|e| format!("Failed to load transcription: {e}"))
    })
    .await;

    let row = match result {
        Ok(Ok(Some(row))) => row,
        Ok(Ok(None)) => {
            return Err(not_found("This recording has not been transcribed"));
        }
        Ok(Err(e)) => return Err(server_error(&e)),
        Err(e) => return Err(server_error(&e.to_string())),
    };

    Ok(Json(RecordingTranscript {
        recording_id,
        text: row.content,
        language: row.language,
        confidence: None,
        created_at: row.created_at,
    }))
}
