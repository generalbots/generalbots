use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use diesel::{OptionalExtension, RunQueryDsl};

use super::{api_error, events_for, queue_conn, transcript_json, TranscriptRow};
use crate::auth::require_actor;
use diesel::RunQueryDsl;

const TRANSCRIPT_COLUMNS: &str = "id, session_id, handoff_id, customer, agent, channel, \
    duration_seconds, first_response_seconds, messages, outcome, notes, messages_json, created_at";

/// `GET /api/handoff/transcripts`
pub async fn list_transcripts(
    headers: HeaderMap,
) -> Result<axum::Json<Vec<serde_json::Value>>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let mut conn = queue_conn()?;
    let sql = format!(
        "SELECT {TRANSCRIPT_COLUMNS} FROM handoff_transcripts \
         WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 500"
    );
    let rows: Vec<TranscriptRow> = diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
        .load(&mut conn)
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load transcripts: {e}")))?;
    Ok(axum::Json(
        rows.iter()
            .map(|row| {
                let mut value = transcript_json(row);
                // The list only needs the counts; the stored body is fetched
                // by the detail route when an agent opens the transcript.
                if let Some(object) = value.as_object_mut() {
                    object.remove("messages_json");
                    object.insert(
                        "has_body".to_string(),
                        serde_json::json!(row.messages > 0),
                    );
                }
                value
            })
            .collect(),
    ))
}

/// `GET /api/handoff/transcripts/:id` — the stored transcript, including the
/// message snapshot written at resolve time.
pub async fn get_transcript(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<axum::Json<serde_json::Value>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let id = uuid::Uuid::parse_str(&id).map_err(|_| {
        api_error(StatusCode::BAD_REQUEST, format!("'{id}' is not a valid transcript id"))
    })?;
    let mut conn = queue_conn()?;
    let sql = format!(
        "SELECT {TRANSCRIPT_COLUMNS} FROM handoff_transcripts \
         WHERE id = $1 AND branch_id = $2 LIMIT 1"
    );
    let row = diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
        .get_result::<TranscriptRow>(&mut conn)
        .optional()
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load transcript: {e}")))?;
    let row: TranscriptRow = row
        .ok_or_else(|| api_error(StatusCode::NOT_FOUND, format!("transcript {id} not found")))?;
    let mut value = transcript_json(&row);
    if let Some(object) = value.as_object_mut() {
        object.insert(
            "events".to_string(),
            events_for(&mut conn, row.handoff_id, actor.branch_id)?,
        );
    }
    Ok(axum::Json(value))
}

