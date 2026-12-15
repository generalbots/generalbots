//! Database side of the conversation view (#3232).
//!
//! One query feeds both the list and the detail pane: grouping is computed from
//! the stored rows, never persisted, so an existing mailbox starts threading
//! without a migration and a re-sync can only add messages.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use uuid::Uuid;

use crate::conversation::{build_conversations, is_conversation_id, Conversation, MessageFacts};
use crate::models::DbPool;

/// How many recent messages one conversation scan reads. Threading a message
/// needs its answers, which are newer, so the newest window is the useful one.
pub const CONVERSATION_SCAN_LIMIT: i64 = 500;

/// One stored message with everything grouping and rendering need.
#[derive(Debug, Clone, diesel::QueryableByName)]
pub struct StoredMessage {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub account_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub folder: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
    pub message_id_header: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
    pub in_reply_to: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub subject: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub normalized_subject: String,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub from_address: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub to_addresses: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub body_text: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub body_html: Option<String>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    pub uid: i64,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    pub has_attachments: bool,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    pub is_read: bool,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    pub is_flagged: bool,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub received_at: DateTime<Utc>,
}

impl StoredMessage {
    pub fn facts(&self) -> MessageFacts<'_> {
        MessageFacts {
            id: self.id,
            account_id: self.account_id,
            folder: &self.folder,
            message_id: self.message_id_header.as_deref(),
            in_reply_to: self.in_reply_to.as_deref(),
            references: None,
            subject: &self.subject,
            normalized_subject: &self.normalized_subject,
            from_address: &self.from_address,
            body_text: self.body_text.as_deref(),
            received_at: self.received_at,
            is_read: self.is_read,
            is_flagged: self.is_flagged,
            has_attachments: self.has_attachments,
        }
    }
}

/// One mailbox row for presentation: the address, its label and a stable order.
#[derive(Debug, Clone, diesel::QueryableByName)]
pub struct AccountRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub email: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub display_name: Option<String>,
}

