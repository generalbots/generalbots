//! Transfer ownership of one handoff conversation (#3530).
//!
//! The original row is never deleted: the target availability is checked before
//! any write, the assignee and agent load move together, and exactly one
//! `transferred` event is recorded for a successful handoff. A repeated request
//! for the same recipient is idempotent so a retry cannot duplicate the timeline
//! entry.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::{OptionalExtension, RunQueryDsl};
use serde::Deserialize;
use uuid::Uuid;

use super::queue::{open_row, parse_id};
use super::{
    api_error, append_event, load_queue, owned_entry, queue_conn, self_agent_id, set_agent_load,
    ApiError,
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

fn assign(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    id: Uuid,
    agent_id: Uuid,
    payload: serde_json::Value,
    actor_id: Option<Uuid>,
) -> Result<Uuid, ApiError> {
    diesel::sql_query(
        "UPDATE handoff_queue SET status = 'assigned', agent_id = $1, \
         first_response_seconds = COALESCE(first_response_seconds, \
             GREATEST(0, EXTRACT(EPOCH FROM (NOW() - waiting_since))::BIGINT)), \
         updated_at = NOW() WHERE id = $2 AND branch_id = $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(agent_id)
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("assign handoff: {e}")))?;
    append_event(conn, id, "transferred", &payload, actor_id)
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
