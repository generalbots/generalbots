use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use diesel::OptionalExtension;

use super::{
    api_error, queue_conn, transcript_json, ApiError, TranscriptRow,
};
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

/// The handoff audit trail, shown under the transcript so a reader sees the
/// claim/transfer/resolve sequence and the agent notes.
fn events_for(
    conn: &mut diesel::PgConnection,
    handoff_id: Option<uuid::Uuid>,
    branch: uuid::Uuid,
) -> Result<serde_json::Value, ApiError> {
    let Some(handoff_id) = handoff_id else {
        return Ok(serde_json::json!([]));
    };
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Text)]
        kind: String,
        #[diesel(sql_type = diesel::sql_types::Jsonb)]
        payload: serde_json::Value,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        created_at: chrono::DateTime<chrono::Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT e.kind, e.payload, e.created_at FROM handoff_events e \
         JOIN handoff_queue q ON q.id = e.handoff_id \
         WHERE e.handoff_id = $1 AND q.branch_id = $2 \
         ORDER BY e.created_at ASC LIMIT 200",
    )
    .bind::<diesel::sql_types::Uuid, _>(handoff_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load events: {e}")))?;
    Ok(serde_json::json!(rows
        .into_iter()
        .map(|row| serde_json::json!({
            "kind": row.kind,
            "payload": row.payload,
            "created_at": row.created_at,
        }))
        .collect::<Vec<_>>()))
}
