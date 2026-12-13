use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::OptionalExtension;
use serde::Deserialize;
use uuid::Uuid;

use super::conversation;
use super::{
    api_error, append_event, load_queue, queue_conn, self_agent, self_agent_id, set_agent_load,
    ApiError, QueueEntry, QueueRow, ResolveRequest, TranscriptRow, OPEN_STATUSES, PRIORITY_RANK,
    QUEUE_SELECT,
};
use crate::auth::require_actor;
use diesel::RunQueryDsl;

#[derive(Debug, Deserialize)]
pub struct TransferRequest {
    pub agent_id: Uuid,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

/// `GET /api/handoff/queue` — open handoffs only, newest wait first within
/// priority. Completed rows are kept as history (the transcript tab), never
/// listed as pending work.
pub async fn list_queue(
    headers: HeaderMap,
) -> Result<Json<Vec<QueueEntry>>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let mut conn = queue_conn()?;
    let sql = format!(
        "SELECT {QUEUE_SELECT} WHERE q.branch_id = $1 AND q.status IN {OPEN_STATUSES} \
         ORDER BY {PRIORITY_RANK} DESC, q.waiting_since ASC LIMIT 500"
    );
    let rows: Vec<QueueRow> = diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
        .load(&mut conn)
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load queue: {e}")))?;
    let self_id = self_agent_id(&mut conn, &actor)?;
    let now = Utc::now();
    Ok(Json(
        rows.into_iter()
            .map(|row| {
                let mut entry = QueueEntry::from_row(row, now);
                entry.owned_by_me = self_id.is_some() && entry.agent_id == self_id;
                entry
            })
            .collect(),
    ))
}

/// `POST /api/handoff/queue/:id/claim` — the signed-in agent takes the
/// conversation. The seat is created on first use so a fresh workspace has a
/// working "Claim" button instead of an empty agent list.
///
/// #3530 — two agents may click Claim at the same time. The first statement is
/// a single conditional UPDATE, so only one request can win; the loser gets a
/// 409 and reloads the queue with the confirmed owner instead of silently
/// stealing the conversation.
pub async fn claim_item(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let id = parse_id(&id)?;
    let mut conn = queue_conn()?;
    let row = open_row(&mut conn, actor.branch_id, id)?;
    let agent = self_agent(&mut conn, &actor)?;

    if row.agent_id == Some(agent.id) && matches!(row.status.as_str(), "assigned" | "accepted") {
        return Ok(Json(serde_json::json!({
            "queue": owned_entry(row, Utc::now(), true),
            "agent_id": agent.id,
            "already_claimed": true,
        })));
    }

    if row.agent_id.is_some() && row.agent_id != Some(agent.id) {
        return Err(claim_conflict(&mut conn, actor.branch_id, id));
    }

    let sql = format!(
        "UPDATE handoff_queue SET status = 'accepted', agent_id = $3, \
         first_response_seconds = COALESCE(first_response_seconds, \
             GREATEST(0, EXTRACT(EPOCH FROM (NOW() - waiting_since))::BIGINT)), \
         updated_at = NOW() \
         WHERE id = $1 AND branch_id = $2 AND status IN {OPEN_STATUSES} \
           AND (agent_id IS NULL OR agent_id = $3) RETURNING id"
    );
    let won = diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
        .bind::<diesel::sql_types::Uuid, _>(agent.id)
        .get_result::<IdRow>(&mut conn)
        .optional()
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("claim handoff: {e}")))?;
    if won.is_none() {
        return Err(claim_conflict(&mut conn, actor.branch_id, id));
    }

    if row.agent_id != Some(agent.id) {
        set_agent_load(&mut conn, row.agent_id, -1)?;
        set_agent_load(&mut conn, Some(agent.id), 1)?;
    }
    append_event(
        &mut conn,
        id,
        "claimed",
        &serde_json::json!({ "agent_id": agent.id, "email": actor.email }),
        actor.user_id,
    )?;

    let updated = load_queue(&mut conn, actor.branch_id, id)?
        .ok_or_else(|| api_error(StatusCode::NOT_FOUND, "handoff not found after claim"))?;
    Ok(Json(serde_json::json!({
        "queue": owned_entry(updated, Utc::now(), true),
        "agent_id": agent.id,
        "claimed": true,
    })))
}

fn claim_conflict(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    id: Uuid,
) -> (StatusCode, String) {
    let owner = load_queue(conn, branch, id)
        .ok()
        .flatten()
        .and_then(|row| {
            row.agent_name
                .or_else(|| row.agent_id.map(|agent_id| agent_id.to_string()))
        })
        .unwrap_or_else(|| "another agent".to_string());
    (
        StatusCode::CONFLICT,
        format!("this conversation is already owned by {owner}; reload the queue to see its state"),
    )
}

fn owned_entry(row: QueueRow, now: chrono::DateTime<Utc>, owned_by_me: bool) -> QueueEntry {
    let mut entry = QueueEntry::from_row(row, now);
    entry.owned_by_me = owned_by_me;
    entry
}

