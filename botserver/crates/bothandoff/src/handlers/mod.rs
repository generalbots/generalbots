//! Handoff handlers, split by responsibility (AGENTS.md 450-line rule).
//!
//! #3438 — the console was inert because the handlers only listed rows and
//! deleted queue entries on transfer. The flow is now explicit:
//! queue → claim/assign (persisted) → conversation (decrypted messages) →
//! resolve (transcript + CSAT), with a 401 instead of a silent nil tenant.

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use diesel::sql_types::{BigInt, Jsonb, Nullable, Numeric, Text, Timestamptz, Uuid as SqlUuid};
use diesel::{OptionalExtension, QueryableByName, RunQueryDsl};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::Actor;
use crate::db;
use crate::storage::ensure_schema_sync;

mod agents;
mod analytics;
mod conversation;
mod fixture;
mod queue;
mod transcripts;
mod transfer;

pub use agents::{create_agent, ensure_self_agent, list_agents};
pub use analytics::{
    get_analytics, get_sla, list_channels, list_csat, list_deflection, rate_session,
};
pub use conversation::{list_messages, post_message};
pub use fixture::seed_fixture;
pub use queue::{claim_item, resolve_item};
pub(crate) use queue::list_queue;
pub use transcripts::{get_transcript, list_transcripts};
pub use transfer::transfer_item;

pub(crate) type ApiError = (StatusCode, String);

pub(crate) fn api_error(status: StatusCode, message: impl Into<String>) -> ApiError {
    (status, message.into())
}

/// A queue row with everything the console renders.
#[derive(Debug, Clone, QueryableByName)]
pub(crate) struct QueueRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub session_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub user_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub bot_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    pub user_name: String,
    #[diesel(sql_type = Text)]
    pub channel: String,
    #[diesel(sql_type = Text)]
    pub priority: String,
    #[diesel(sql_type = Text)]
    pub status: String,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub agent_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    pub agent_name: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub agent_status: Option<String>,
    #[diesel(sql_type = Text)]
    pub topic: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub reason: Option<String>,
    #[diesel(sql_type = Timestamptz)]
    pub waiting_since: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<BigInt>)]
    pub first_response_seconds: Option<i64>,
    #[diesel(sql_type = Jsonb)]
    pub metadata: serde_json::Value,
}

/// One agent seat.
#[derive(Debug, Clone, QueryableByName)]
pub(crate) struct AgentRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Text)]
    pub name: String,
    #[diesel(sql_type = Text)]
    pub email: String,
    #[diesel(sql_type = Text)]
    pub status: String,
    #[diesel(sql_type = BigInt)]
    pub active_chats: i64,
    #[diesel(sql_type = BigInt)]
    pub handled_today: i64,
    #[diesel(sql_type = BigInt)]
    pub avg_handling_seconds: i64,
    #[diesel(sql_type = Numeric)]
    pub csat: rust_decimal::Decimal,
    #[diesel(sql_type = Text)]
    pub skills: String,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub user_id: Option<Uuid>,
}

/// A stored transcript row (also the resolve response).
#[derive(Debug, Clone, QueryableByName)]
pub(crate) struct TranscriptRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub session_id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub handoff_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    pub customer: String,
    #[diesel(sql_type = Text)]
    pub agent: String,
    #[diesel(sql_type = Text)]
    pub channel: String,
    #[diesel(sql_type = BigInt)]
    pub duration_seconds: i64,
    #[diesel(sql_type = Nullable<BigInt>)]
    pub first_response_seconds: Option<i64>,
    #[diesel(sql_type = BigInt)]
    pub messages: i64,
    #[diesel(sql_type = Text)]
    pub outcome: String,
    #[diesel(sql_type = Text)]
    pub notes: String,
    #[diesel(sql_type = Jsonb)]
    pub messages_json: serde_json::Value,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
}

/// The queue columns every read shares. `user_name`/`channel` are backfilled
/// from the chat account and the handoff metadata so a transfer started in chat
/// renders with a person, not an empty cell.
pub(crate) const QUEUE_SELECT: &str = "\
    q.id, q.session_id, q.user_id, q.bot_id, \
    COALESCE(NULLIF(q.user_name, ''), u.email, u.username, '') AS user_name, \
    COALESCE(NULLIF(q.channel, ''), 'chat') AS channel, \
    q.priority, q.status, q.agent_id, a.name AS agent_name, a.status AS agent_status, \
    COALESCE(q.topic, '') AS topic, q.reason, q.waiting_since, q.created_at, \
    q.first_response_seconds, q.metadata \
    FROM handoff_queue q \
    LEFT JOIN users u ON u.id = q.user_id \
    LEFT JOIN handoff_agents a ON a.id = q.agent_id";

