//! Writes for room calls (#3151): start, join, leave, end.
//!
//! One room hosts one active call. `start` takes a transaction-scoped advisory
//! lock on the conversation, checks for an active call and only then inserts,
//! so two simultaneous starts cannot both win. The partial unique index in
//! `schema` makes the same guarantee structural where the database is clean.

use chrono::Utc;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Int4, Nullable, Text, Timestamptz, Uuid as DieselUuid};
use uuid::Uuid;

use crate::conversation_errors::ConversationError;
use crate::conversation_store::DbPool;

use super::store::{active_call_id, internal, load, CountRow, PresentRow};
use super::types::{start_outcome, CallDetail, CallRole, JoinPolicy};

/// Driver failures become the typed `internal` error so the call transaction
/// can express a domain refusal (a second active call) with `?`.
impl From<diesel::result::Error> for ConversationError {
    fn from(error: diesel::result::Error) -> Self {
        internal(error)
    }
}

/// Starts a call, refusing a second one in the same room.
pub async fn start(
    pool: &DbPool,
    conversation_id: Uuid,
    channel_id: Option<Uuid>,
    host_id: Uuid,
    call_type: &str,
    policy: JoinPolicy,
    max_participants: i32,
) -> Result<CallDetail, ConversationError> {
    let call_id = Uuid::new_v4();
    let now = Utc::now();
    let call_type = call_type.to_string();
    let policy = policy.as_str().to_string();
    let lock_key = conversation_id.to_string();
    let mut conn = pool.get().map_err(internal)?;

    conn.transaction::<Uuid, ConversationError, _>(|conn| {
        // Serialises concurrent starts of the same room for this transaction.
        sql_query("SELECT pg_advisory_xact_lock(hashtext($1)::bigint)")
            .bind::<Text, _>(&lock_key)
            .execute(conn)?;
        let active = active_call_id(conn, conversation_id)?;
        start_outcome(active)?;
        sql_query(
            "INSERT INTO meet_conversation_calls
                (id, conversation_id, channel_id, call_type, status, started_by, participants, started_at)
             VALUES ($1, $2, $3, $4, 'active', $5, '[]'::jsonb, $6)",
        )
        .bind::<DieselUuid, _>(call_id)
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<Nullable<DieselUuid>, _>(channel_id)
        .bind::<Text, _>(&call_type)
        .bind::<DieselUuid, _>(host_id)
        .bind::<Timestamptz, _>(now)
        .execute(conn)?;
        sql_query(
            "INSERT INTO meet_call_spaces
                (call_id, conversation_id, channel_id, host_id, join_policy, max_participants, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (call_id) DO NOTHING",
        )
        .bind::<DieselUuid, _>(call_id)
        .bind::<DieselUuid, _>(conversation_id)
        .bind::<Nullable<DieselUuid>, _>(channel_id)
        .bind::<DieselUuid, _>(host_id)
        .bind::<Text, _>(&policy)
        .bind::<Int4, _>(max_participants)
        .bind::<Timestamptz, _>(now)
        .execute(conn)?;
        Ok(call_id)
    })?;
    drop(conn);

    load(pool, conversation_id, call_id)
        .await?
        .ok_or(ConversationError::NoActiveCall)
}

#[derive(QueryableByName)]
struct LimitRow {
    #[diesel(sql_type = Int4)]
    max_participants: i32,
}

/// Adds the caller to the call, refusing beyond the participant limit.
pub async fn join(
    pool: &DbPool,
    conversation_id: Uuid,
    call_id: Uuid,
    user_id: Uuid,
    role: CallRole,
) -> Result<CallDetail, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    let limit: i32 = sql_query(
        "SELECT COALESCE(s.max_participants, 50) AS max_participants
           FROM meet_conversation_calls c
           LEFT JOIN meet_call_spaces s ON s.call_id = c.id
          WHERE c.id = $1 AND c.conversation_id = $2 AND c.status = 'active'",
    )
    .bind::<DieselUuid, _>(call_id)
    .bind::<DieselUuid, _>(conversation_id)
    .get_result::<LimitRow>(&mut conn)
    .optional()
    .map_err(internal)?
    .map(|row| row.max_participants)
    .ok_or(ConversationError::NoActiveCall)?;

    let already_joined: bool = sql_query(
        "SELECT EXISTS(SELECT 1 FROM meet_call_participants
          WHERE call_id = $1 AND user_id = $2 AND status = 'joined') AS present",
    )
    .bind::<DieselUuid, _>(call_id)
    .bind::<DieselUuid, _>(user_id)
    .get_result::<PresentRow>(&mut conn)
    .map(|row| row.present)
    .unwrap_or(false);

    if !already_joined {
        let joined: i64 = sql_query(
            "SELECT COUNT(*)::bigint AS count FROM meet_call_participants
              WHERE call_id = $1 AND status = 'joined'",
        )
        .bind::<DieselUuid, _>(call_id)
        .get_result::<CountRow>(&mut conn)
        .map(|row| row.count)
        .unwrap_or(0);
        if joined >= i64::from(limit.max(1)) {
            return Err(ConversationError::CallFull);
        }
    }

    sql_query(
        "INSERT INTO meet_call_participants
            (call_id, conversation_id, user_id, role, status, joined_at)
         VALUES ($1, $2, $3, $4, 'joined', NOW())
         ON CONFLICT (call_id, user_id)
         DO UPDATE SET status = 'joined', role = EXCLUDED.role, left_at = NULL",
    )
    .bind::<DieselUuid, _>(call_id)
    .bind::<DieselUuid, _>(conversation_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<Text, _>(role.as_str())
    .execute(&mut conn)
    .map_err(internal)?;
    drop(conn);

    load(pool, conversation_id, call_id)
        .await?
        .ok_or(ConversationError::NoActiveCall)
}

