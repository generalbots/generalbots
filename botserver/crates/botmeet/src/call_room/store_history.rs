//! Finished-call listing for a room (#3151).

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Int8, Nullable, Text, Timestamptz, Uuid as DieselUuid};
use uuid::Uuid;

use crate::conversation_errors::ConversationError;
use crate::conversation_store::DbPool;

use super::store::internal;
use super::types::CallHistoryItem;

#[derive(QueryableByName)]
struct HistoryRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    call_type: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Nullable<DieselUuid>)]
    host_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    join_policy: String,
    #[diesel(sql_type = Timestamptz)]
    started_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    ended_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Int8)]
    participant_count: i64,
    #[diesel(sql_type = Nullable<Text>)]
    recording_key: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    transcript_key: Option<String>,
}

/// Past calls of the room, newest first, with duration and artifact links.
pub async fn history(
    pool: &DbPool,
    conversation_id: Uuid,
) -> Result<Vec<CallHistoryItem>, ConversationError> {
    let mut conn = pool.get().map_err(internal)?;
    let rows: Vec<HistoryRow> = sql_query(
        "SELECT c.id, c.call_type, c.status, COALESCE(s.host_id, c.started_by) AS host_id,
                COALESCE(s.join_policy, 'open') AS join_policy,
                c.started_at, c.ended_at,
                (SELECT COUNT(*)::bigint FROM meet_call_participants p
                  WHERE p.call_id = c.id) AS participant_count,
                (SELECT r.artifact_key FROM meet_call_recordings r
                  WHERE r.call_id = c.id AND r.artifact_key IS NOT NULL
                  ORDER BY r.started_at DESC LIMIT 1) AS recording_key,
                (SELECT r.transcript_key FROM meet_call_recordings r
                  WHERE r.call_id = c.id AND r.transcript_key IS NOT NULL
                  ORDER BY r.started_at DESC LIMIT 1) AS transcript_key
           FROM meet_conversation_calls c
           LEFT JOIN meet_call_spaces s ON s.call_id = c.id
          WHERE c.conversation_id = $1 AND c.status <> 'active'
          ORDER BY c.started_at DESC LIMIT 50",
    )
    .bind::<DieselUuid, _>(conversation_id)
    .get_results(&mut conn)
    .map_err(internal)?;

    Ok(rows
        .into_iter()
        .map(|row| CallHistoryItem {
            id: row.id,
            call_type: row.call_type,
            status: row.status,
            host_id: row.host_id.unwrap_or(Uuid::nil()),
            join_policy: row.join_policy,
            started_at: row.started_at,
            ended_at: row.ended_at,
            duration_seconds: row.ended_at.map(|end| (end - row.started_at).num_seconds()),
            participant_count: row.participant_count.max(0),
            recording_key: row.recording_key,
            transcript_key: row.transcript_key,
        })
        .collect())
}
