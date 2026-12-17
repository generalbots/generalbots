//! Transfer ownership of one handoff conversation (#3530, #4426).
//!
//! The original row is never deleted. The queue row and both affected agent
//! seats are locked in a single branch-scoped transaction, the current owner,
//! eligibility and recipient availability are re-checked under those locks,
//! and the assignee, both loads and the single `transferred` event commit
//! together or roll back together. A repeated request for the same recipient
//! is idempotent so a retry after a lost response cannot duplicate the
//! timeline entry or move a load again.

use std::collections::BTreeSet;

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Utc};
use diesel::sql_types::{Nullable, Uuid as SqlUuid};
use diesel::{Connection, OptionalExtension, RunQueryDsl};
use serde::Deserialize;
use uuid::Uuid;

use super::queue::{open_row, parse_id};
use super::{
    api_error, append_event, load_queue, owned_entry, queue_conn, self_agent_id, set_agent_load,
    ApiError, QueueEntry, OPEN_STATUSES,
};
use crate::auth::require_actor;

#[derive(Debug, Deserialize)]
pub struct TransferRequest {
    pub agent_id: Uuid,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

/// `POST /api/handoff/transfer/:id` — assigns the conversation to another
/// agent. #3438: the queue row is kept (status `assigned`), the assignee and
/// the agent load are persisted, and the transfer is recorded as an event.
/// #4426: all of it is one transaction with ordered locks and no partial write.
pub async fn transfer_item(
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<TransferRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let id = parse_id(&id)?;
    let mut conn = queue_conn()?;
    let expected = open_row(&mut conn, actor.branch_id, id)?;
    let self_id = self_agent_id(&mut conn, &actor)?;
    let reason = req.reason.clone();
    let notes = req.notes.clone();

    let outcome = conn
        .transaction::<TransferOutcome, TransferError, _>(|tx| -> Result<TransferOutcome, TransferError> {
            let mut conn = tx;

            // Lock order is always: queue row first (branch-scoped), then the
            // affected agent seats in ascending id order (BTreeSet below).
            let locked = diesel::sql_query(
                "SELECT status, agent_id FROM handoff_queue \
                 WHERE id = $1 AND branch_id = $2 FOR UPDATE",
            )
            .bind::<SqlUuid, _>(id)
            .bind::<SqlUuid, _>(actor.branch_id)
            .get_result::<LockedQueueRow>(&mut conn)
            .optional()
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("lock handoff: {e}")))?
            .ok_or_else(|| api_error(StatusCode::NOT_FOUND, format!("handoff {id} not found")))?;
            if !is_open_status(&locked.status) {
                return Err(TransferError::Api(api_error(
                    StatusCode::CONFLICT,
                    format!("handoff {id} is already {}", locked.status),
                )));
            }

            let mut agent_ids = BTreeSet::new();
            if let Some(owner) = locked.agent_id {
                agent_ids.insert(owner);
            }
            agent_ids.insert(req.agent_id);

            let mut target: Option<TransferTargetRow> = None;
            let mut current_owner_name: Option<String> = None;
            for agent_id in agent_ids {
                let agent = diesel::sql_query(
                    "SELECT id, name, status FROM handoff_agents \
                     WHERE id = $1 AND branch_id = $2 FOR UPDATE",
                )
                .bind::<SqlUuid, _>(agent_id)
                .bind::<SqlUuid, _>(actor.branch_id)
                .get_result::<TransferTargetRow>(&mut conn)
                .optional()
                .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("lock agent: {e}")))?;
                if agent_id == req.agent_id {
                    target = Some(agent.ok_or_else(|| {
                        api_error(
                            StatusCode::NOT_FOUND,
                            format!("agent {} does not exist in this workspace", req.agent_id),
                        )
                    })?);
                } else if let Some(owner) = agent {
                    current_owner_name = Some(owner.name);
                } else {
                    return Err(TransferError::Api(api_error(
                        StatusCode::CONFLICT,
                        "the current owner is no longer available in this workspace; reload the queue",
                    )));
                }
            }
            let target = target.ok_or_else(|| {
                api_error(
                    StatusCode::NOT_FOUND,
                    format!("agent {} does not exist in this workspace", req.agent_id),
                )
            })?;

            if !target.is_available() {
                return Err(TransferError::Api(api_error(
                    StatusCode::CONFLICT,
                    format!(
                        "{} is unavailable; the conversation stays with its current owner",
                        target.name
                    ),
                )));
            }

            if locked.agent_id == Some(target.id)
                && matches!(locked.status.as_str(), "assigned" | "accepted")
            {
                let row = load_queue(&mut conn, actor.branch_id, id)?.ok_or_else(|| {
                    api_error(StatusCode::NOT_FOUND, "handoff not found after transfer")
                })?;
                return Ok(TransferOutcome::AlreadyAssigned {
                    queue: owned_entry(row, Utc::now(), self_id == Some(target.id)),
                    agent_id: target.id,
                });
            }

            if locked.agent_id != expected.agent_id {
                let owner = current_owner_name
                    .or_else(|| locked.agent_id.map(|owner| owner.to_string()))
                    .unwrap_or_else(|| "another agent".to_string());
                return Err(TransferError::Api(api_error(
                    StatusCode::CONFLICT,
                    format!(
                        "this conversation is now owned by {owner}; reload the queue before transferring"
                    ),
                )));
            }

            let previous_owner = locked.agent_id;
            if previous_owner != Some(target.id) {
                set_agent_load(&mut conn, actor.branch_id, previous_owner, -1)?;
                set_agent_load(&mut conn, actor.branch_id, Some(target.id), 1)?;
            }
            let event_id = assign(
                &mut conn,
                actor.branch_id,
                id,
                target.id,
                previous_owner,
                serde_json::json!({
                    "agent_id": target.id,
                    "agent_name": target.name.as_str(),
                    "reason": reason.as_deref(),
                    "notes": notes.as_deref(),
                    "from_agent_id": previous_owner,
                }),
                actor.user_id,
            )?;
            let transferred_at = Utc::now();

            let updated = load_queue(&mut conn, actor.branch_id, id)?.ok_or_else(|| {
                api_error(StatusCode::NOT_FOUND, "handoff not found after transfer")
            })?;
            Ok(TransferOutcome::Transferred {
                queue: owned_entry(updated, transferred_at, self_id == Some(target.id)),
                agent_id: target.id,
                agent_name: target.name,
                previous_owner,
                event_id,
                transferred_at,
            })
        })
        .map_err(TransferError::into_api)?;

    match outcome {
        TransferOutcome::AlreadyAssigned { queue, agent_id } => Ok(Json(serde_json::json!({
            "transferred": false,
            "already_assigned": true,
            "queue": queue,
            "agent_id": agent_id,
            "notes": notes,
        }))),
        TransferOutcome::Transferred {
            queue,
            agent_id,
            agent_name,
            previous_owner,
            event_id,
            transferred_at,
        } => Ok(Json(serde_json::json!({
            "transferred": true,
            "queue": queue,
            "agent_id": agent_id,
            "agent_name": agent_name,
            "notes": notes,
            "event": {
                "id": event_id,
                "kind": "transferred",
                "created_at": transferred_at,
                "payload": {
                    "agent_id": agent_id,
                    "agent_name": agent_name,
                    "from_agent_id": previous_owner,
                    "reason": reason,
                },
            },
        }))),
    }
}

