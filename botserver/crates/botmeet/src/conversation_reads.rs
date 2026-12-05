//! Read markers and thread following for meet rooms (#3149).
//!
//! Unread is derived, not stored: "messages newer than my `last_read_at` from
//! someone else". A marker is per conversation and per user, so two users in
//! the same room keep independent badges. Thread follow/mute is per root.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Bool, Int8, Timestamptz, Uuid as DieselUuid};
use uuid::Uuid;

use crate::conversation_errors::ConversationError;
use crate::conversation_store::DbPool;

fn internal(error: &impl std::fmt::Display) -> ConversationError {
    log::error!("meet reads: storage failure: {error}");
    ConversationError::Internal
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = Int8)]
    c: i64,
}

#[derive(diesel::QueryableByName)]
struct FollowRow {
    #[diesel(sql_type = DieselUuid)]
    thread_root_id: Uuid,
    #[diesel(sql_type = Bool)]
    muted: bool,
}

/// Marks the room read up to `at` (default: now). Never moves the marker
/// backwards, so a late request cannot resurrect a cleared badge.
pub async fn mark_read(
    pool: &DbPool,
    conversation_id: Uuid,
    user_id: Uuid,
    at: Option<DateTime<Utc>>,
) -> Result<DateTime<Utc>, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let at = at.unwrap_or_else(Utc::now);
    #[derive(diesel::QueryableByName)]
    struct ReadRow {
        #[diesel(sql_type = Timestamptz)]
        last_read_at: DateTime<Utc>,
    }
    let row = sql_query(
        "INSERT INTO meet_conversation_reads (conversation_id, user_id, last_read_at)
         VALUES ($1, $2, $3)
         ON CONFLICT (conversation_id, user_id) DO UPDATE
         SET last_read_at = GREATEST(meet_conversation_reads.last_read_at, EXCLUDED.last_read_at)
         RETURNING last_read_at",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<Timestamptz, _>(at)
    .get_result::<ReadRow>(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(row.last_read_at)
}

/// Messages newer than the caller's marker, written by someone else.
pub async fn unread_count(
    pool: &DbPool,
    conversation_id: Uuid,
    user_id: Uuid,
) -> Result<i64, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let count = sql_query(
        "SELECT COUNT(*)::bigint AS c FROM meet_conversation_messages m
         LEFT JOIN meet_conversation_reads r
           ON r.conversation_id = m.conversation_id AND r.user_id = $2
         WHERE m.conversation_id = $1
           AND m.is_deleted = FALSE
           AND (m.sender_id IS NULL OR m.sender_id <> $2)
           AND (r.last_read_at IS NULL OR m.created_at > r.last_read_at)",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .get_result::<CountRow>(&mut conn)
    .map_err(|e| internal(&e))?
    .c;
    Ok(count)
}

/// Stores the caller's follow/mute choice for one thread root.
pub async fn set_thread_follow(
    pool: &DbPool,
    conversation_id: Uuid,
    thread_root_id: Uuid,
    user_id: Uuid,
    muted: bool,
) -> Result<(), ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let root_exists: i64 = sql_query(
        "SELECT COUNT(*)::bigint AS c FROM meet_conversation_messages
         WHERE id = $1 AND conversation_id = $2 AND thread_root_id IS NULL",
    )
    .bind::<DieselUuid, _>(thread_root_id)
    .bind::<DieselUuid, _>(conversation_id)
    .get_result::<CountRow>(&mut conn)
    .map_err(|e| internal(&e))?
    .c;
    if root_exists == 0 {
        return Err(ConversationError::UnknownParentMessage);
    }
    sql_query(
        "INSERT INTO meet_thread_follows (conversation_id, user_id, thread_root_id, muted)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (conversation_id, user_id, thread_root_id)
         DO UPDATE SET muted = EXCLUDED.muted",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<DieselUuid, _>(thread_root_id)
    .bind::<Bool, _>(muted)
    .execute(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(())
}

/// The caller's muted thread roots in a room.
pub async fn muted_thread_roots(
    pool: &DbPool,
    conversation_id: Uuid,
    user_id: Uuid,
) -> Result<Vec<Uuid>, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    let rows: Vec<FollowRow> = sql_query(
        "SELECT thread_root_id, muted FROM meet_thread_follows
         WHERE conversation_id = $1 AND user_id = $2 AND muted = TRUE",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .get_results(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(rows
        .into_iter()
        .filter(|row| row.muted)
        .map(|row| row.thread_root_id)
        .collect())
}

/// Parses an ISO-8601 timestamp from a query string. `None` means "not given".
pub fn parse_optional_at(raw: Option<&str>) -> Result<Option<DateTime<Utc>>, ConversationError> {
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(None),
        Some(value) => DateTime::parse_from_rfc3339(value)
            .map(|at| Some(at.with_timezone(&Utc)))
            .map_err(|_| ConversationError::InvalidTimestamp),
    }
}
