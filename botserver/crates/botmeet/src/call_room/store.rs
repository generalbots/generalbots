//! Read-side persistence for room calls (#3151).
//!
//! Shared row shapes, the call header used for access decisions and the full
//! call view (participants, recording, lobby size). Writing lives in
//! `store_lifecycle`; the finished-call listing in `store_history`.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Int4, Int8, Nullable, Text, Timestamptz, Uuid as DieselUuid};
use uuid::Uuid;

use crate::conversation_errors::ConversationError;
use crate::conversation_store::DbPool;

use super::types::{CallDetail, CallParticipantView, CallRecordingView, JoinPolicy};

pub use super::store_history::history;
pub use super::store_lifecycle::{active, end, join, leave, start};

pub(crate) fn internal(error: impl std::fmt::Display) -> ConversationError {
    log::error!("meet calls: {error}");
    ConversationError::Internal
}

#[derive(QueryableByName)]
pub(crate) struct CallIdRow {
    #[diesel(sql_type = DieselUuid)]
    pub id: Uuid,
}

#[derive(QueryableByName)]
struct CallRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    conversation_id: Uuid,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    channel_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    call_type: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    host_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    join_policy: String,
    #[diesel(sql_type = Int4)]
    max_participants: i32,
    #[diesel(sql_type = Timestamptz)]
    started_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    ended_at: Option<DateTime<Utc>>,
}

#[derive(QueryableByName)]
struct ParticipantRow {
    #[diesel(sql_type = DieselUuid)]
    user_id: Uuid,
    #[diesel(sql_type = Text)]
    role: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Timestamptz)]
    joined_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
pub(crate) struct RecordingRow {
    #[diesel(sql_type = DieselUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Text)]
    pub status: String,
    #[diesel(sql_type = DieselUuid)]
    pub consent_by: Uuid,
    #[diesel(sql_type = Timestamptz)]
    pub started_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub stopped_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Text>)]
    pub artifact_key: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub transcript_key: Option<String>,
    #[diesel(sql_type = Text)]
    pub transcript_status: String,
}

impl From<RecordingRow> for CallRecordingView {
    fn from(row: RecordingRow) -> Self {
        Self {
            id: row.id,
            status: row.status,
            consent_by: row.consent_by,
            started_at: row.started_at,
            stopped_at: row.stopped_at,
            artifact_key: row.artifact_key,
            transcript_artifact: row.transcript_key,
            transcript_status: row.transcript_status,
        }
    }
}

#[derive(QueryableByName)]
pub(crate) struct CountRow {
    #[diesel(sql_type = Int8)]
    pub count: i64,
}

#[derive(QueryableByName)]
pub(crate) struct PresentRow {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    pub present: bool,
}

/// Call header used by role and admission decisions (no participants).
#[derive(Debug, Clone, Copy)]
pub struct CallAccess {
    pub call_id: Uuid,
    pub host_id: Uuid,
    pub active: bool,
    pub policy: JoinPolicy,
    pub max_participants: i32,
}

#[derive(QueryableByName)]
struct AccessRow {
    #[diesel(sql_type = DieselUuid)]
    call_id: Uuid,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    host_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Text)]
    join_policy: String,
    #[diesel(sql_type = Int4)]
    max_participants: i32,
}

pub async fn access(
    pool: &DbPool,
    conversation_id: Uuid,
    call_id: Uuid,
) -> Result<Option<CallAccess>, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    let row = sql_query(
        "SELECT c.id AS call_id, COALESCE(s.host_id, c.started_by) AS host_id, c.status,
                COALESCE(s.join_policy, 'open') AS join_policy,
                COALESCE(s.max_participants, 50) AS max_participants
           FROM meet_conversation_calls c
           LEFT JOIN meet_call_spaces s ON s.call_id = c.id
          WHERE c.id = $1 AND c.conversation_id = $2",
    )
    .bind::<DieselUuid, _>(call_id)
    .bind::<DieselUuid, _>(conversation_id)
    .get_result::<AccessRow>(&mut conn)
    .optional()
    .map_err(internal)?;
    Ok(row.map(|row| CallAccess {
        call_id: row.call_id,
        host_id: row.host_id.unwrap_or(Uuid::nil()),
        active: row.status == "active",
        policy: JoinPolicy::parse(Some(&row.join_policy)).unwrap_or(JoinPolicy::Open),
        max_participants: row.max_participants,
    }))
}

