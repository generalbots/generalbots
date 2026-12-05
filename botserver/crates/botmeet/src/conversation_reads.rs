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
use crate::conversation_types::ReadStateResponse;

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

/// A read marker never moves backwards, whatever a delayed request asks for.
/// This is the rule the SQL `GREATEST(...)` also enforces under a race.
pub fn advance_marker(
    previous: Option<DateTime<Utc>>,
    requested: DateTime<Utc>,
) -> DateTime<Utc> {
    match previous {
        Some(previous) if previous > requested => previous,
        _ => requested,
    }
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
    let requested = at.unwrap_or_else(Utc::now);
    let previous = read_marker(&mut conn, conversation_id, user_id)?;
    let at = advance_marker(previous, requested);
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
    crate::conversation_notifications::mark_conversation_read(
        &mut conn,
        conversation_id,
        user_id,
        row.last_read_at,
    )?;
    Ok(row.last_read_at)
}

fn read_marker(
    conn: &mut diesel::PgConnection,
    conversation_id: Uuid,
    user_id: Uuid,
) -> Result<Option<DateTime<Utc>>, ConversationError> {
    #[derive(diesel::QueryableByName)]
    struct MarkerRow {
        #[diesel(sql_type = Timestamptz)]
        last_read_at: DateTime<Utc>,
    }
    sql_query(
        "SELECT last_read_at FROM meet_conversation_reads
         WHERE conversation_id = $1 AND user_id = $2",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .get_result::<MarkerRow>(conn)
    .optional()
    .map(|row| row.map(|row| row.last_read_at))
    .map_err(|e| internal(&e))
}

/// The caller's read marker in one room, used by the thread badges.
pub async fn last_read_at(
    pool: &DbPool,
    conversation_id: Uuid,
    user_id: Uuid,
) -> Result<Option<DateTime<Utc>>, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    read_marker(&mut conn, conversation_id, user_id)
}

/// Bounded read state for one room and one user: the stored marker, the unread
/// and mention counts and the first message the caller has not read.
///
/// This is derived from the same marker the room list uses, so a reload or a
/// second device sees exactly the same numbers.
pub async fn read_state(
    pool: &DbPool,
    conversation_id: Uuid,
    user_id: Uuid,
) -> Result<ReadStateResponse, ConversationError> {
    let mut conn = pool.get().map_err(|e| internal(&e))?;
    #[derive(diesel::QueryableByName)]
    struct StateRow {
        #[diesel(sql_type = diesel::sql_types::Nullable<Timestamptz>)]
        last_read_at: Option<DateTime<Utc>>,
        #[diesel(sql_type = Int8)]
        unread_count: i64,
        #[diesel(sql_type = Int8)]
        mention_count: i64,
        #[diesel(sql_type = diesel::sql_types::Nullable<DieselUuid>)]
        first_unread_message_id: Option<Uuid>,
    }
    let row = sql_query(
        "SELECT r.last_read_at,
            (SELECT COUNT(*)::bigint FROM meet_conversation_messages m
                WHERE m.conversation_id = $1 AND m.is_deleted = FALSE
                  AND (m.sender_id IS NULL OR m.sender_id <> $2)
                  AND (r.last_read_at IS NULL OR m.created_at > r.last_read_at)
            ) AS unread_count,
            (SELECT COUNT(*)::bigint FROM meet_mentions n
                WHERE n.conversation_id = $1 AND n.user_id = $2
                  AND n.read_at IS NULL AND n.kind = 'mention'
            ) AS mention_count,
            (SELECT m.id FROM meet_conversation_messages m
                WHERE m.conversation_id = $1 AND m.is_deleted = FALSE
                  AND (m.sender_id IS NULL OR m.sender_id <> $2)
                  AND (r.last_read_at IS NULL OR m.created_at > r.last_read_at)
                ORDER BY m.created_at ASC LIMIT 1
            ) AS first_unread_message_id
         FROM (SELECT 1) AS one
         LEFT JOIN meet_conversation_reads r
           ON r.conversation_id = $1 AND r.user_id = $2",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .get_result::<StateRow>(&mut conn)
    .map_err(|e| internal(&e))?;
    Ok(ReadStateResponse {
        conversation_id,
        last_read_at: row.last_read_at,
        unread_count: u32::try_from(row.unread_count.max(0)).unwrap_or(u32::MAX),
        mention_count: u32::try_from(row.mention_count.max(0)).unwrap_or(u32::MAX),
        first_unread_message_id: row.first_unread_message_id,
    })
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

#[cfg(test)]
mod tests {
    use super::advance_marker;
    use chrono::{Duration, Utc};

    #[test]
    fn a_read_marker_never_moves_backwards() {
        let now = Utc::now();
        let later = now + Duration::minutes(5);
        let earlier = now - Duration::minutes(5);
        assert_eq!(advance_marker(None, now), now);
        assert_eq!(advance_marker(Some(now), later), later);
        // A delayed "mark read" from another tab cannot clear the badge again.
        assert_eq!(advance_marker(Some(later), earlier), later);
        assert_eq!(advance_marker(Some(earlier), now), now);
    }
}
