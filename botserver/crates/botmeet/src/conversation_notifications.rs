//! Persistence for meet notifications (#3149, #3150).
//!
//! `meet_mentions` is the notification log: one row per `(message, recipient)`.
//! The row survives a mention being edited away and cannot be duplicated for
//! the same event. Which recipients and reasons are chosen is decided by
//! [`crate::conversation_notification_plan`]; this module only reads the room,
//! the follows and the preferences and writes the plan.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Bool, Int8, Nullable, Text, Timestamptz, Uuid as DieselUuid};
use serde::Serialize;
use uuid::Uuid;

use crate::conversation_errors::ConversationError;
use crate::conversation_notification_plan::{plan_notifications, NotificationInput};
use crate::conversation_store::{DbPool, PgConnection};

pub use crate::conversation_notification_plan::{
    NotificationCandidate, NotificationKind, NotificationPreference,
};

fn internal(error: &impl std::fmt::Display) -> ConversationError {
    log::error!("meet notifications: storage failure: {error}");
    ConversationError::Internal
}

#[derive(diesel::QueryableByName)]
struct UserRow {
    #[diesel(sql_type = DieselUuid)]
    user_id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct PreferenceRow {
    #[diesel(sql_type = DieselUuid)]
    user_id: Uuid,
    #[diesel(sql_type = Text)]
    mode: String,
}

#[derive(diesel::QueryableByName)]
struct FollowRow {
    #[diesel(sql_type = DieselUuid)]
    user_id: Uuid,
    #[diesel(sql_type = Bool)]
    muted: bool,
}

/// Records the notifications for one new message.
///
/// `allow_room_broadcast` is false for an edit: an edited message may mention
/// someone new, but it must not look like a fresh room message to everybody.
pub fn record_notifications(
    conn: &mut PgConnection,
    conversation_id: Uuid,
    message_id: Uuid,
    author_id: Uuid,
    reply_to: Option<Uuid>,
    thread_root_id: Option<Uuid>,
    mentioned: &[Uuid],
    allow_room_broadcast: bool,
) -> Result<(), ConversationError> {
    let members: Vec<Uuid> = sql_query(
        "SELECT user_id FROM meet_conversation_members
         WHERE conversation_id = $1 AND status = 'active'",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .get_results::<UserRow>(conn)
    .map_err(|e| internal(&e))?
    .into_iter()
    .map(|row| row.user_id)
    .collect();

    let preferences: HashMap<Uuid, NotificationPreference> =
        sql_query("SELECT user_id, mode FROM meet_notification_prefs WHERE conversation_id = $1")
            .bind::<DieselUuid, _>(conversation_id)
            .get_results::<PreferenceRow>(conn)
            .map_err(|e| internal(&e))?
            .into_iter()
            .map(|row| {
                (
                    row.user_id,
                    NotificationPreference::from_raw(&row.mode)
                        .unwrap_or(NotificationPreference::DEFAULT),
                )
            })
            .collect();

    let mut followers: Vec<Uuid> = Vec::new();
    let mut muted: Vec<Uuid> = Vec::new();
    let mut root_author: Option<Uuid> = None;
    if let Some(root_id) = thread_root_id {
        let follows: Vec<FollowRow> = sql_query(
            "SELECT user_id, muted FROM meet_thread_follows
             WHERE conversation_id = $1 AND thread_root_id = $2",
        )
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<DieselUuid, _>(root_id)
        .get_results(conn)
        .map_err(|e| internal(&e))?;
        for follow in follows {
            if follow.muted {
                muted.push(follow.user_id);
            } else {
                followers.push(follow.user_id);
            }
        }
        root_author = message_author(conn, conversation_id, root_id)?;
    }
    let replied_to_author = match reply_to {
        Some(parent_id) => message_author(conn, conversation_id, parent_id)?,
        None => None,
    };

    let broadcast: &[Uuid] = if allow_room_broadcast { &members } else { &[] };
    let plan = plan_notifications(&NotificationInput {
        author_id,
        members: broadcast,
        mentioned,
        replied_to_author,
        thread_root_author: root_author,
        thread_followers: &followers,
        muted_thread_users: &muted,
        preferences: &preferences,
    });
    for candidate in plan {
        sql_query(
            "INSERT INTO meet_mentions (conversation_id, message_id, user_id, kind)
             VALUES ($1, $2, $3, $4) ON CONFLICT (message_id, user_id) DO NOTHING",
        )
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<DieselUuid, _>(message_id)
        .bind::<DieselUuid, _>(candidate.user_id)
        .bind::<Text, _>(candidate.kind.as_str())
        .execute(conn)
        .map_err(|e| internal(&e))?;
    }
    Ok(())
}

fn message_author(
    conn: &mut PgConnection,
    conversation_id: Uuid,
    message_id: Uuid,
) -> Result<Option<Uuid>, ConversationError> {
    #[derive(diesel::QueryableByName)]
    struct AuthorRow {
        #[diesel(sql_type = Nullable<DieselUuid>)]
        sender_id: Option<Uuid>,
    }
    sql_query(
        "SELECT sender_id FROM meet_conversation_messages
         WHERE id = $1 AND conversation_id = $2",
    )
    .bind::<DieselUuid, _>(message_id)
    .bind::<DieselUuid, _>(conversation_id)
    .get_result::<AuthorRow>(conn)
    .optional()
    .map(|row| row.and_then(|row| row.sender_id))
    .map_err(|e| internal(&e))
}

/// One notification as the notification center renders it. The identifiers are
/// the deep link: room, message and (when it is a reply) thread root.
#[derive(Debug, Serialize)]
pub struct NotificationItem {
    pub id: Uuid,
    pub conversation_id: Uuid,
    pub conversation_name: String,
    pub message_id: Uuid,
    /// `mention`, `reply`, `thread_reply` or `message`.
    pub kind: String,
    pub thread_root_id: Option<Uuid>,
    pub sender_name: String,
    pub content: String,
    pub created_at: DateTime<Utc>,
    pub read: bool,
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
    #[diesel(sql_type = Text)]
    kind: String,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    thread_root_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    sender_name: Option<String>,
    #[diesel(sql_type = Text)]
    content: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
    #[diesel(sql_type = Bool)]
    read: bool,
}

/// The caller's notifications, newest first, bounded to 50.
///
/// Scoped by the recipient column, which is the only membership that matters
/// for a notification; `conversation_id` narrows it to one room.
pub async fn list_notifications(
    pool: &DbPool,
    user_id: Uuid,
    only_unread: bool,
    conversation_id: Option<Uuid>,
) -> Result<Vec<NotificationItem>, ConversationError> {
    if user_id.is_nil() {
        return Ok(Vec::new());
    }
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let rows: Vec<NotificationRow> = sql_query(
        "SELECT n.id, n.conversation_id, c.name AS conversation_name, n.message_id,
                n.kind, m.thread_root_id, m.sender_name, m.content, n.created_at,
                (n.read_at IS NOT NULL) AS read
         FROM meet_mentions n
         JOIN meet_conversations c ON c.id = n.conversation_id
         JOIN meet_conversation_messages m ON m.id = n.message_id
         WHERE n.user_id = $1
           AND ($2 = FALSE OR n.read_at IS NULL)
           AND ($3::uuid IS NULL OR n.conversation_id = $3)
         ORDER BY n.created_at DESC LIMIT 50",
    )
    .bind::<DieselUuid, _>(user_id)
    .bind::<Bool, _>(only_unread)
    .bind::<Nullable<DieselUuid>, _>(conversation_id)
    .get_results(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(rows
        .into_iter()
        .map(|row| NotificationItem {
            id: row.id,
            conversation_id: row.conversation_id,
            conversation_name: row.conversation_name,
            message_id: row.message_id,
            kind: NotificationKind::from_stored(&row.kind)
                .as_str()
                .to_string(),
            thread_root_id: row.thread_root_id,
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
    mark_notification_read_scoped(pool, notification_id, user_id, None).await
}

/// Same, but the notification must also belong to `conversation_id`; the
/// room-scoped route uses this so an id guessed from another room is refused.
pub async fn mark_notification_read_in_room(
    pool: &DbPool,
    notification_id: Uuid,
    user_id: Uuid,
    conversation_id: Uuid,
) -> Result<bool, ConversationError> {
    mark_notification_read_scoped(pool, notification_id, user_id, Some(conversation_id)).await
}

async fn mark_notification_read_scoped(
    pool: &DbPool,
    notification_id: Uuid,
    user_id: Uuid,
    conversation_id: Option<Uuid>,
) -> Result<bool, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let updated = sql_query(
        "UPDATE meet_mentions SET read_at = NOW()
         WHERE id = $1 AND user_id = $2 AND read_at IS NULL
           AND ($3::uuid IS NULL OR conversation_id = $3)",
    )
    .bind::<DieselUuid, _>(notification_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<Nullable<DieselUuid>, _>(conversation_id)
    .execute(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(updated > 0)
}

/// Marks every notification of a room read up to `up_to`. Called when the
/// caller reads the room, so the `@` badge clears with the unread badge.
pub fn mark_conversation_read(
    conn: &mut PgConnection,
    conversation_id: Uuid,
    user_id: Uuid,
    up_to: DateTime<Utc>,
) -> Result<(), ConversationError> {
    sql_query(
        "UPDATE meet_mentions SET read_at = NOW()
         WHERE conversation_id = $1 AND user_id = $2 AND read_at IS NULL
           AND created_at <= $3",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<Timestamptz, _>(up_to)
    .execute(conn)
    .map_err(|e| internal(&e))?;
    Ok(())
}

/// The caller's attention mode in one room. Never announced to anybody else.
pub async fn preference(
    pool: &DbPool,
    conversation_id: Uuid,
    user_id: Uuid,
) -> Result<NotificationPreference, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    #[derive(diesel::QueryableByName)]
    struct ModeRow {
        #[diesel(sql_type = Text)]
        mode: String,
    }
    let row = sql_query(
        "SELECT mode FROM meet_notification_prefs
         WHERE conversation_id = $1 AND user_id = $2",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .get_result::<ModeRow>(&mut conn)
    .optional()
    .map_err(|e| internal(&e))?;
    Ok(row
        .and_then(|row| NotificationPreference::from_raw(&row.mode).ok())
        .unwrap_or(NotificationPreference::DEFAULT))
}

pub async fn set_preference(
    pool: &DbPool,
    conversation_id: Uuid,
    user_id: Uuid,
    mode: NotificationPreference,
) -> Result<NotificationPreference, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    sql_query(
        "INSERT INTO meet_notification_prefs (conversation_id, user_id, mode, updated_at)
         VALUES ($1, $2, $3, NOW())
         ON CONFLICT (conversation_id, user_id)
         DO UPDATE SET mode = EXCLUDED.mode, updated_at = NOW()",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<Text, _>(mode.as_str())
    .execute(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(mode)
}

/// Counts a room's unread notifications; used as a cheap badge.
pub async fn unread_count(
    pool: &DbPool,
    user_id: Uuid,
    conversation_id: Uuid,
) -> Result<i64, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = Int8)]
        c: i64,
    }
    let row = sql_query(
        "SELECT COUNT(*)::bigint AS c FROM meet_mentions
         WHERE user_id = $1 AND conversation_id = $2 AND read_at IS NULL",
    )
    .bind::<DieselUuid, _>(user_id)
    .bind::<DieselUuid, _>(conversation_id)
    .get_result::<CountRow>(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(row.c)
}
