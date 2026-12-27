use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::Utc;
use diesel::prelude::*;
use std::collections::HashSet;
use std::sync::Arc;
use uuid::Uuid;

use crate::handlers::{db_conn, resolve_branch};
use crate::models::*;
use crate::schema::*;

const MAX_SESSION_TAGS: usize = 20;
const MAX_TAG_CHARS: usize = 100;

pub async fn rate_session(
    State(config): State<Arc<crate::AttendantConfig>>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(req): Json<RateSessionRequest>,
) -> Result<Json<AttendantSession>, (StatusCode, String)> {
    let mut conn = db_conn!(config);
    let branch_id = resolve_branch(&config, &headers, &mut conn);
    if !(1..=5).contains(&req.rating) {
        return Err((StatusCode::BAD_REQUEST, "Rating must be between 1 and 5".to_string()));
    }

    let updated_rows = diesel::update(
        attendant_sessions::table
            .filter(attendant_sessions::id.eq(id))
            .filter(attendant_sessions::branch_id.eq(Some(branch_id))),
    )
    .set((
        attendant_sessions::satisfaction_rating.eq(Some(req.rating)),
        attendant_sessions::satisfaction_comment.eq(req.comment),
    ))
    .execute(&mut conn)
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    if updated_rows == 0 {
        return Err((StatusCode::NOT_FOUND, "Session not found".to_string()));
    }

    let session: AttendantSession = attendant_sessions::table
        .filter(attendant_sessions::id.eq(id))
        .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Session not found".to_string()))?;
    Ok(Json(session))
}

fn normalize_tags(raw: &[String]) -> Result<Vec<Option<String>>, (StatusCode, String)> {
    if raw.len() > MAX_SESSION_TAGS {
        return Err((StatusCode::BAD_REQUEST, "Too many tags".to_string()));
    }
    let mut seen = HashSet::new();
    let mut tags = Vec::new();
    for value in raw {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.chars().count() > MAX_TAG_CHARS {
            return Err((StatusCode::BAD_REQUEST, "Tag is too long".to_string()));
        }
        let key = trimmed.to_ascii_lowercase();
        if seen.insert(key) {
            tags.push(Some(trimmed.to_string()));
        }
    }
    Ok(tags)
}

pub async fn set_session_tags(
    State(config): State<Arc<crate::AttendantConfig>>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(req): Json<SetSessionTagsRequest>,
) -> Result<Json<AttendantSession>, (StatusCode, String)> {
    let mut conn = db_conn!(config);
    let branch_id = resolve_branch(&config, &headers, &mut conn);
    let tags = normalize_tags(&req.tags)?;
    let updated_rows = diesel::update(
        attendant_sessions::table
            .filter(attendant_sessions::id.eq(id))
            .filter(attendant_sessions::branch_id.eq(Some(branch_id))),
    )
    .set(attendant_sessions::tags.eq(tags))
    .execute(&mut conn)
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    if updated_rows == 0 {
        return Err((StatusCode::NOT_FOUND, "Session not found".to_string()));
    }
    let updated: AttendantSession = attendant_sessions::table
        .filter(attendant_sessions::id.eq(id))
        .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Session not found".to_string()))?;
    Ok(Json(updated))
}

pub async fn send_message(
    State(config): State<Arc<crate::AttendantConfig>>,
    headers: HeaderMap,
    Path(session_id): Path<Uuid>,
    Json(req): Json<SendMessageRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = db_conn!(config);
    let branch_id = resolve_branch(&config, &headers, &mut conn);
    let content = req.content.trim().to_string();
    if content.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Message content is required".to_string()));
    }

    let session: AttendantSession = attendant_sessions::table
        .filter(attendant_sessions::id.eq(session_id))
        .filter(attendant_sessions::branch_id.eq(Some(branch_id)))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Session not found".to_string()))?;
    if !crate::lifecycle::accepts_work(&session.status) {
        return Err((
            StatusCode::CONFLICT,
            format!("Session {session_id} has ended and cannot receive messages"),
        ));
    }
    if let Some(canned_id) = req.canned_response_id {
        let canned_exists: i64 = attendant_canned_responses::table
            .filter(attendant_canned_responses::id.eq(canned_id))
            .filter(attendant_canned_responses::branch_id.eq(Some(branch_id)))
            .filter(attendant_canned_responses::is_active.eq(true))
            .count()
            .get_result(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query error: {e}")))?;
        if canned_exists == 0 {
            return Err((StatusCode::BAD_REQUEST, "Canned response not found".to_string()));
        }
    }

    let id = Uuid::new_v4();
    let now = Utc::now();
    let message = SessionMessage {
        id,
        session_id,
        sender_type: "agent".to_string(),
        sender_id: None,
        sender_name: req.sender_name,
        content,
        content_type: req.content_type.unwrap_or_else(|| "text".to_string()),
        attachments: serde_json::to_value(req.attachments.clone().unwrap_or_default())
            .unwrap_or_else(|_| serde_json::json!([])),
        is_internal: req.is_internal.unwrap_or(false),
        created_at: now,
    };

    diesel::insert_into(attendant_session_messages::table)
        .values(&message)
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Insert error: {e}")))?;

    if let Some(canned_id) = req.canned_response_id {
        diesel::update(
            attendant_canned_responses::table
                .filter(attendant_canned_responses::id.eq(canned_id))
                .filter(attendant_canned_responses::branch_id.eq(Some(branch_id)))
                .filter(attendant_canned_responses::is_active.eq(true)),
        )
        .set(
            attendant_canned_responses::usage_count
                .eq(attendant_canned_responses::usage_count + 1),
        )
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    if crate::lifecycle::stamps_first_response(session.first_response_at, message.is_internal) {
        diesel::update(
            attendant_sessions::table
                .filter(attendant_sessions::id.eq(session_id))
                .filter(attendant_sessions::branch_id.eq(Some(branch_id))),
        )
        .set(attendant_sessions::first_response_at.eq(Some(now)))
        .execute(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Update error: {e}")))?;
    }

    let mut response = serde_json::to_value(&message).unwrap_or_else(|_| serde_json::json!({}));
    if let Some(object) = response.as_object_mut() {
        object.insert("success".to_string(), serde_json::json!(true));
        object.insert("delivery".to_string(), serde_json::json!("persisted"));
        object.insert("duplicate".to_string(), serde_json::json!(false));
    }
    Ok(Json(response))
}