/// `POST /api/handoff/transfer/:id` — assigns the conversation to another
/// agent. #3438: the queue row is kept (status `assigned`), the assignee and
/// the agent load are persisted, and the transfer is recorded as an event.
///
/// #3530 — availability is validated before any mutation, so a recipient that
/// goes offline leaves the original owner and the agent's draft untouched. A
/// repeated request for the same recipient is idempotent and records no second
/// transfer event.
pub async fn transfer_item(
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<TransferRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let id = parse_id(&id)?;
    let mut conn = queue_conn()?;
    let row = open_row(&mut conn, actor.branch_id, id)?;

    let target = diesel::sql_query(
        "SELECT id, name, status FROM handoff_agents WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(req.agent_id)
    .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
    .get_result::<TransferTargetRow>(&mut conn)
    .optional()
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load agent: {e}")))?
    .ok_or_else(|| {
        api_error(
            StatusCode::NOT_FOUND,
            format!("agent {} does not exist in this workspace", req.agent_id),
        )
    })?;

    if !target.is_available() {
        return Err(api_error(
            StatusCode::CONFLICT,
            format!(
                "{} is unavailable; the conversation stays with its current owner",
                target.name
            ),
        ));
    }

    let self_id = self_agent_id(&mut conn, &actor)?;
    if row.agent_id == Some(target.id) && matches!(row.status.as_str(), "assigned" | "accepted") {
        return Ok(Json(serde_json::json!({
            "transferred": false,
            "already_assigned": true,
            "queue": owned_entry(row, Utc::now(), self_id == Some(target.id)),
            "agent_id": target.id,
            "notes": req.notes,
        })));
    }

    if row.agent_id != Some(target.id) {
        set_agent_load(&mut conn, row.agent_id, -1)?;
        set_agent_load(&mut conn, Some(target.id), 1)?;
    }
    let event_id = assign(
        &mut conn,
        actor.branch_id,
        id,
        target.id,
        "assigned",
        "transferred",
        serde_json::json!({
            "agent_id": target.id,
            "agent_name": target.name,
            "reason": req.reason,
            "notes": req.notes,
            "from_agent_id": row.agent_id,
        }),
        actor.user_id,
    )?;
    let transferred_at = Utc::now();

    let updated = load_queue(&mut conn, actor.branch_id, id)?
        .ok_or_else(|| api_error(StatusCode::NOT_FOUND, "handoff not found after transfer"))?;
    Ok(Json(serde_json::json!({
        "transferred": true,
        "queue": owned_entry(updated, transferred_at, self_id == Some(target.id)),
        "agent_id": target.id,
        "agent_name": target.name,
        "notes": req.notes,
        "event": {
            "id": event_id,
            "kind": "transferred",
            "created_at": transferred_at,
            "payload": {
                "agent_id": target.id,
                "agent_name": target.name,
                "from_agent_id": row.agent_id,
                "reason": req.reason,
            },
        },
    })))
}

/// `POST /api/handoff/queue/:id/resolve` — closes the conversation, stores the
/// transcript (decrypted snapshot + counts + outcome) and records the rating.
pub async fn resolve_item(
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<ResolveRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let id = parse_id(&id)?;
    let mut conn = queue_conn()?;
    let row = open_row(&mut conn, actor.branch_id, id)?;

    let history = match (row.session_id, row.bot_id) {
        (Some(session_id), Some(bot_id)) => {
            conversation::load_history(&mut conn, session_id, bot_id).unwrap_or_default()
        }
        _ => Vec::new(),
    };
    let now = Utc::now();
    let duration = now
        .signed_duration_since(row.waiting_since)
        .num_seconds()
        .max(0);
    let agent_name = match row.agent_name.clone() {
        Some(name) if !name.is_empty() => name,
        _ => actor.display_name(),
    };
    let outcome = req
        .outcome
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("resolved")
        .to_string();
    let snapshot = serde_json::to_string(&history
        .iter()
        .map(|message| {
            serde_json::json!({
                "role": message.role,
                "author": message.author,
                "content": message.content,
                "created_at": message.created_at,
            })
        })
        .collect::<Vec<_>>())
    .unwrap_or_else(|_| "[]".to_string());

    let transcript_id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO handoff_transcripts (id, session_id, handoff_id, customer, agent, channel, \
         duration_seconds, first_response_seconds, messages, outcome, notes, messages_json, \
         created_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12::jsonb, $13, $14)",
    )
    .bind::<diesel::sql_types::Uuid, _>(transcript_id)
    .bind::<diesel::sql_types::Uuid, _>(row.session_id.unwrap_or(Uuid::nil()))
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&row.user_name)
    .bind::<diesel::sql_types::Text, _>(&agent_name)
    .bind::<diesel::sql_types::Text, _>(&row.channel)
    .bind::<diesel::sql_types::BigInt, _>(duration)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::BigInt>, _>(row.first_response_seconds)
    .bind::<diesel::sql_types::BigInt, _>(history.len() as i64)
    .bind::<diesel::sql_types::Text, _>(&outcome)
    .bind::<diesel::sql_types::Text, _>(req.notes.as_deref().unwrap_or(""))
    .bind::<diesel::sql_types::Text, _>(snapshot.as_str())
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
    .execute(&mut conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("store transcript: {e}")))?;

    diesel::sql_query(
        "UPDATE handoff_queue SET status = 'completed', resolved_at = $1, updated_at = $1 \
         WHERE id = $2 AND branch_id = $3",
    )
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
    .execute(&mut conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("close handoff: {e}")))?;

    set_agent_load(&mut conn, row.agent_id, -1)?;
    if let Some(agent_id) = row.agent_id {
        diesel::sql_query(
            "UPDATE handoff_agents SET handled_today = handled_today + 1 WHERE id = $1",
        )
        .bind::<diesel::sql_types::Uuid, _>(agent_id)
        .execute(&mut conn)
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("update agent: {e}")))?;
    }

    let rating = req.rating.filter(|value| (1..=5).contains(value));
    if let Some(rating) = rating {
        store_rating(
            &mut conn,
            actor.branch_id,
            row.session_id,
            rating,
            req.notes.as_deref(),
        )?;
    }

    append_event(
        &mut conn,
        id,
        "completed",
        &serde_json::json!({
            "outcome": outcome,
            "duration_seconds": duration,
            "rating": rating,
            "notes": req.notes,
        }),
        actor.user_id,
    )?;

    let transcript = diesel::sql_query(
        "SELECT id, session_id, handoff_id, customer, agent, channel, duration_seconds, \
         first_response_seconds, messages, outcome, notes, messages_json, created_at \
         FROM handoff_transcripts WHERE id = $1",
    )
    .bind::<diesel::sql_types::Uuid, _>(transcript_id)
    .get_result::<TranscriptRow>(&mut conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("reload transcript: {e}")))?;

    Ok(Json(serde_json::json!({
        "resolved": true,
        "outcome": outcome,
        "transcript": super::transcript_json(&transcript),
    })))
}

