use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use diesel::{OptionalExtension, RunQueryDsl};

use super::{api_error, queue_conn, AgentRow};
use crate::auth::require_actor;

/// `GET /api/handoff/agents` — every seat in the workspace plus a flag for the
/// signed-in account, so the console can show "you" and offer one-click claim.
pub async fn list_agents(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let mut conn = queue_conn()?;
    let rows: Vec<AgentRow> = diesel::sql_query(
        "SELECT id, name, email, status, active_chats, handled_today, avg_handling_seconds, \
         csat, skills, user_id FROM handoff_agents WHERE branch_id = $1 ORDER BY name ASC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
    .load(&mut conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("load agents: {e}")))?;

    let email = actor.email.as_deref().unwrap_or("").to_ascii_lowercase();
    let items: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "id": row.id,
                "name": row.name,
                "email": row.email,
                "status": row.status,
                "active_chats": row.active_chats,
                "handled_today": row.handled_today,
                "avg_handling_seconds": row.avg_handling_seconds,
                "csat": row.csat.to_string(),
                "skills": row.skills,
                "user_id": row.user_id,
                "is_self": !email.is_empty() && row.email.to_ascii_lowercase() == email,
            })
        })
        .collect();

    // The console consumes a plain array; `is_self` marks the signed-in seat.
    Ok(Json(serde_json::json!(items)))
}

/// `POST /api/handoff/agents/self` — make the signed-in account an agent.
pub async fn ensure_self_agent(
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let mut conn = queue_conn()?;
    let agent = super::self_agent(&mut conn, &actor)?;
    Ok(Json(serde_json::json!({
        "item": {
            "id": agent.id,
            "name": agent.name,
            "email": agent.email,
            "status": agent.status,
            "skills": agent.skills,
        },
        "is_self": true,
    })))
}

/// `POST /api/handoff/agents` — explicit seat creation (admin/invite flow).
pub async fn create_agent(
    headers: HeaderMap,
    Json(item): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let actor = require_actor(&headers)?;
    let name = item
        .get("name")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, "agent name is required"))?;
    let email = item
        .get("email")
        .and_then(|value| value.as_str())
        .map(|value| value.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let skills = item
        .get("skills")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();

    let mut conn = queue_conn()?;
    if !email.is_empty() {
        let duplicate = diesel::sql_query(
            "SELECT id FROM handoff_agents WHERE branch_id = $1 AND lower(email) = lower($2) LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
        .bind::<diesel::sql_types::Text, _>(&email)
        .get_result::<IdRow>(&mut conn)
        .optional()
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("check agent: {e}")))?;
        if duplicate.is_some() {
            return Err(api_error(
                StatusCode::CONFLICT,
                format!("an agent with {email} already exists in this workspace"),
            ));
        }
    }

    let id = uuid::Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO handoff_agents (id, name, email, status, active_chats, handled_today, \
         avg_handling_seconds, csat, skills, branch_id) \
         VALUES ($1, $2, $3, 'available', 0, 0, 0, 0, $4, $5)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(name)
    .bind::<diesel::sql_types::Text, _>(&email)
    .bind::<diesel::sql_types::Text, _>(&skills)
    .bind::<diesel::sql_types::Uuid, _>(actor.branch_id)
    .execute(&mut conn)
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, format!("create agent: {e}")))?;

    Ok(Json(serde_json::json!({
        "item": { "id": id, "name": name, "email": email, "status": "available", "skills": skills }
    })))
}

#[derive(diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: uuid::Uuid,
}