/// The caller's active mailboxes, primary first. The order decides the account
/// colours, so a mailbox keeps its colour across reloads.
pub fn account_rows(pool: &DbPool, user_id: Uuid) -> Result<Vec<AccountRow>, String> {
    let mut conn = pool.get().map_err(|error| format!("DB pool error: {error}"))?;
    diesel::sql_query(
        "SELECT id, email, display_name FROM user_email_accounts \
         WHERE user_id = $1 AND is_active = true \
         ORDER BY is_primary DESC, created_at ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .load::<AccountRow>(&mut conn)
    .map_err(|error| format!("Account query failed: {error}"))
}

/// Recent messages of every mailbox the caller owns, newest first.
pub fn load_user_messages(
    pool: &DbPool,
    user_id: Uuid,
    limit: i64,
) -> Result<Vec<StoredMessage>, String> {
    let mut conn = pool.get().map_err(|error| format!("DB pool error: {error}"))?;
    diesel::sql_query(
        "SELECT m.id, m.account_id, m.folder, m.message_id_header, m.in_reply_to, \
                m.subject, m.normalized_subject, m.from_address, m.to_addresses, \
                m.body_text, m.body_html, m.uid, \
                m.has_attachments, m.is_read, m.is_flagged, m.received_at \
         FROM email_messages m \
         JOIN user_email_accounts a ON a.id = m.account_id \
         WHERE a.user_id = $1 \
         ORDER BY m.received_at DESC LIMIT $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::BigInt, _>(limit.max(1))
    .load::<StoredMessage>(&mut conn)
    .map_err(|error| format!("Conversation query failed: {error}"))
}

/// The caller's conversations, newest first.
pub fn conversations_for_user(
    pool: &DbPool,
    user_id: Uuid,
    limit: i64,
) -> Result<Vec<Conversation>, String> {
    let stored = load_user_messages(pool, user_id, limit)?;
    let facts: Vec<MessageFacts<'_>> = stored.iter().map(StoredMessage::facts).collect();
    Ok(build_conversations(&facts))
}

/// Loads one conversation plus its messages, oldest → newest, scoped to the
/// caller. `None` when the conversation is not theirs.
pub fn conversation_messages(
    pool: &DbPool,
    user_id: Uuid,
    conversation: Uuid,
) -> Result<Option<(Conversation, Vec<StoredMessage>)>, String> {
    let stored = load_user_messages(pool, user_id, CONVERSATION_SCAN_LIMIT)?;
    let facts: Vec<MessageFacts<'_>> = stored.iter().map(StoredMessage::facts).collect();
    let conversations = build_conversations(&facts);
    let Some(summary) = conversations
        .into_iter()
        .find(|candidate| candidate.id == conversation)
    else {
        return Ok(None);
    };
    let mut messages: Vec<StoredMessage> = stored
        .into_iter()
        .filter(|message| summary.message_ids.contains(&message.id))
        .collect();
    messages.sort_by(|left, right| {
        (left.received_at, left.id).cmp(&(right.received_at, right.id))
    });
    Ok(Some((summary, messages)))
}

/// Resolves a conversation whose root subject matches `subject`. Kept for the
/// old `/thread/{normalised-subject}` links; the conversation id is the
/// canonical address.
pub fn conversation_by_subject(
    pool: &DbPool,
    user_id: Uuid,
    subject: &str,
) -> Result<Option<(Conversation, Vec<StoredMessage>)>, String> {
    let wanted = crate::conversation::normalize_subject(subject).to_ascii_lowercase();
    let conversations = conversations_for_user(pool, user_id, CONVERSATION_SCAN_LIMIT)?;
    let Some(summary) = conversations
        .into_iter()
        .find(|candidate| candidate.subject.to_ascii_lowercase() == wanted)
    else {
        return Ok(None);
    };
    conversation_messages(pool, user_id, summary.id)
}

/// Marks every message of a conversation read. Opening a conversation is a
/// read: the pane and the list must not disagree about it.
pub fn mark_conversation_read(pool: &DbPool, conversation: &Conversation) -> Result<(), String> {
    if conversation.message_ids.is_empty() {
        return Ok(());
    }
    let mut conn = pool.get().map_err(|error| format!("DB pool error: {error}"))?;
    diesel::sql_query(
        "UPDATE email_messages SET is_read = true \
         WHERE id = ANY($1) AND account_id = $2",
    )
    .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(&conversation.message_ids)
    .bind::<diesel::sql_types::Uuid, _>(conversation.account_id)
    .execute(&mut conn)
    .map(|_| ())
    .map_err(|error| format!("Failed to mark the conversation read: {error}"))
}

/// Expands a mixed id list into message ids for the bulk endpoints.
///
/// Thread actions are conversation-wide by contract: an id that came from a
/// conversation row (a `UUIDv5` thread id) expands to every message of it, so
/// *archive* can never leave half a conversation behind. Ids that name one
/// message (search results, the flat views) stay as they are.
pub fn expand_message_ids(
    pool: &DbPool,
    user_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, String> {
    if !ids.iter().any(|id| is_conversation_id(*id)) {
        return Ok(ids.to_vec());
    }

    let stored = load_user_messages(pool, user_id, CONVERSATION_SCAN_LIMIT)?;
    let facts: Vec<MessageFacts<'_>> = stored.iter().map(StoredMessage::facts).collect();
    let conversations = build_conversations(&facts);

    let mut expanded: Vec<Uuid> = Vec::new();
    for id in ids {
        if !is_conversation_id(*id) {
            expanded.push(*id);
            continue;
        }
        match conversations
            .iter()
            .find(|candidate| candidate.id == *id)
        {
            Some(conversation) => expanded.extend(conversation.message_ids.iter().copied()),
            None => log::warn!("Conversation {id} not found in the caller's mailboxes"),
        }
    }
    expanded.sort_unstable();
    expanded.dedup();
    Ok(expanded)
}

/// Expands conversation ids and keeps only the messages the caller owns, so a
/// bulk action can never touch another mailbox even with a guessed id.
pub fn owned_message_ids(
    pool: &DbPool,
    user_id: Uuid,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, String> {
    let expanded = expand_message_ids(pool, user_id, ids)?;
    if expanded.is_empty() {
        return Ok(expanded);
    }
    let mut conn = pool.get().map_err(|error| format!("DB pool error: {error}"))?;
    #[derive(diesel::QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    let owned: Vec<IdRow> = diesel::sql_query(
        "SELECT m.id FROM email_messages m \
         JOIN user_email_accounts a ON a.id = m.account_id \
         WHERE m.id = ANY($1) AND a.user_id = $2",
    )
    .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(&expanded)
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .load(&mut conn)
    .map_err(|error| format!("Failed to scope the bulk update: {error}"))?;
    Ok(owned.into_iter().map(|row| row.id).collect())
}

/// One category applied to one message (#3482). Rendering and filtering read
/// this list; labels never move a message between folders.
#[derive(Debug, Clone)]
pub struct LabelAssignment {
    pub message_id: Uuid,
    pub name: String,
    pub color: String,
}

/// Every category of the caller applied to any of their messages, in
/// alphabetical order so a row's chips are stable across reloads.
pub fn label_assignments(pool: &DbPool, user_id: Uuid) -> Result<Vec<LabelAssignment>, String> {
    let mut conn = pool.get().map_err(|error| format!("DB pool error: {error}"))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Varchar)]
        email_message_id: String,
        #[diesel(sql_type = diesel::sql_types::Varchar)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
        color: Option<String>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT a.email_message_id, l.name, l.color \
         FROM email_label_assignments a \
         JOIN email_labels l ON l.id = a.label_id \
         WHERE l.user_id = $1 \
         ORDER BY l.name ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .load(&mut conn)
    .map_err(|error| format!("Label assignment query failed: {error}"))?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            Uuid::parse_str(&row.email_message_id)
                .ok()
                .map(|message_id| LabelAssignment {
                    message_id,
                    name: row.name,
                    color: row.color.unwrap_or_default(),
                })
        })
        .collect())
}