/// Marks the caller's participation as left; the call ends with its last
/// participant so a room never keeps a zombie "active" call.
pub async fn leave(
    pool: &DbPool,
    conversation_id: Uuid,
    call_id: Uuid,
    user_id: Uuid,
) -> Result<(), ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    let updated = sql_query(
        "UPDATE meet_call_participants SET status = 'left', left_at = NOW()
          WHERE call_id = $1 AND user_id = $2 AND status = 'joined'",
    )
    .bind::<DieselUuid, _>(call_id)
    .bind::<DieselUuid, _>(user_id)
    .execute(&mut conn)
    .map_err(internal)?;
    if updated == 0 {
        return Err(ConversationError::NotInCall);
    }
    let remaining: i64 = sql_query(
        "SELECT COUNT(*)::bigint AS count FROM meet_call_participants
          WHERE call_id = $1 AND status = 'joined'",
    )
    .bind::<DieselUuid, _>(call_id)
    .get_result::<CountRow>(&mut conn)
    .map(|row| row.count)
    .unwrap_or(0);
    if remaining == 0 {
        end_with_conn(&mut conn, conversation_id, call_id)?;
    }
    Ok(())
}

/// Host ends the call for everyone. The room and its history stay.
pub async fn end(
    pool: &DbPool,
    conversation_id: Uuid,
    call_id: Uuid,
) -> Result<(), ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    end_with_conn(&mut conn, conversation_id, call_id)
}

fn end_with_conn(
    conn: &mut PgConnection,
    conversation_id: Uuid,
    call_id: Uuid,
) -> Result<(), ConversationError> {
    let ended = sql_query(
        "UPDATE meet_conversation_calls SET status = 'ended', ended_at = NOW()
          WHERE id = $1 AND conversation_id = $2 AND status = 'active'",
    )
    .bind::<DieselUuid, _>(call_id)
    .bind::<DieselUuid, _>(conversation_id)
    .execute(conn)
    .map_err(internal)?;
    if ended == 0 {
        return Err(ConversationError::NoActiveCall);
    }
    sql_query(
        "UPDATE meet_call_participants SET status = 'left', left_at = NOW()
          WHERE call_id = $1 AND status = 'joined'",
    )
    .bind::<DieselUuid, _>(call_id)
    .execute(conn)
    .map_err(internal)?;
    sql_query("UPDATE meet_conversation_calls SET is_recording = FALSE WHERE id = $1")
        .bind::<DieselUuid, _>(call_id)
        .execute(conn)
        .map_err(internal)?;
    Ok(())
}

/// Active call of the room, if there is one.
pub async fn active(
    pool: &DbPool,
    conversation_id: Uuid,
) -> Result<Option<CallDetail>, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    let active = active_call_id(&mut conn, conversation_id).map_err(internal)?;
    drop(conn);
    match active {
        Some(call_id) => load(pool, conversation_id, call_id).await,
        None => Ok(None),
    }
}