fn assign(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    id: Uuid,
    agent_id: Uuid,
    previous_owner: Option<Uuid>,
    payload: serde_json::Value,
    actor_id: Option<Uuid>,
) -> Result<Uuid, ApiError> {
    let sql = format!(
        "UPDATE handoff_queue SET status = 'assigned', agent_id = $1, \
         first_response_seconds = COALESCE(first_response_seconds, \
             GREATEST(0, EXTRACT(EPOCH FROM (NOW() - waiting_since))::BIGINT)), \
         updated_at = NOW() \
         WHERE id = $2 AND branch_id = $3 AND status IN {OPEN_STATUSES} \
           AND agent_id IS NOT DISTINCT FROM $4"
    );
    let updated = diesel::sql_query(sql)
        .bind::<SqlUuid, _>(agent_id)
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(branch)
        .bind::<Nullable<SqlUuid>, _>(previous_owner)
        .execute(conn)
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("assign handoff: {e}")))?;
    if updated != 1 {
        return Err(api_error(
            StatusCode::CONFLICT,
            "the conversation changed while transferring; reload the queue",
        ));
    }
    append_event(conn, id, "transferred", &payload, actor_id)
}

fn is_open_status(status: &str) -> bool {
    let open = OPEN_STATUSES.trim_matches(|c| c == '(' || c == ')');
    open.split(',')
        .map(|value| value.trim().trim_matches('\''))
        .any(|value| value == status)
}

enum TransferOutcome {
    AlreadyAssigned {
        queue: QueueEntry,
        agent_id: Uuid,
    },
    Transferred {
        queue: QueueEntry,
        agent_id: Uuid,
        agent_name: String,
        previous_owner: Option<Uuid>,
        event_id: Uuid,
        transferred_at: DateTime<Utc>,
    },
}

#[derive(Debug)]
enum TransferError {
    Api(ApiError),
    Diesel(diesel::result::Error),
}

impl From<ApiError> for TransferError {
    fn from(error: ApiError) -> Self {
        Self::Api(error)
    }
}

impl From<diesel::result::Error> for TransferError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Diesel(error)
    }
}

impl TransferError {
    fn into_api(self) -> ApiError {
        match self {
            Self::Api(error) => error,
            Self::Diesel(error) => api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("transfer handoff: {error}"),
            ),
        }
    }
}

#[derive(diesel::QueryableByName)]
struct LockedQueueRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    agent_id: Option<Uuid>,
}

#[derive(diesel::QueryableByName)]
struct TransferTargetRow {
    #[diesel(sql_type = SqlUuid)]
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
