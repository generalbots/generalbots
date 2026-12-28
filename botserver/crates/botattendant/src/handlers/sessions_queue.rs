use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::Utc;
use diesel::prelude::*;
use diesel::OptionalExtension;
use std::sync::Arc;
use uuid::Uuid;

use crate::handlers::{
    db_conn, ensure_sample_for_branch, generate_session_number, org_and_bot, resolve_branch,
};
use crate::models::*;
use crate::schema::*;

pub async fn create_session(
    State(config): State<Arc<crate::AttendantConfig>>,
    headers: HeaderMap,
    Json(req): Json<CreateSessionRequest>,
) -> Result<Json<AttendantSession>, (StatusCode, String)> {
    let mut conn = db_conn!(config);
    let channel = req.channel.trim().to_string();
    if channel.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Channel is required".to_string()));
    }
    let branch_id = resolve_branch(&config, &headers, &mut conn);
    if let Some(queue_id) = req.queue_id {
        let exists: i64 = attendant_queues::table
            .filter(attendant_queues::id.eq(queue_id))
            .filter(attendant_queues::branch_id.eq(Some(branch_id)))
            .count()
            .get_result(&mut conn)
            .unwrap_or(0);
        if exists == 0 {
            return Err((StatusCode::BAD_REQUEST, "Queue not found".to_string()));
        }
    }
    let id = Uuid::new_v4();
    let now = Utc::now();
    let session_number = generate_session_number(&mut conn, branch_id);
    let (org_id, bot_id) = org_and_bot(&mut conn, branch_id);
    let session = AttendantSession {
        id,
        org_id,
        bot_id,
        session_number,
        channel,
        customer_id: req.customer_id,
        customer_name: req.customer_name,
        customer_email: req.customer_email,
        customer_phone: req.customer_phone,
        status: "waiting".to_string(),
        priority: req.priority.unwrap_or(0),
        agent_id: None,
        queue_id: req.queue_id,
        subject: req.subject,
        initial_message: req.initial_message,
        started_at: now,
        assigned_at: None,
        first_response_at: None,
        ended_at: None,
        wait_time_seconds: None,
        handle_time_seconds: None,
        satisfaction_rating: None,
        satisfaction_comment: None,
        tags: vec![],
        metadata: serde_json::json!({}),
        notes: None,
        transfer_count: 0,
        created_at: now,
        branch_id: Some(branch_id),
    };

    diesel::insert_into(attendant_sessions::table)
        .values(&session)
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Insert error: {e}")))?;

    Ok(Json(session))
}

pub async fn list_sessions(
    State(config): State<Arc<crate::AttendantConfig>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<AttendantSession>>, (StatusCode, String)> {
    let mut conn = db_conn!(config);

    let branch_id = resolve_branch(&config, &headers, &mut conn);
    ensure_sample_for_branch(&mut conn, branch_id);
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0).max(0);

    let mut q = attendant_sessions::table
        .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
        .into_boxed();

    if let Some(status) = query.status {
        if status != "all" {
            q = q.filter(attendant_sessions::status.eq(status));
        }
    }
    if let Some(queue_id) = query.queue_id {
        q = q.filter(attendant_sessions::queue_id.eq(queue_id));
    }
    if let Some(agent_id) = query.agent_id {
        q = q.filter(attendant_sessions::agent_id.eq(agent_id));
    }
    if let Some(channel) = query.channel {
        q = q.filter(attendant_sessions::channel.eq(channel));
    }

    let sessions: Vec<AttendantSession> = q
        .order(attendant_sessions::created_at.desc())
        .limit(limit)
        .offset(offset)
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;

    Ok(Json(sessions))
}

