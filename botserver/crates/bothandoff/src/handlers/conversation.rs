//! Conversation view for a handoff (#3438).
//!
//! Chat bodies live in `message_history.content_encrypted`, encrypted with the
//! per-bot scope key. The console reads them through the same helper the rest of
//! the server uses and re-encrypts an agent reply, so "open the session, read
//! the conversation, reply" works on the stored transcript instead of a
//! placeholder toast.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Utc};
use diesel::OptionalExtension;
use diesel::sql_types::{Integer, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use diesel::{QueryableByName, RunQueryDsl};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{api_error, append_event, events_for, load_queue, queue_conn, ApiError};
use crate::auth::require_actor;

use botsecurity_crypto::encryption::{
    decrypt_field, derive_scope_key, encrypt_field, load_master_encryption_key,
};

#[derive(Debug, Clone, Serialize)]
pub struct HistoryMessage {
    pub id: Uuid,
    pub role: i32,
    pub author: String,
    pub content: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct MessageRequest {
    pub text: String,
}

#[derive(QueryableByName)]
struct HistoryRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Integer)]
    role: i32,
    #[diesel(sql_type = Text)]
    content_encrypted: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

/// Loads and decrypts the conversation for one session.
///
/// A row that cannot be decrypted (key rotated, foreign bot) is shown as
/// `[unreadable message]` instead of failing the whole view — the rest of the
/// conversation is still useful to the agent.
pub(crate) fn load_history(
    conn: &mut diesel::PgConnection,
    session_id: Uuid,
    bot_id: Uuid,
) -> Result<Vec<HistoryMessage>, ApiError> {
    let rows: Vec<HistoryRow> = diesel::sql_query(
        "SELECT id, role, content_encrypted, created_at FROM message_history \
         WHERE session_id = $1 ORDER BY message_index ASC, created_at ASC LIMIT 500",
    )
    .bind::<SqlUuid, _>(session_id)
    .load(conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load messages: {e}")))?;

    if rows.is_empty() {
        return Ok(Vec::new());
    }

    let master = load_master_encryption_key();
    let key = derive_scope_key(&master, "message", &bot_id);
    Ok(rows
        .into_iter()
        .map(|row| {
            let content = decrypt_field(&row.content_encrypted, &key)
                .unwrap_or_else(|error| {
                    log::warn!("handoff: message {} could not be decrypted: {error}", row.id);
                    "[unreadable message]".to_string()
                });
            HistoryMessage {
                id: row.id,
                role: row.role,
                author: if row.role <= 1 {
                    "customer".to_string()
                } else {
                    "agent".to_string()
                },
                content,
                created_at: row.created_at,
            }
        })
        .collect())
}

/// `GET /api/handoff/queue/:id/messages`
pub async fn list_messages(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let id = parse_id(&id)?;
    let mut conn = queue_conn()?;
    let row = load_queue(&mut conn, actor.branch_id, id)?
        .ok_or_else(|| api_error(StatusCode::NOT_FOUND, format!("handoff {id} not found")))?;

    let (Some(session_id), Some(bot_id)) = (row.session_id, row.bot_id) else {
        return Ok(Json(serde_json::json!({
            "messages": [],
            "events": events_for(&mut conn, Some(id), actor.branch_id)?,
            "count": 0,
            "available": false,
            "reason": "this handoff has no linked chat session",
        })));
    };

    let messages = load_history(&mut conn, session_id, bot_id)?;
    Ok(Json(serde_json::json!({
        "session_id": session_id,
        "count": messages.len(),
        "available": true,
        "messages": messages,
        "events": events_for(&mut conn, Some(id), actor.branch_id)?,
    })))
}

/// `POST /api/handoff/queue/:id/messages` — an agent reply. The message is
/// stored as a bot-side answer in the conversation history, so the customer
/// keeps it on the next turn and the transcript snapshot contains it.
pub async fn post_message(
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<MessageRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let text = req.text.trim().to_string();
    if text.is_empty() {
        return Err(api_error(StatusCode::BAD_REQUEST, "message text is required"));
    }
    let id = parse_id(&id)?;
    let mut conn = queue_conn()?;
    let row = load_queue(&mut conn, actor.branch_id, id)?
        .ok_or_else(|| api_error(StatusCode::NOT_FOUND, format!("handoff {id} not found")))?;

    let (Some(session_id), Some(bot_id)) = (row.session_id, row.bot_id) else {
        return Err(api_error(
            StatusCode::CONFLICT,
            "this handoff has no linked chat session; the reply cannot be delivered",
        ));
    };

    let user_id = row
        .user_id
        .or_else(|| session_user_id(&mut conn, session_id).ok().flatten())
        .unwrap_or(Uuid::nil());

    let master = load_master_encryption_key();
    let key = derive_scope_key(&master, "message", &bot_id);
    let encrypted = encrypt_field(&text, &key)
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("encrypt reply: {e}")))?;

    let message_id = Uuid::new_v4();
    let now = Utc::now();
    // Recheck ownership under the same row lock used by transfers. A stale
    // conversation panel must not post for another agent after reassignment.
    let self_id = super::self_agent_id(&mut conn, &actor)?;
    let inserted = diesel::sql_query(format!(
        "WITH writable AS (SELECT id FROM handoff_queue \
         WHERE id = $6 AND branch_id = $7 AND session_id = $2 \
         AND status IN {} AND (agent_id IS NULL OR agent_id = $8) FOR UPDATE) \
         INSERT INTO message_history (id, session_id, user_id, role, content_encrypted, \
         message_type, token_count, created_at, message_index) \
         SELECT $1, $2, $3, 2, $4, 2, 0, $5, \
            COALESCE((SELECT MAX(message_index) + 1 FROM message_history WHERE session_id = $2), 0) \
         FROM writable",
        super::OPEN_STATUSES,
    ))
    .bind::<SqlUuid, _>(message_id)
    .bind::<SqlUuid, _>(session_id)
    .bind::<SqlUuid, _>(user_id)
    .bind::<Text, _>(encrypted.as_str())
    .bind::<Timestamptz, _>(now)
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(actor.branch_id)
    .bind::<Nullable<SqlUuid>, _>(self_id)
    .execute(&mut conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("store reply: {e}")))?;

    if inserted == 0 {
        return Err(api_error(StatusCode::CONFLICT, "handoff ownership or status changed"));
    }

    append_event(
        &mut conn,
        id,
        "reply",
        &serde_json::json!({ "agent": actor.display_name(), "length": text.len() }),
        actor.user_id,
    )?;

    Ok(Json(serde_json::json!({
        "message": {
            "id": message_id,
            "role": 2,
            "author": "agent",
            "content": text,
            "created_at": now,
        },
    })))
}

fn parse_id(raw: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(raw).map_err(|_| {
        api_error(
            StatusCode::BAD_REQUEST,
            format!("'{raw}' is not a valid handoff id"),
        )
    })
}

fn session_user_id(
    conn: &mut diesel::PgConnection,
    session_id: Uuid,
) -> Result<Option<Uuid>, ApiError> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        user_id: String,
    }
    let row = diesel::sql_query("SELECT user_id FROM user_sessions WHERE id = $1 LIMIT 1")
        .bind::<SqlUuid, _>(session_id)
        .get_result::<Row>(conn)
        .optional()
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load session: {e}")))?;
    Ok(row.and_then(|row| Uuid::parse_str(&row.user_id).ok()))
}
