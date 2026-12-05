//! Mention notifications for meet messages (#3149).
//!
//! A notification row exists only for a user the mention resolved to, and
//! resolution only ever sees active room members. Recording is idempotent per
//! (message, user), so an edit cannot notify the same person twice.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Nullable, Text, Timestamptz, Uuid as DieselUuid};
use serde::Serialize;
use uuid::Uuid;

use crate::conversation_errors::ConversationError;
use crate::conversation_store::DbPool;

#[derive(Debug, Serialize)]
pub struct MentionNotification {
    pub id: Uuid,
    pub conversation_id: Uuid,
    pub conversation_name: String,
    pub message_id: Uuid,
    pub sender_name: String,
    pub content: String,
    pub created_at: DateTime<Utc>,
    pub read: bool,
}

fn internal(error: &impl std::fmt::Display) -> ConversationError {
    log::error!("meet mentions: storage failure: {error}");
    ConversationError::Internal
}

/// Records one notification per recipient, never for the author and never
/// twice for the same message.
pub fn record_mentions(
    conn: &mut diesel::PgConnection,
    conversation_id: Uuid,
    message_id: Uuid,
    author_id: Uuid,
    recipients: &[Uuid],
) -> Result<(), ConversationError> {
    for user_id in recipients {
        if *user_id == author_id || user_id.is_nil() {
            continue;
        }
        sql_query(
            "INSERT INTO meet_mentions (conversation_id, message_id, user_id)
             VALUES ($1, $2, $3) ON CONFLICT (message_id, user_id) DO NOTHING",
        )
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<DieselUuid, _>(message_id)
        .bind::<DieselUuid, _>(*user_id)
        .execute(conn)
        .map_err(|e| internal(&e))?;
    }
    Ok(())
}

#[derive(diesel::QueryableByName)]
struct NotificationRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    conversation_id: Uuid,
    #[diesel(sql_type = Text)]
    conversation_name: String,
    #[diesel(sql_type = DieselUuid)]
    message_id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    sender_name: Option<String>,
    #[diesel(sql_type = Text)]
    content: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    read: bool,
}

/// The caller's notifications, newest first. Scoped by the recipient column,
/// which is the only membership that matters for a notification.
pub async fn list_notifications(
    pool: &DbPool,
    user_id: Uuid,
    only_unread: bool,
) -> Result<Vec<MentionNotification>, ConversationError> {
    if user_id.is_nil() {
        return Ok(Vec::new());
    }
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let rows: Vec<NotificationRow> = sql_query(
        "SELECT n.id, n.conversation_id, c.name AS conversation_name, n.message_id,
                m.sender_name, m.content, n.created_at, (n.read_at IS NOT NULL) AS read
         FROM meet_mentions n
         JOIN meet_conversations c ON c.id = n.conversation_id
         JOIN meet_conversation_messages m ON m.id = n.message_id
         WHERE n.user_id = $1 AND ($2 = FALSE OR n.read_at IS NULL)
         ORDER BY n.created_at DESC LIMIT 50",
    )
    .bind::<DieselUuid, _>(user_id)
    .bind::<diesel::sql_types::Bool, _>(only_unread)
    .get_results(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(rows
        .into_iter()
        .map(|row| MentionNotification {
            id: row.id,
            conversation_id: row.conversation_id,
            conversation_name: row.conversation_name,
            message_id: row.message_id,
            sender_name: row.sender_name.unwrap_or_default(),
            content: row.content,
            created_at: row.created_at,
            read: row.read,
        })
        .collect())
}

/// Marks one notification read. Only its recipient can clear it.
pub async fn mark_notification_read(
    pool: &DbPool,
    notification_id: Uuid,
    user_id: Uuid,
) -> Result<bool, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let updated = sql_query(
        "UPDATE meet_mentions SET read_at = NOW()
         WHERE id = $1 AND user_id = $2 AND read_at IS NULL",
    )
    .bind::<DieselUuid, _>(notification_id)
    .bind::<DieselUuid, _>(user_id)
    .execute(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(updated > 0)
}