pub async fn get_session(
    State(config): State<Arc<crate::AttendantConfig>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<SessionWithMessages>, (StatusCode, String)> {
    let mut conn = db_conn!(config);
    let branch_id = resolve_branch(&config, &headers, &mut conn);
    ensure_sample_for_branch(&mut conn, branch_id);

    let session: AttendantSession = attendant_sessions::table
        .filter(attendant_sessions::id.eq(id))
        .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Session not found".to_string()))?;

    let messages: Vec<SessionMessage> = attendant_session_messages::table
        .filter(attendant_session_messages::session_id.eq(id))
        .order(attendant_session_messages::created_at.asc())
        .load(&mut conn)
        .unwrap_or_else(|_| Vec::new());

    let wrap_up: Option<SessionWrapUp> = attendant_session_wrap_up::table
        .filter(attendant_session_wrap_up::session_id.eq(id))
        .first(&mut conn)
        .optional()
        .unwrap_or(None);

    Ok(Json(SessionWithMessages {
        session,
        messages,
        wrap_up,
    }))
}

pub async fn assign_session(
    State(config): State<Arc<crate::AttendantConfig>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<AssignSessionRequest>,
) -> Result<Json<AttendantSession>, (StatusCode, String)> {
    let mut conn = db_conn!(config);
    let branch_id = resolve_branch(&config, &headers, &mut conn);
    let now = Utc::now();

    let session: AttendantSession = attendant_sessions::table
        .filter(attendant_sessions::id.eq(id))
        .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Session not found".to_string()))?;

    if !crate::lifecycle::accepts_work(&session.status) {
        return Err((
            StatusCode::CONFLICT,
            format!("Session {id} has ended and cannot be assigned"),
        ));
    }
    if session.agent_id == Some(req.agent_id)
        && session.status == crate::lifecycle::SessionStatus::Active.as_str()
    {
        return Ok(Json(session));
    }

    let wait_time = crate::lifecycle::wait_seconds(session.started_at, now);
    diesel::update(
        attendant_sessions::table
            .filter(attendant_sessions::id.eq(id))
            .filter(attendant_sessions::branch_id.eq(Some(branch_id))),
    )
    .set((
        attendant_sessions::agent_id.eq(Some(req.agent_id)),
        attendant_sessions::status.eq(crate::lifecycle::SessionStatus::Active.as_str()),
        attendant_sessions::assigned_at.eq(Some(now)),
        attendant_sessions::wait_time_seconds.eq(Some(wait_time)),
    ))
    .execute(&mut conn)
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;

    let updated: AttendantSession = attendant_sessions::table
        .filter(attendant_sessions::id.eq(id))
        .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Session not found".to_string()))?;

    Ok(Json(updated))
}

/// Atomically accept the head of the waiting queue (priority desc, oldest
/// first). Returns `{ "status": "empty" }` when nothing is waiting.
pub async fn claim_next(
    State(config): State<Arc<crate::AttendantConfig>>,
    headers: HeaderMap,
    Json(req): Json<ClaimNextRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let Some(agent_id) = req.agent_id.or(req.attendant_id) else {
        return Err((StatusCode::BAD_REQUEST, "An agent id is required".to_string()));
    };
    let mut conn = db_conn!(config);
    let branch_id = resolve_branch(&config, &headers, &mut conn);
    ensure_sample_for_branch(&mut conn, branch_id);
    let now = Utc::now();

    let claimed = conn
        .transaction::<Option<AttendantSession>, diesel::result::Error, _>(|tx| {
            let next: Option<AttendantSession> = attendant_sessions::table
                .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
                .filter(attendant_sessions::status.eq(crate::lifecycle::SessionStatus::Waiting.as_str()))
                .order((
                    attendant_sessions::priority.desc(),
                    attendant_sessions::created_at.asc(),
                ))
                .for_update()
                .first(tx)
                .optional()?;
            let Some(session) = next else {
                return Ok(None);
            };
            let wait_time = crate::lifecycle::wait_seconds(session.started_at, now);
            let updated = diesel::update(
                attendant_sessions::table
                    .filter(attendant_sessions::id.eq(session.id))
                    .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
                    .filter(attendant_sessions::status.eq(crate::lifecycle::SessionStatus::Waiting.as_str())),
            )
            .set((
                attendant_sessions::agent_id.eq(Some(agent_id)),
                attendant_sessions::status.eq(crate::lifecycle::SessionStatus::Active.as_str()),
                attendant_sessions::assigned_at.eq(Some(now)),
                attendant_sessions::wait_time_seconds.eq(Some(wait_time)),
            ))
            .execute(tx)?;
            if updated != 1 {
                return Ok(None);
            }
            let saved: AttendantSession = attendant_sessions::table
                .filter(attendant_sessions::id.eq(session.id))
                .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
                .first(tx)?;
            Ok(Some(saved))
        })
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Database error: {e}")))?;

    match claimed {
        Some(session) => Ok(Json(serde_json::json!({
            "status": "claimed",
            "session_id": session.id,
            "queue_position": 1,
        }))),
        None => Ok(Json(serde_json::json!({ "status": "empty" }))),
    }
}