pub(crate) const CALL_SELECT: &str = "SELECT c.id, c.conversation_id, c.channel_id, c.call_type, c.status,
       COALESCE(s.host_id, c.started_by) AS host_id,
       COALESCE(s.join_policy, 'open') AS join_policy,
       COALESCE(s.max_participants, 50) AS max_participants,
       c.started_at, c.ended_at
  FROM meet_conversation_calls c
  LEFT JOIN meet_call_spaces s ON s.call_id = c.id
 WHERE c.id = $1 AND c.conversation_id = $2";

/// The id of the room's active call, if any.
pub(crate) fn active_call_id(conn: &mut PgConnection, room: Uuid) -> QueryResult<Option<Uuid>> {
    sql_query(
        "SELECT id FROM meet_conversation_calls
          WHERE conversation_id = $1 AND status = 'active'
          ORDER BY started_at DESC LIMIT 1",
    )
    .bind::<DieselUuid, _>(room)
    .get_result::<CallIdRow>(conn)
    .optional()
    .map(|row| row.map(|row| row.id))
}

/// Full call view: header, participants, latest recording, lobby size.
pub async fn load(
    pool: &DbPool,
    conversation_id: Uuid,
    call_id: Uuid,
) -> Result<Option<CallDetail>, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    let Some(row) = sql_query(CALL_SELECT)
        .bind::<DieselUuid, _>(call_id)
        .bind::<DieselUuid, _>(conversation_id)
        .get_result::<CallRow>(&mut conn)
        .optional()
        .map_err(internal)?
    else {
        return Ok(None);
    };
    let participants: Vec<ParticipantRow> = sql_query(
        "SELECT user_id, role, status, joined_at FROM meet_call_participants
          WHERE call_id = $1 ORDER BY joined_at",
    )
    .bind::<DieselUuid, _>(call_id)
    .get_results(&mut conn)
    .map_err(internal)?;
    let recording = load_recording(&mut conn, call_id)?;
    let waiting_count: i64 = sql_query(
        "SELECT COUNT(*)::bigint AS count FROM meet_call_waiting
          WHERE call_id = $1 AND status = 'waiting'",
    )
    .bind::<DieselUuid, _>(call_id)
    .get_result::<CountRow>(&mut conn)
    .map(|row| row.count)
    .unwrap_or(0);

    Ok(Some(CallDetail {
        id: row.id,
        conversation_id: row.conversation_id,
        channel_id: row.channel_id,
        call_type: row.call_type,
        status: row.status,
        host_id: row.host_id.unwrap_or(Uuid::nil()),
        join_policy: row.join_policy,
        max_participants: row.max_participants,
        started_at: row.started_at,
        ended_at: row.ended_at,
        duration_seconds: row.ended_at.map(|end| (end - row.started_at).num_seconds()),
        participants: participants
            .into_iter()
            .map(|participant| CallParticipantView {
                user_id: participant.user_id,
                role: participant.role,
                status: participant.status,
                joined_at: participant.joined_at,
            })
            .collect(),
        recording,
        waiting_count: waiting_count.max(0) as i32,
    }))
}

pub(crate) fn load_recording(
    conn: &mut PgConnection,
    call_id: Uuid,
) -> Result<Option<CallRecordingView>, ConversationError> {
    let latest = sql_query(
        "SELECT id FROM meet_call_recordings WHERE call_id = $1
          ORDER BY started_at DESC LIMIT 1",
    )
    .bind::<DieselUuid, _>(call_id)
    .get_result::<CallIdRow>(conn)
    .optional()
    .map_err(internal)?;
    let Some(latest) = latest else {
        return Ok(None);
    };
    let row = sql_query(
        "SELECT id, status, consent_by, started_at, stopped_at, artifact_key,
                transcript_key, transcript_status
           FROM meet_call_recordings WHERE id = $1",
    )
    .bind::<DieselUuid, _>(latest.id)
    .get_result::<RecordingRow>(conn)
    .optional()
    .map_err(internal)?;
    Ok(row.map(CallRecordingView::from))
}