/// Priority is stored as a label; a text sort would put "urgent" before
/// "high" by accident, so order by the same rank the BASIC keyword uses.
pub(crate) const PRIORITY_RANK: &str = "\
    CASE lower(q.priority) \
        WHEN 'urgent' THEN 10 WHEN 'critica' THEN 10 WHEN 'crítica' THEN 10 \
        WHEN 'high' THEN 8 WHEN 'alta' THEN 8 \
        WHEN 'low' THEN 1 WHEN 'baixa' THEN 1 ELSE 5 END";

/// Statuses that still belong on the open console.
pub(crate) const OPEN_STATUSES: &str = "('queued', 'pending', 'open', 'requested', 'assigned', 'accepted')";

pub(crate) fn queue_conn() -> Result<
    diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>,
    ApiError,
> {
    ensure_schema_sync()?;
    let pool = db::pool()?;
    pool.get()
        .map_err(|e| api_error(StatusCode::SERVICE_UNAVAILABLE, format!("database unavailable: {e}")))
}

pub(crate) fn load_queue(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    id: Uuid,
) -> Result<Option<QueueRow>, ApiError> {
    let sql = format!("SELECT {QUEUE_SELECT} WHERE q.branch_id = $1 AND q.id = $2 LIMIT 1");
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(id)
        .get_result::<QueueRow>(conn)
        .optional()
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load handoff: {e}")))
}

pub(crate) fn append_event(
    conn: &mut diesel::PgConnection,
    handoff_id: Uuid,
    kind: &str,
    payload: &serde_json::Value,
    actor_id: Option<Uuid>,
) -> Result<Uuid, ApiError> {
    let body = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    let id = Uuid::new_v4();
    let inserted = diesel::sql_query(
        "INSERT INTO handoff_events (id, handoff_id, kind, payload, actor_id) \
         VALUES ($1, $2, $3, $4::jsonb, $5)",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(handoff_id)
    .bind::<Text, _>(kind)
    .bind::<Text, _>(body.as_str())
    .bind::<Nullable<SqlUuid>, _>(actor_id)
    .execute(conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("record event: {e}")))?;
    if inserted != 1 {
        return Err(api_error(StatusCode::INTERNAL_SERVER_ERROR, "record event: no row inserted"));
    }
    Ok(id)
}

/// Finds (or creates) the seat that belongs to the signed-in account.
pub(crate) fn self_agent(
    conn: &mut diesel::PgConnection,
    actor: &Actor,
) -> Result<AgentRow, ApiError> {
    let Some(email) = actor.email.as_deref().filter(|value| !value.is_empty()) else {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "your session has no e-mail claim; ask an administrator to link an agent seat",
        ));
    };

    let existing = diesel::sql_query(
        "SELECT id, name, email, status, active_chats, handled_today, avg_handling_seconds, \
         csat, skills, user_id FROM handoff_agents \
         WHERE branch_id = $1 AND lower(email) = lower($2) LIMIT 1",
    )
    .bind::<SqlUuid, _>(actor.branch_id)
    .bind::<Text, _>(email)
    .get_result::<AgentRow>(conn)
    .optional()
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load agent: {e}")))?;

    if let Some(agent) = existing {
        return Ok(agent);
    }

    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO handoff_agents (id, name, email, status, active_chats, handled_today, \
         avg_handling_seconds, csat, skills, branch_id, user_id) \
         VALUES ($1, $2, $3, 'available', 0, 0, 0, 0, '', $4, $5)",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(actor.display_name())
    .bind::<Text, _>(email)
    .bind::<SqlUuid, _>(actor.branch_id)
    .bind::<Nullable<SqlUuid>, _>(actor.user_id)
    .execute(conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("create agent seat: {e}")))?;

    diesel::sql_query(
        "SELECT id, name, email, status, active_chats, handled_today, avg_handling_seconds, \
         csat, skills, user_id FROM handoff_agents WHERE id = $1",
    )
    .bind::<SqlUuid, _>(id)
    .get_result::<AgentRow>(conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("reload agent: {e}")))
}

/// Resolves an existing seat for the caller without creating one on a GET.
pub(crate) fn self_agent_id(
    conn: &mut diesel::PgConnection,
    actor: &Actor,
) -> Result<Option<Uuid>, ApiError> {
    let Some(email) = actor.email.as_deref().filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = SqlUuid)]
        id: Uuid,
    }
    let row = diesel::sql_query(
        "SELECT id FROM handoff_agents WHERE branch_id = $1 AND lower(email) = lower($2) LIMIT 1",
    )
    .bind::<SqlUuid, _>(actor.branch_id)
    .bind::<Text, _>(email)
    .get_result::<Row>(conn)
    .optional()
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load agent seat: {e}")))?;
    Ok(row.map(|row| row.id))
}

