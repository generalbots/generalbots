use super::*;

/// Chat messages store the visible text followed by `\0GB_META\0` and a JSON
/// metadata blob. The console needs the text only.
const META_SEPARATOR: &str = "\0GB_META\0";
const DEFAULT_MESSAGE_LIMIT: i64 = 200;

fn visible_content(stored: &str) -> String {
    match stored.find(META_SEPARATOR) {
        Some(position) => stored[..position].trim_end_matches('\n').to_string(),
        None => stored.to_string(),
    }
}

fn sender_for(role: i32) -> &'static str {
    match role {
        1 => "customer",
        2 => "agent",
        _ => "system",
    }
}

/// `GET /api/attendance/sessions/{id}/messages` — the live conversation, for a
/// session that really is in the attendant queue.
pub async fn session_messages(
    State(config): State<Arc<AttendanceConfig>>,
    Path(session_id): Path<Uuid>,
    Query(params): Query<HashMap<String, String>>,
) -> impl IntoResponse {
    let limit = params
        .get("limit")
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(DEFAULT_MESSAGE_LIMIT)
        .clamp(1, 500);
    let result = tokio::task::spawn_blocking({
        let pool = config.pool.clone();
        let master_key = config.master_key.clone();
        move || {
            let mut db_conn = pool
                .get()
                .map_err(|e| format!("Failed to get database connection: {e}"))?;
            let session: UserSession = user_sessions::table
                .filter(user_sessions::id.eq(session_id))
                .first(&mut db_conn)
                .map_err(|e| format!("Session not found: {e}"))?;
            if !super::needs_human(&session.context_data) {
                return Err("Session not found: not in the attendant queue".to_string());
            }
            let rows = message_history::table
                .filter(message_history::session_id.eq(session_id))
                .select((
                    message_history::role,
                    message_history::content_encrypted,
                    message_history::created_at,
                ))
                .order(message_history::created_at.asc())
                .limit(limit)
                .load::<(i32, String, chrono::DateTime<Utc>)>(&mut db_conn)
                .map_err(|e| format!("Failed to load messages: {e}"))?;
            let key = derive_scope_key(&master_key, "message", &session.bot_id);
            let mut messages = Vec::new();
            for (role, stored, created_at) in rows {
                let decrypted = match decrypt_field(&stored, &key) {
                    Ok(text) => text,
                    Err(e) => {
                        log::warn!(
                            "attendance messages: cannot decrypt message of session {session_id}: {e}"
                        );
                        continue;
                    }
                };
                let content = visible_content(&decrypted);
                if content.trim().is_empty() {
                    continue;
                }
                messages.push(SessionMessageItem {
                    role,
                    sender: sender_for(role).to_string(),
                    content,
                    created_at: created_at.to_rfc3339(),
                });
            }
            Ok::<Vec<SessionMessageItem>, String>(messages)
        }
    })
    .await;

    match result {
        Ok(Ok(messages)) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "session_id": session_id,
                "messages": messages
            })),
        ),
        Ok(Err(e)) => {
            if e.contains("not in the attendant queue") || e.contains("Session not found") {
                (
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({
                        "error": "This conversation is not in the attendant queue.",
                        "code": "SESSION_NOT_QUEUED"
                    })),
                )
            } else {
                log::error!("attendance messages failed: {e}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({
                        "error": "Could not read the conversation.",
                        "code": "MESSAGES_UNAVAILABLE"
                    })),
                )
            }
        }
        Err(e) => {
            log::error!("attendance messages task failed: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Could not read the conversation.",
                    "code": "MESSAGES_TASK_FAILED"
                })),
            )
        }
    }
}
