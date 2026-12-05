//! Message operations for meet rooms and channels (#3149).
//!
//! Send, edit, tombstone, react, pin, attach and search. Every statement is
//! scoped by `conversation_id`; the handler proves membership first and passes
//! the author identity, so a message id alone can never reach another room.

use chrono::{DateTime, Duration, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Bool, Int8, Jsonb, Nullable, Text, Timestamptz, Uuid as DieselUuid};
use serde_json::json;
use uuid::Uuid;

use crate::conversation_access::MemberRole;
use crate::conversation_attachments::{retained_attachments, validate_attachments};
use crate::conversation_errors::ConversationError;
use crate::conversation_mentions::{
    mention_recipients, parse_mentions, resolve_mentions, ResolvedMention,
};
use crate::conversation_notifications;
use crate::conversation_store::{DbPool, PgConnection};
use crate::conversation_threads::reaction_summaries;
use crate::conversation_types::{
    DeleteMessageResponse, EditMessageRequest, MentionResponse, MessageResponse, ReactionSummary,
    SendMessageRequest,
};

/// Authors may edit for this long; afterwards only a moderator delete remains.
pub const EDIT_WINDOW_MINUTES: i64 = 15;
pub const MAX_REACTION_LEN: usize = 64;
pub(crate) const CHANNEL_PAGE_LIMIT: i64 = 200;
pub(crate) const THREAD_PAGE_LIMIT: i64 = 500;

#[derive(diesel::QueryableByName)]
pub(crate) struct MessageRow {
    #[diesel(sql_type = DieselUuid)]
    pub(crate) id: Uuid,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    pub(crate) sender_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    pub(crate) sender_name: String,
    #[diesel(sql_type = Text)]
    pub(crate) message_type: String,
    #[diesel(sql_type = Text)]
    pub(crate) content: String,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    pub(crate) reply_to: Option<Uuid>,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    pub(crate) thread_root_id: Option<Uuid>,
    #[diesel(sql_type = Jsonb)]
    pub(crate) attachments: serde_json::Value,
    #[diesel(sql_type = Jsonb)]
    pub(crate) mentions: serde_json::Value,
    #[diesel(sql_type = Jsonb)]
    pub(crate) reactions: serde_json::Value,
    #[diesel(sql_type = Bool)]
    pub(crate) is_pinned: bool,
    #[diesel(sql_type = Bool)]
    pub(crate) is_edited: bool,
    #[diesel(sql_type = Bool)]
    pub(crate) is_deleted: bool,
    #[diesel(sql_type = Int8)]
    pub(crate) reply_count: i64,
    #[diesel(sql_type = Timestamptz)]
    pub(crate) created_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub(crate) updated_at: DateTime<Utc>,
}

