//! Read side of meet messaging (#3149): channel page, thread panel, the
//! grouping feed and scoped search. Split from `conversation_messages` so both
//! files stay small; the row mapping and SQL prefix are shared.

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Bool, Int8, Nullable, Text, Timestamptz, Uuid as DieselUuid};
use uuid::Uuid;

use crate::conversation_errors::ConversationError;
use crate::conversation_messages::{
    internal, message_select, row_to_response, MessageRow, CHANNEL_PAGE_LIMIT, THREAD_PAGE_LIMIT,
};
use crate::conversation_search::{SearchFilters, SEARCH_SCOPE_SQL};
use crate::conversation_store::DbPool;
use crate::conversation_types::MessageResponse;

/// Channel view: roots only, newest page first, then chronological.
pub async fn list_channel_messages(
    pool: &DbPool,
    conversation_id: Uuid,
) -> Result<Vec<MessageResponse>, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let mut rows: Vec<MessageRow> = sql_query(format!(
        "{} WHERE m.conversation_id = $1 AND m.thread_root_id IS NULL \
         ORDER BY m.created_at DESC LIMIT $2",
        message_select()
    ))
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<Int8, _>(CHANNEL_PAGE_LIMIT)
    .get_results(&mut conn)
    .map_err(|e| internal(&e))?;
    rows.reverse();
    Ok(rows
        .into_iter()
        .map(|row| row_to_response(row, conversation_id))
        .collect())
}

/// Thread panel: the replies of one root, oldest first, tombstones included.
pub async fn list_thread_messages(
    pool: &DbPool,
    conversation_id: Uuid,
    thread_root_id: Uuid,
) -> Result<Vec<MessageResponse>, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let rows: Vec<MessageRow> = sql_query(format!(
        "{} WHERE m.conversation_id = $1 AND (m.thread_root_id = $2 OR m.id = $2) \
         ORDER BY m.created_at ASC LIMIT $3",
        message_select()
    ))
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(thread_root_id)
    .bind::<Int8, _>(THREAD_PAGE_LIMIT)
    .get_results(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(rows
        .into_iter()
        .map(|row| row_to_response(row, conversation_id))
        .collect())
}

/// Every visible message of the room, for thread grouping. Kept separate from
/// the paged views so `group_threads` can count replies exactly.
pub async fn list_messages_for_grouping(
    pool: &DbPool,
    conversation_id: Uuid,
) -> Result<Vec<MessageResponse>, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let rows: Vec<MessageRow> = sql_query(format!(
        "{} WHERE m.conversation_id = $1 ORDER BY m.created_at ASC LIMIT $2",
        message_select()
    ))
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<Int8, _>(THREAD_PAGE_LIMIT)
    .get_results(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(rows
        .into_iter()
        .map(|row| row_to_response(row, conversation_id))
        .collect())
}

pub async fn search_messages(
    pool: &DbPool,
    conversation_id: Uuid,
    filters: &SearchFilters,
) -> Result<Vec<MessageResponse>, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let rows: Vec<MessageRow> = sql_query(format!(
        "{} WHERE {SEARCH_SCOPE_SQL} ORDER BY m.created_at DESC LIMIT $7 OFFSET $8",
        message_select()
    ))
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<Text, _>(&filters.pattern)
    .bind::<Nullable<DieselUuid>, _>(filters.author)
    .bind::<Nullable<Timestamptz>, _>(filters.from)
    .bind::<Nullable<Timestamptz>, _>(filters.to)
    .bind::<Nullable<Bool>, _>(filters.has_attachment)
    .bind::<Int8, _>(filters.limit)
    .bind::<Int8, _>(filters.offset)
    .get_results(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(rows
        .into_iter()
        .map(|row| row_to_response(row, conversation_id))
        .collect())
}
