//! Named-agent roster API (#3089): `/api/agents/*`.
//!
//! Every handler resolves the owner from the bearer token and never from the
//! request, so one person cannot read or edit another person's agent. A foreign
//! id answers `unknown_agent_id` (404) exactly like a missing one, which keeps
//! the roster owner-scoped without leaking that somebody else owns the id.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use std::sync::Arc;
use std::sync::LazyLock;
use uuid::Uuid;

use super::auth::caller_uuid;
use crate::roster::{AgentDraft, AgentPatch, PgRosterRepo, RosterError, RosterService};
use crate::state::RateLimiter;
use crate::AgentService;

static ROSTER_LIMITER: LazyLock<RateLimiter> = LazyLock::new(RateLimiter::new);

fn service(state: &AgentService) -> RosterService<PgRosterRepo> {
    RosterService::new(PgRosterRepo::new(state.pool().clone()))
}

/// Turns a typed refusal into the HTTP answer: a JSON body that is the error
/// itself (`{"code": "...", ...}`) and the status the code maps to.
fn refusal(error: RosterError) -> (StatusCode, String) {
    if let RosterError::Storage { detail } = &error {
        tracing::error!("agent roster storage failed: {detail}");
    }
    let status = StatusCode::from_u16(error.http_status()).unwrap_or(StatusCode::BAD_REQUEST);
    let body =
        serde_json::to_string(&error).unwrap_or_else(|_| "{\"code\":\"storage\"}".to_string());
    (status, body)
}

fn parse_id(raw: &str) -> Result<Uuid, RosterError> {
    Uuid::parse_str(raw).map_err(|_| RosterError::UnknownAgentId {
        id: raw.to_string(),
    })
}

/// `GET /api/agents` — the caller's roster, in delivery order.
pub async fn list_agents(
    State(state): State<Arc<AgentService>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (sub, user_id, _) = caller_uuid(&headers)?;
    if !ROSTER_LIMITER.check(&format!("agents-list:{sub}"), 20.0) {
        return Err((
            StatusCode::TOO_MANY_REQUESTS,
            "Rate limit exceeded".to_string(),
        ));
    }
    let agents = service(&state).list(user_id).map_err(refusal)?;
    Ok(Json(serde_json::json!({ "agents": agents })))
}

/// `GET /api/agents/:id` — one agent of the caller.
pub async fn get_agent(
    State(state): State<Arc<AgentService>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (_, user_id, _) = caller_uuid(&headers)?;
    let id = parse_id(&id).map_err(refusal)?;
    match service(&state).get(user_id, id).map_err(refusal)? {
        Some(agent) => Ok(Json(serde_json::json!({ "agent": agent }))),
        None => Err(refusal(RosterError::UnknownAgentId { id: id.to_string() })),
    }
}

/// `POST /api/agents` — creates one agent for the caller.
pub async fn create_agent(
    State(state): State<Arc<AgentService>>,
    headers: HeaderMap,
    Json(draft): Json<AgentDraft>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (sub, user_id, _) = caller_uuid(&headers)?;
    if !ROSTER_LIMITER.check(&format!("agents-write:{sub}"), 10.0) {
        return Err((
            StatusCode::TOO_MANY_REQUESTS,
            "Rate limit exceeded".to_string(),
        ));
    }
    let agent = service(&state).create(user_id, draft).map_err(refusal)?;
    Ok(Json(serde_json::json!({ "agent": agent })))
}

/// `PATCH /api/agents/:id` — edits one agent of the caller.
pub async fn update_agent(
    State(state): State<Arc<AgentService>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(patch): Json<AgentPatch>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (sub, user_id, _) = caller_uuid(&headers)?;
    if !ROSTER_LIMITER.check(&format!("agents-write:{sub}"), 10.0) {
        return Err((
            StatusCode::TOO_MANY_REQUESTS,
            "Rate limit exceeded".to_string(),
        ));
    }
    let id = parse_id(&id).map_err(refusal)?;
    let agent = service(&state)
        .update(user_id, id, patch)
        .map_err(refusal)?;
    Ok(Json(serde_json::json!({ "agent": agent })))
}

/// `DELETE /api/agents/:id` — removes one agent of the caller.
pub async fn delete_agent(
    State(state): State<Arc<AgentService>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (sub, user_id, _) = caller_uuid(&headers)?;
    if !ROSTER_LIMITER.check(&format!("agents-write:{sub}"), 10.0) {
        return Err((
            StatusCode::TOO_MANY_REQUESTS,
            "Rate limit exceeded".to_string(),
        ));
    }
    let id = parse_id(&id).map_err(refusal)?;
    let removed = service(&state).delete(user_id, id).map_err(refusal)?;
    Ok(Json(serde_json::json!({
        "deleted": removed.id,
        "name": removed.name,
    })))
}