impl From<MessageRow> for MessageResponse {
    fn from(row: MessageRow) -> Self {
        let reactions = serde_json::from_value(row.reactions).unwrap_or_else(|error| {
            log::warn!("meet messages: reactions payload unreadable: {error}");
            Vec::new()
        });
        MessageResponse {
            id: row.id,
            conversation_id: Uuid::nil(),
            sender_id: row.sender_id.unwrap_or(Uuid::nil()),
            sender_name: row.sender_name,
            content: row.content,
            message_type: row.message_type,
            reply_to: row.reply_to,
            thread_root_id: row.thread_root_id,
            attachments: serde_json::from_value(row.attachments).unwrap_or_default(),
            mentions: serde_json::from_value(row.mentions).unwrap_or_default(),
            reaction_summary: reaction_summaries(&reactions),
            reply_count: row.reply_count.max(0) as u32,
            reactions,
            is_pinned: row.is_pinned,
            is_edited: row.is_edited,
            is_deleted: row.is_deleted,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

const MESSAGE_COLUMNS: &str = "m.id, m.sender_id, m.sender_name, m.message_type, m.content, \
    m.reply_to, m.thread_root_id, m.attachments, m.mentions, m.is_pinned, m.is_edited, \
    m.is_deleted, m.created_at, m.updated_at, \
    COALESCE((SELECT jsonb_agg(jsonb_build_object('user_id', r.user_id, 'reaction', r.reaction, \
        'timestamp', r.created_at) ORDER BY r.created_at) \
        FROM meet_conversation_reactions r WHERE r.message_id = m.id), '[]'::jsonb) AS reactions, \
    (SELECT COUNT(*)::bigint FROM meet_conversation_messages c \
        WHERE c.thread_root_id = m.id AND c.is_deleted = FALSE) AS reply_count";

pub(crate) fn message_select() -> String {
    format!("SELECT {MESSAGE_COLUMNS} FROM meet_conversation_messages m")
}

pub(crate) fn row_to_response(row: MessageRow, conversation_id: Uuid) -> MessageResponse {
    let mut message: MessageResponse = row.into();
    message.conversation_id = conversation_id;
    message
}

pub(crate) fn internal(error: &impl std::fmt::Display) -> ConversationError {
    log::error!("meet messages: storage failure: {error}");
    ConversationError::Internal
}

pub async fn send_message(
    pool: &DbPool,
    conversation_id: Uuid,
    req: &SendMessageRequest,
    sender_id: Uuid,
    sender_name: &str,
    author_role: MemberRole,
) -> Result<MessageResponse, ConversationError> {
    let content = req.content.trim().to_string();
    let attachments = validate_attachments(req.attachments.as_deref().unwrap_or(&[]))?;
    if content.is_empty() && attachments.is_empty() {
        return Err(ConversationError::EmptyBody);
    }
    // Roster first: it takes its own pooled connection, so it must be released
    // before the write connection is acquired.
    let members = crate::conversation_access::load_room_members(pool, conversation_id).await?;
    let parsed = parse_mentions(&content);
    let resolved = resolve_mentions(&parsed, &members, author_role)?;
    let mentions = mentions_payload(&resolved);
    let ids = mention_recipients(&resolved);

    let mut conn = pool.get().map_err(|e| internal(&e))?;

    if let Some(client_id) = req.client_message_id.as_deref().filter(|id| !id.is_empty()) {
        if let Some(existing) = find_by_client_id(&mut conn, conversation_id, client_id)? {
            return Ok(row_to_response(existing, conversation_id));
        }
    }

    let thread = resolve_thread(&mut conn, conversation_id, req)?;

    let message_id = Uuid::new_v4();
    let now = Utc::now();
    let message_type = req
        .message_type
        .clone()
        .unwrap_or_else(|| "text".to_string());
    let attachments_value = serde_json::to_value(&attachments).map_err(|e| internal(&e))?;
    let mentions_value = serde_json::to_value(&mentions).map_err(|e| internal(&e))?;
    let metadata = req.metadata.clone().unwrap_or_else(|| json!({}));
    // Mention targets are stored on the message so the notification worker can
    // fan out without re-parsing content (which may have been edited).
    let metadata = match metadata {
        serde_json::Value::Object(mut map) => {
            map.insert("mention_user_ids".to_string(), json!(ids.clone()));
            serde_json::Value::Object(map)
        }
        other => json!({ "mention_user_ids": ids.clone(), "original": other }),
    };
    let insert = sql_query(
        "INSERT INTO meet_conversation_messages
            (id, conversation_id, sender_id, sender_name, message_type, content, reply_to,
             thread_root_id, attachments, mentions, metadata, client_message_id, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind::<DieselUuid, _>(message_id)
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(sender_id)
    .bind::<Text, _>(sender_name)
    .bind::<Text, _>(&message_type)
    .bind::<Text, _>(&content)
    .bind::<Nullable<DieselUuid>, _>(req.reply_to)
    .bind::<Nullable<DieselUuid>, _>(thread)
    .bind::<Jsonb, _>(&attachments_value)
    .bind::<Jsonb, _>(&mentions_value)
    .bind::<Jsonb, _>(&metadata)
    .bind::<Nullable<Text>, _>(req.client_message_id.as_deref())
    .bind::<Timestamptz, _>(now)
    .bind::<Timestamptz, _>(now)
    .execute(&mut conn);

    if let Err(error) = insert {
        // Two senders may race on the same idempotency key: the loser of the
        // unique index must answer with the message that won, not a 500.
        if let Some(client_id) = req.client_message_id.as_deref().filter(|id| !id.is_empty()) {
            if let Some(existing) = find_by_client_id(&mut conn, conversation_id, client_id)? {
                return Ok(row_to_response(existing, conversation_id));
            }
        }
        return Err(internal(&error));
    }

    conversation_notifications::record_mentions(
        &mut conn,
        conversation_id,
        message_id,
        sender_id,
        &ids,
    )?;

    let row = load_row(&mut conn, conversation_id, message_id)?;
    Ok(row_to_response(row, conversation_id))
}

fn find_by_client_id(
    conn: &mut PgConnection,
    conversation_id: Uuid,
    client_id: &str,
) -> Result<Option<MessageRow>, ConversationError> {
    sql_query(format!(
        "{} WHERE m.conversation_id = $1 AND m.client_message_id = $2",
        message_select()
    ))
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<Text, _>(client_id)
    .get_result::<MessageRow>(conn)
    .optional()
    .map_err(|e| internal(&e))
}

#[derive(diesel::QueryableByName)]
struct ParentRow {
    #[diesel(sql_type = Nullable<DieselUuid>)]
    thread_root_id: Option<Uuid>,
}

/// A reply inherits its parent's thread; an explicit root must belong to the
/// room and be a root itself.
fn resolve_thread(
    conn: &mut PgConnection,
    conversation_id: Uuid,
    req: &SendMessageRequest,
) -> Result<Option<Uuid>, ConversationError> {
    if let Some(parent_id) = req.reply_to {
        let parent = sql_query(
            "SELECT thread_root_id FROM meet_conversation_messages \
             WHERE id = $1 AND conversation_id = $2",
        )
        .bind::<DieselUuid, _>(parent_id)
        .bind::<DieselUuid, _>(conversation_id)
        .get_result::<ParentRow>(conn)
        .optional()
        .map_err(|e| internal(&e))?;
        let parent = parent.ok_or(ConversationError::UnknownParentMessage)?;
        return Ok(Some(parent.thread_root_id.unwrap_or(parent_id)));
    }
    match req.thread_root_id {
        Some(root_id) => {
            let exists: i64 = sql_query(
                "SELECT COUNT(*)::bigint AS c FROM meet_conversation_messages \
                 WHERE id = $1 AND conversation_id = $2 AND thread_root_id IS NULL",
            )
            .bind::<DieselUuid, _>(root_id)
            .bind::<DieselUuid, _>(conversation_id)
            .get_result::<CountRow>(conn)
            .map_err(|e| internal(&e))?
            .c;
            if exists == 0 {
                return Err(ConversationError::UnknownParentMessage);
            }
            Ok(Some(root_id))
        }
        None => Ok(None),
    }
}

fn mentions_payload(resolved: &[ResolvedMention]) -> Vec<MentionResponse> {
    resolved
        .iter()
        .map(|mention| MentionResponse {
            kind: mention.kind.as_str().to_string(),
            label: mention.label.clone(),
            user_ids: mention.user_ids.clone(),
        })
        .collect()
}

pub async fn edit_message(
    pool: &DbPool,
    conversation_id: Uuid,
    message_id: Uuid,
    req: &EditMessageRequest,
    author_id: Uuid,
    author_role: MemberRole,
) -> Result<MessageResponse, ConversationError> {
    let content = req.content.trim().to_string();
    if content.is_empty() {
        return Err(ConversationError::EmptyBody);
    }
    let members = crate::conversation_access::load_room_members(pool, conversation_id).await?;
    let resolved = resolve_mentions(&parse_mentions(&content), &members, author_role)?;
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let row = load_row(&mut conn, conversation_id, message_id)?;
    if row.sender_id != Some(author_id) {
        return Err(ConversationError::NotAuthor);
    }
    if Utc::now() - row.created_at > Duration::minutes(EDIT_WINDOW_MINUTES) {
        return Err(ConversationError::EditWindowExpired);
    }
    let mentions_value =
        serde_json::to_value(mentions_payload(&resolved)).map_err(|e| internal(&e))?;
    let recipients = mention_recipients(&resolved);
    let now = Utc::now();
    sql_query(
        "UPDATE meet_conversation_messages
         SET content = $1, mentions = $2, is_edited = TRUE, updated_at = $3
         WHERE id = $4 AND conversation_id = $5 AND is_deleted = FALSE",
    )
    .bind::<Text, _>(&content)
    .bind::<Jsonb, _>(&mentions_value)
    .bind::<Timestamptz, _>(now)
    .bind::<DieselUuid, _>(message_id)
    .bind::<DieselUuid, _>(conversation_id)
    .execute(&mut conn)
    .map_err(|e| internal(&e))?;
    conversation_notifications::record_mentions(
        &mut conn,
        conversation_id,
        message_id,
        author_id,
        &recipients,
    )?;
    let row = load_row(&mut conn, conversation_id, message_id)?;
    Ok(row_to_response(row, conversation_id))
}

/// Soft delete. The tombstone keeps the row so replies and the audit trail
/// survive; the files are reported back, never silently orphaned.
pub async fn delete_message(
    pool: &DbPool,
    conversation_id: Uuid,
    message_id: Uuid,
    author_id: Uuid,
    author_role: MemberRole,
) -> Result<DeleteMessageResponse, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let row = load_row(&mut conn, conversation_id, message_id)?;
    if row.sender_id != Some(author_id) && !author_role.can_moderate() {
        return Err(ConversationError::NotAuthor);
    }
    let files: Vec<String> = serde_json::from_value(row.attachments).unwrap_or_default();
    sql_query(
        "UPDATE meet_conversation_messages
         SET content = '', is_deleted = TRUE, deleted_at = NOW(), deleted_by = $1,
             is_pinned = FALSE, updated_at = NOW()
         WHERE id = $2 AND conversation_id = $3",
    )
    .bind::<DieselUuid, _>(author_id)
    .bind::<DieselUuid, _>(message_id)
    .bind::<DieselUuid, _>(conversation_id)
    .execute(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(DeleteMessageResponse {
        success: true,
        message_key: "meet-message-deleted".to_string(),
        retained_attachments: retained_attachments(&files),
    })
}

/// Toggles one reaction and returns the fresh per-emoji counts.
pub async fn toggle_reaction(
    pool: &DbPool,
    conversation_id: Uuid,
    message_id: Uuid,
    user_id: Uuid,
    reaction: &str,
) -> Result<Vec<ReactionSummary>, ConversationError> {
    let reaction = reaction.trim();
    if reaction.is_empty() || reaction.len() > MAX_REACTION_LEN {
        return Err(ConversationError::InvalidReaction);
    }
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let exists: i64 = sql_query(
        "SELECT COUNT(*)::bigint AS c FROM meet_conversation_messages \
         WHERE id = $1 AND conversation_id = $2 AND is_deleted = FALSE",
    )
    .bind::<DieselUuid, _>(message_id)
    .bind::<DieselUuid, _>(conversation_id)
    .get_result::<CountRow>(&mut conn)
    .map_err(|e| internal(&e))?
    .c;
    if exists == 0 {
        return Err(ConversationError::UnknownMessage);
    }
    let mine: i64 = sql_query(
        "SELECT COUNT(*)::bigint AS c FROM meet_conversation_reactions
         WHERE message_id = $1 AND user_id = $2 AND reaction = $3",
    )
    .bind::<DieselUuid, _>(message_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<Text, _>(reaction)
    .get_result::<CountRow>(&mut conn)
    .map_err(|e| internal(&e))?
    .c;
    if mine > 0 {
        sql_query(
            "DELETE FROM meet_conversation_reactions
             WHERE message_id = $1 AND user_id = $2 AND reaction = $3",
        )
        .bind::<DieselUuid, _>(message_id)
        .bind::<DieselUuid, _>(user_id)
        .bind::<Text, _>(reaction)
        .execute(&mut conn)
        .map_err(|e| internal(&e))?;
    } else {
        sql_query(
            "INSERT INTO meet_conversation_reactions (message_id, user_id, reaction)
             VALUES ($1, $2, $3) ON CONFLICT (message_id, user_id, reaction) DO NOTHING",
        )
        .bind::<DieselUuid, _>(message_id)
        .bind::<DieselUuid, _>(user_id)
        .bind::<Text, _>(reaction)
        .execute(&mut conn)
        .map_err(|e| internal(&e))?;
    }
    let row = load_row(&mut conn, conversation_id, message_id)?;
    let reactions: Vec<crate::conversation_types::ReactionResponse> =
        serde_json::from_value(row.reactions).unwrap_or_default();
    Ok(reaction_summaries(&reactions))
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = Int8)]
    c: i64,
}

pub(crate) fn load_row(
    conn: &mut PgConnection,
    conversation_id: Uuid,
    message_id: Uuid,
) -> Result<MessageRow, ConversationError> {
    sql_query(format!(
        "{} WHERE m.id = $1 AND m.conversation_id = $2",
        message_select()
    ))
    .bind::<DieselUuid, _>(message_id)
    .bind::<DieselUuid, _>(conversation_id)
    .get_result(conn)
    .optional()
    .map_err(|e| internal(&e))?
    .ok_or(ConversationError::UnknownMessage)
}