pub(crate) fn store_rating(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    session_id: Option<Uuid>,
    rating: i32,
    comment: Option<&str>,
) -> Result<(), ApiError> {
    let session_id = session_id.unwrap_or(Uuid::nil());
    let inserted = diesel::sql_query(
        "INSERT INTO conversation_ratings (id, session_id, rating, comment, submitted_at, branch_id) \
         VALUES ($1, $2, $3, $4, NOW(), $5)",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(session_id)
    .bind::<diesel::sql_types::Integer, _>(rating)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(comment)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn);
    match inserted {
        Ok(_) => Ok(()),
        Err(error) => {
            // An older ratings table demands bot_id/organization_id; a rating
            // must not fail a resolve that already stored the transcript.
            log::warn!("handoff: could not store CSAT rating: {error}");
            Ok(())
        }
    }
}

#[derive(diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct TransferTargetRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
}

impl TransferTargetRow {
    fn is_available(&self) -> bool {
        !matches!(
            self.status.to_ascii_lowercase().as_str(),
            "offline" | "unavailable" | "inactive"
        )
    }
}

fn parse_id(raw: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(raw).map_err(|_| {
        api_error(
            StatusCode::BAD_REQUEST,
            format!("'{raw}' is not a valid handoff id"),
        )
    })
}

fn open_row(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    id: Uuid,
) -> Result<QueueRow, ApiError> {
    let row = load_queue(conn, branch, id)?
        .ok_or_else(|| api_error(StatusCode::NOT_FOUND, format!("handoff {id} not found")))?;
    let open = OPEN_STATUSES.trim_matches(|c| c == '(' || c == ')');
    let is_open = open
        .split(',')
        .map(|value| value.trim().trim_matches('\''))
        .any(|value| value == row.status);
    if !is_open {
        return Err(api_error(
            StatusCode::CONFLICT,
            format!("handoff {id} is already {}", row.status),
        ));
    }
    Ok(row)
}

fn assign(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    id: Uuid,
    agent_id: Uuid,
    status: &str,
    event: &str,
    payload: serde_json::Value,
    actor_id: Option<Uuid>,
) -> Result<Uuid, ApiError> {
    diesel::sql_query(
        "UPDATE handoff_queue SET status = $1, agent_id = $2, \
         first_response_seconds = COALESCE(first_response_seconds, \
             GREATEST(0, EXTRACT(EPOCH FROM (NOW() - waiting_since))::BIGINT)), \
         updated_at = NOW() WHERE id = $3 AND branch_id = $4",
    )
    .bind::<diesel::sql_types::Text, _>(status)
    .bind::<diesel::sql_types::Uuid, _>(agent_id)
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("assign handoff: {e}")))?;
    append_event(conn, id, event, &payload, actor_id)
}