/// Adjusts the agent load within the workspace without ever going negative.
/// Every transfer/claim/resolve must target an existing seat in the same branch.
pub(crate) fn set_agent_load(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    agent_id: Option<Uuid>,
    delta: i64,
) -> Result<(), ApiError> {
    let Some(agent_id) = agent_id else { return Ok(()) };
    let updated = diesel::sql_query(
        "UPDATE handoff_agents SET active_chats = GREATEST(0, active_chats + $1) \
         WHERE id = $2 AND branch_id = $3",
    )
    .bind::<BigInt, _>(delta)
    .bind::<SqlUuid, _>(agent_id)
    .bind::<SqlUuid, _>(branch)
    .execute(conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("update agent load: {e}")))?;
    if updated != 1 {
        return Err(api_error(StatusCode::CONFLICT, format!("agent {agent_id} does not exist in this workspace")));
    }
    Ok(())
}

/// Wire shape of a queue entry — snake_case matches the console's keys.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct QueueEntry {
    pub id: Uuid,
    pub session_id: Option<Uuid>,
    pub user_id: Option<Uuid>,
    pub user_name: String,
    pub channel: String,
    pub priority: String,
    pub status: String,
    pub agent_id: Option<Uuid>,
    pub agent_name: Option<String>,
    pub agent_status: Option<String>,
    #[serde(default)]
    pub owned_by_me: bool,
    pub topic: String,
    pub reason: Option<String>,
    pub waiting_since: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub wait_seconds: i64,
    pub first_response_seconds: Option<i64>,
    pub last_message: String,
}

impl QueueEntry {
    pub(crate) fn from_row(row: QueueRow, now: DateTime<Utc>) -> Self {
        let wait_seconds = now.signed_duration_since(row.waiting_since).num_seconds().max(0);
        let last_message = row
            .metadata
            .get("last_message")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .to_string();
        Self {
            id: row.id,
            session_id: row.session_id,
            user_id: row.user_id,
            user_name: row.user_name,
            channel: row.channel,
            priority: row.priority,
            status: row.status,
            agent_id: row.agent_id,
            agent_name: row.agent_name,
            agent_status: row.agent_status,
            owned_by_me: false,
            topic: row.topic,
            reason: row.reason,
            waiting_since: row.waiting_since,
            created_at: row.created_at,
            wait_seconds,
            first_response_seconds: row.first_response_seconds,
            last_message,
        }
    }
}

pub(crate) fn owned_entry(
    row: QueueRow,
    now: DateTime<Utc>,
    owned_by_me: bool,
) -> QueueEntry {
    let mut entry = QueueEntry::from_row(row, now);
    entry.owned_by_me = owned_by_me;
    entry
}

/// Request bodies used by more than one handler.
#[derive(Debug, Deserialize)]
pub struct ResolveRequest {
    #[serde(default)]
    pub outcome: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub rating: Option<i32>,
}

/// The handoff audit trail (claim/transfer/reply/resolve). The conversation
/// timeline and the transcript detail share this projection so a transfer keeps
/// its place after a reload instead of only living in the open tab.
pub(crate) fn events_for(
    conn: &mut diesel::PgConnection,
    handoff_id: Option<Uuid>,
    branch: Uuid,
) -> Result<serde_json::Value, ApiError> {
    let Some(handoff_id) = handoff_id else {
        return Ok(serde_json::json!([]));
    };
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = SqlUuid)]
        id: Uuid,
        #[diesel(sql_type = Text)]
        kind: String,
        #[diesel(sql_type = Jsonb)]
        payload: serde_json::Value,
        #[diesel(sql_type = Timestamptz)]
        created_at: DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT e.id, e.kind, e.payload, e.created_at FROM handoff_events e \
         JOIN handoff_queue q ON q.id = e.handoff_id \
         WHERE e.handoff_id = $1 AND q.branch_id = $2 \
         ORDER BY e.created_at ASC LIMIT 200",
    )
    .bind::<SqlUuid, _>(handoff_id)
    .bind::<SqlUuid, _>(branch)
    .load(conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load events: {e}")))?;
    Ok(serde_json::json!(rows
        .into_iter()
        .map(|row| serde_json::json!({
            "id": row.id,
            "kind": row.kind,
            "payload": row.payload,
            "created_at": row.created_at,
        }))
        .collect::<Vec<_>>()))
}

/// Serializes a transcript row for the console and the resolve response.
pub(crate) fn transcript_json(row: &TranscriptRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.id,
        "session_id": row.session_id,
        "handoff_id": row.handoff_id,
        "customer": row.customer,
        "agent": row.agent,
        "channel": row.channel,
        "duration_seconds": row.duration_seconds,
        "first_response_seconds": row.first_response_seconds,
        "messages": row.messages,
        "outcome": row.outcome,
        "notes": row.notes,
        "messages_json": row.messages_json.clone(),
        "created_at": row.created_at,
    })
}
