use super::*;

/// A session is in the console queue only when the bot (or an attendant) asked
/// for a human: `TRANSFER TO HUMAN` writes `needs_human = true` into the
/// session context. Listing every chat session would invent work nobody asked
/// for.
pub(crate) fn needs_human(context: &serde_json::Value) -> bool {
    context
        .get("needs_human")
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

pub(crate) fn assigned_agent(context: &serde_json::Value) -> Option<Uuid> {
    context
        .get("assigned_to")
        .and_then(|value| value.as_str())
        .and_then(|value| Uuid::parse_str(value).ok())
}

fn context_str<'a>(context: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    context.get(key).and_then(|value| value.as_str())
}

fn context_i64(context: &serde_json::Value, key: &str) -> Option<i64> {
    context.get(key).and_then(|value| value.as_i64())
}

fn queue_status(context: &serde_json::Value) -> QueueStatus {
    let raw = context_str(context, "status").unwrap_or("queued");
    match raw {
        "resolved" | "closed" => QueueStatus::Resolved,
        "abandoned" => QueueStatus::Abandoned,
        _ if assigned_agent(context).is_some() => QueueStatus::Active,
        _ => QueueStatus::Waiting,
    }
}

fn wait_seconds(context: &serde_json::Value, fallback: chrono::DateTime<Utc>) -> i64 {
    let started = context_str(context, "transfer_requested_at")
        .and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok())
        .map(|value| value.with_timezone(&Utc))
        .unwrap_or(fallback);
    (Utc::now() - started).num_seconds().max(0)
}

fn session_user_uuid(raw: &str) -> Uuid {
    Uuid::parse_str(raw).unwrap_or_else(|_| {
        Uuid::new_v5(&Uuid::NAMESPACE_DNS, format!("zitadel:{raw}").as_bytes())
    })
}

fn user_identity(
    conn: &mut diesel::PgConnection,
    session: &UserSession,
) -> (String, Option<String>) {
    let user_uuid = session_user_uuid(&session.user_id);
    let found = users::table
        .filter(users::id.eq(user_uuid))
        .select((users::username, users::email))
        .first::<(String, String)>(conn)
        .ok();
    match found {
        Some((username, email)) => (
            if username.trim().is_empty() {
                "Anonymous".to_string()
            } else {
                username
            },
            if email.trim().is_empty() {
                None
            } else {
                Some(email)
            },
        ),
        None => ("Anonymous".to_string(), None),
    }
}

pub async fn list_queue(
    State(config): State<Arc<AttendanceConfig>>,
    Query(filters): Query<QueueFilters>,
) -> impl IntoResponse {
    let result = tokio::task::spawn_blocking({
        let pool = config.pool.clone();
        let get_default_bot = config.get_default_bot.clone();
        move || {
            let mut db_conn = pool
                .get()
                .map_err(|e| format!("Failed to get database connection: {e}"))?;
            let branch = get_default_bot(&mut db_conn);
            let mut query = user_sessions::table
                .filter(user_sessions::context_data.contains(serde_json::json!({"needs_human": true})))
                .into_boxed();
            if branch != Uuid::nil() {
                query = query.filter(user_sessions::branch_id.eq(branch));
            }
            let sessions = query
                .order(user_sessions::updated_at.desc())
                .limit(100)
                .load::<UserSession>(&mut db_conn)
                .map_err(|e| format!("Failed to load sessions: {e}"))?;

            let mut items = Vec::new();
            for session in sessions {
                let context = &session.context_data;
                if !needs_human(context) {
                    continue;
                }
                let (user_name, user_email) = user_identity(&mut db_conn, &session);
                let assigned_to = assigned_agent(context);
                let assigned_to_name = context_str(context, "assigned_to_name")
                    .map(str::to_string)
                    .or_else(|| {
                        assigned_to.map(|id| {
                            users::table
                                .filter(users::id.eq(id))
                                .select(users::username)
                                .first::<String>(&mut db_conn)
                                .unwrap_or_else(|_| "Attendant".to_string())
                        })
                    });
                let channel = context_str(context, "channel").unwrap_or("web").to_string();
                let priority = context_i64(context, "transfer_priority")
                    .or_else(|| context_i64(context, "priority"))
                    .unwrap_or(1)
                    .clamp(0, 3) as i32;
                items.push(QueueItem {
                    session_id: session.id,
                    user_id: session_user_uuid(&session.user_id),
                    bot_id: session.bot_id,
                    channel,
                    user_name,
                    user_email,
                    last_message: session.title.clone(),
                    last_message_time: session.updated_at.to_rfc3339(),
                    waiting_time_seconds: wait_seconds(context, session.updated_at),
                    priority,
                    status: queue_status(context),
                    assigned_to,
                    assigned_to_name,
                });
            }

            if let Some(channel) = filters.channel.as_deref() {
                items.retain(|item| item.channel == channel);
            }
            if let Some(status) = filters.status.as_deref() {
                let wanted = status.to_ascii_lowercase();
                items.retain(|item| match (&item.status, wanted.as_str()) {
                    (QueueStatus::Waiting, "waiting") | (QueueStatus::Waiting, "queued") => true,
                    (QueueStatus::Active, "active") | (QueueStatus::Active, "assigned") => true,
                    (QueueStatus::Resolved, "resolved") => true,
                    (QueueStatus::Abandoned, "abandoned") => true,
                    _ => false,
                });
            }
            if let Some(agent_id) = filters.assigned_to {
                items.retain(|item| item.assigned_to == Some(agent_id));
            }
            Ok::<Vec<QueueItem>, String>(items)
        }
    })
    .await;

    match result {
        Ok(Ok(queue_items)) => (StatusCode::OK, Json(queue_items)),
        Ok(Err(e)) => {
            log::error!("Queue list error: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Could not read the conversation queue.",
                    "code": "QUEUE_UNAVAILABLE"
                })),
            )
        }
        Err(e) => {
            log::error!("Queue list task error: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Could not read the conversation queue.",
                    "code": "QUEUE_TASK_FAILED"
                })),
            )
        }
    }
}

/// Legacy alias for the joined roster; the console calls
/// `/api/attendance/agents`. Both return the same database-backed identities.
pub async fn list_attendants(State(config): State<Arc<AttendanceConfig>>) -> impl IntoResponse {
    let result = tokio::task::spawn_blocking({
        let config = config.clone();
        move || super::load_agents_inner(&config)
    })
    .await;
    match result {
        Ok(Ok(agents)) => (StatusCode::OK, Json(serde_json::json!(agents))),
        Ok(Err((status, body))) => (status, body),
        Err(e) => {
            log::error!("attendance roster task failed: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": "Could not read the attendant roster.",
                    "code": "AGENTS_TASK_FAILED"
                })),
            )
        }
    }
}

pub async fn assign_conversation(
    State(config): State<Arc<AttendanceConfig>>,
    headers: HeaderMap,
    Json(request): Json<AssignRequest>,
) -> impl IntoResponse {
    let locale = locale_from_headers(&headers);
    botlog::safe_info!(
        "Assigning session {} to attendant {}",
        request.session_id,
        request.attendant_id
    );
    let session_id = request.session_id;
    let attendant_id = request.attendant_id;
    let result = tokio::task::spawn_blocking({
        let pool = config.pool.clone();
        let get_default_bot = config.get_default_bot.clone();
        move || {
            let mut db_conn = pool
                .get()
                .map_err(|e| format!("Failed to get database connection: {e}"))?;
            let session: UserSession = user_sessions::table
                .filter(user_sessions::id.eq(session_id))
                .first(&mut db_conn)
                .map_err(|e| format!("Session not found: {e}"))?;
            if !needs_human(&session.context_data) {
                return Err("this conversation was not transferred to an attendant".to_string());
            }
            let branch = get_default_bot(&mut db_conn);
            if let Some(current) = assigned_agent(&session.context_data) {
                if current != attendant_id
                    && super::joined_agent(&mut db_conn, branch, current).is_some()
                {
                    return Err("this conversation is already assigned to another attendant".to_string());
                }
            }
            let agent = super::joined_agent(&mut db_conn, branch, attendant_id)
                .ok_or_else(|| "join as an attendant before claiming a conversation".to_string())?;
            let mut ctx = session.context_data;
            let now = Utc::now();
            ctx["assigned_to"] = serde_json::json!(attendant_id.to_string());
            ctx["assigned_to_name"] = serde_json::json!(agent.name);
            ctx["assigned_at"] = serde_json::json!(now.to_rfc3339());
            ctx["status"] = serde_json::json!("assigned");
            diesel::update(user_sessions::table.filter(user_sessions::id.eq(session_id)))
                .set((
                    user_sessions::context_data.eq(&ctx),
                    user_sessions::updated_at.eq(now),
                ))
                .execute(&mut db_conn)
                .map_err(|e| format!("Failed to update session: {e}"))?;
            crate::webhooks::emit_webhook_event(
                &mut db_conn,
                session.bot_id,
                "session.assigned",
                serde_json::json!({
                    "session_id": session_id,
                    "attendant_id": attendant_id,
                    "assigned_at": now.to_rfc3339()
                }),
            );
            Ok::<(), String>(())
        }
    })
    .await;
    match result {
        Ok(Ok(())) => {
            crate::events::queue_update(&session_id.to_string());
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "success": true,
                    "session_id": session_id,
                    "attendant_id": attendant_id,
                    "assigned_at": Utc::now().to_rfc3339()
                })),
            )
        }
        Ok(Err(e)) => {
            log::warn!("assign_conversation failed: {e}");
            if e.contains("not transferred") {
                api_error(&locale, StatusCode::CONFLICT, "error-attendance-not-queued")
            } else if e.contains("another attendant") {
                api_error(&locale, StatusCode::CONFLICT, "error-attendance-already-claimed")
            } else if e.contains("join as an attendant") {
                api_error(&locale, StatusCode::FORBIDDEN, "error-attendance-join-required")
            } else {
                api_error(&locale, StatusCode::INTERNAL_SERVER_ERROR, "error-db-unavailable")
            }
        }
        Err(e) => {
            log::error!("assign_conversation task failed: {e}");
            api_error(&locale, StatusCode::INTERNAL_SERVER_ERROR, "error-http-500")
        }
    }
}

pub async fn assign_by_skill(
    State(config): State<Arc<AttendanceConfig>>,
    headers: HeaderMap,
    Json(request): Json<SkillBasedAssignRequest>,
) -> impl IntoResponse {
    let locale = locale_from_headers(&headers);
    botlog::safe_info!(
        "Skill-based assignment for session {} with skills {:?}",
        request.session_id,
        request.required_skills
    );
    let result = tokio::task::spawn_blocking({
        let pool = config.pool.clone();
        let session_id = request.session_id;
        let required_skills = request.required_skills.clone();
        let channel_filter = request.channel.clone();
        move || {
            let mut db_conn = pool
                .get()
                .map_err(|e| format!("Failed to get database connection: {e}"))?;
            let session: UserSession = user_sessions::table
                .filter(user_sessions::id.eq(session_id))
                .first(&mut db_conn)
                .map_err(|e| format!("Session not found: {e}"))?;
            if !needs_human(&session.context_data) {
                return Err("this conversation was not transferred to an attendant".to_string());
            }
            let session_bot_id = session.bot_id;
            let work_path = std::env::var("WORK_PATH").unwrap_or_else(|_| "./work".to_string());
            let roster = queue_csv::read_attendants_csv(session_bot_id, &work_path);
            let mut best: Option<crate::queue_types::AttendantCSV> = None;
            let mut best_score = -1;
            for attendant in roster {
                if let Some(channel) = channel_filter.as_ref() {
                    if !attendant.channel.is_empty() && attendant.channel != *channel {
                        continue;
                    }
                }
                let preferences = attendant.preferences.to_lowercase();
                let mut score = 0;
                for skill in &required_skills {
                    if preferences.contains(&skill.to_lowercase()) {
                        score += 10;
                    }
                }
                if preferences.contains("general") || preferences.is_empty() {
                    score += 1;
                }
                if score > best_score {
                    best_score = score;
                    best = Some(attendant);
                }
            }
            let Some(attendant) = best else {
                return Ok::<Option<crate::queue_types::AttendantCSV>, String>(None);
            };
            let mut ctx = session.context_data;
            ctx["assigned_to"] = serde_json::json!(attendant.id.clone());
            ctx["assigned_to_name"] = serde_json::json!(attendant.name.clone());
            ctx["assigned_at"] = serde_json::json!(Utc::now().to_rfc3339());
            ctx["status"] = serde_json::json!("assigned");
            ctx["assignment_reason"] = serde_json::json!("skill_based");
            diesel::update(user_sessions::table.filter(user_sessions::id.eq(session_id)))
                .set((
                    user_sessions::context_data.eq(&ctx),
                    user_sessions::updated_at.eq(Utc::now()),
                ))
                .execute(&mut db_conn)
                .map_err(|e| format!("Failed to update session: {e}"))?;
            Ok::<Option<crate::queue_types::AttendantCSV>, String>(Some(attendant))
        }
    })
    .await;
    match result {
        Ok(Ok(Some(attendant))) => {
            crate::events::queue_update(&request.session_id.to_string());
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "success": true,
                    "session_id": request.session_id,
                    "assigned_to": attendant.id,
                    "assigned_to_name": attendant.name,
                    "assignment_type": "skill_based",
                    "assigned_at": Utc::now().to_rfc3339()
                })),
            )
        }
        Ok(Ok(None)) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "success": false,
                "session_id": request.session_id,
                "message": botlib::i18n::get(&locale, "attendance-no-attendant-matching-skills"),
                "assignment_type": "skill_based"
            })),
        ),
        Ok(Err(e)) => {
            log::warn!("assign_by_skill failed: {e}");
            if e.contains("not transferred") {
                api_error(&locale, StatusCode::CONFLICT, "error-attendance-not-queued")
            } else {
                api_error(&locale, StatusCode::INTERNAL_SERVER_ERROR, "error-db-unavailable")
            }
        }
        Err(e) => {
            log::error!("assign_by_skill task failed: {e}");
            api_error(&locale, StatusCode::INTERNAL_SERVER_ERROR, "error-http-500")
        }
    }
}

pub async fn transfer_conversation(
    State(config): State<Arc<AttendanceConfig>>,
    headers: HeaderMap,
    Json(request): Json<TransferRequest>,
) -> impl IntoResponse {
    let locale = locale_from_headers(&headers);
    botlog::safe_info!(
        "Transferring session {} from {} to {}",
        request.session_id,
        request.from_attendant_id,
        request.to_attendant_id
    );
    let session_id = request.session_id;
    let from_attendant = request.from_attendant_id;
    let to_attendant = request.to_attendant_id;
    let reason = request.reason.clone().unwrap_or_default();
    let result = tokio::task::spawn_blocking({
        let pool = config.pool.clone();
        let get_default_bot = config.get_default_bot.clone();
        move || {
            let mut db_conn = pool
                .get()
                .map_err(|e| format!("Failed to get database connection: {e}"))?;
            let session: UserSession = user_sessions::table
                .filter(user_sessions::id.eq(session_id))
                .first(&mut db_conn)
                .map_err(|e| format!("Session not found: {e}"))?;
            if !needs_human(&session.context_data) {
                return Err("this conversation was not transferred to an attendant".to_string());
            }
            let branch = get_default_bot(&mut db_conn);
            if let Some(current) = assigned_agent(&session.context_data) {
                if current != from_attendant
                    && super::joined_agent(&mut db_conn, branch, current).is_some()
                {
                    return Err("this conversation belongs to another attendant".to_string());
                }
            }
            let target = super::joined_agent(&mut db_conn, branch, to_attendant)
                .ok_or_else(|| "the selected attendant has not joined".to_string())?;
            let mut ctx = session.context_data;
            let now = Utc::now();
            ctx["assigned_to"] = serde_json::json!(to_attendant.to_string());
            ctx["assigned_to_name"] = serde_json::json!(target.name);
            ctx["transferred_at"] = serde_json::json!(now.to_rfc3339());
            ctx["transfer_reason"] = serde_json::json!(reason);
            ctx["status"] = serde_json::json!("assigned");
            diesel::update(user_sessions::table.filter(user_sessions::id.eq(session_id)))
                .set((
                    user_sessions::context_data.eq(&ctx),
                    user_sessions::updated_at.eq(now),
                ))
                .execute(&mut db_conn)
                .map_err(|e| format!("Failed to update session: {e}"))?;
            crate::webhooks::emit_webhook_event(
                &mut db_conn,
                session.bot_id,
                "session.transferred",
                serde_json::json!({
                    "session_id": session_id,
                    "from_attendant": from_attendant,
                    "to_attendant": to_attendant,
                    "transferred_at": now.to_rfc3339()
                }),
            );
            Ok::<(), String>(())
        }
    })
    .await;
    match result {
        Ok(Ok(())) => {
            crate::events::publish(serde_json::json!({
                "type": "transfer",
                "session_id": session_id,
                "assigned_to": to_attendant,
                "timestamp": Utc::now().to_rfc3339(),
            }));
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "success": true,
                    "session_id": session_id,
                    "from_attendant": from_attendant,
                    "to_attendant": to_attendant,
                    "transferred_at": Utc::now().to_rfc3339()
                })),
            )
        }
        Ok(Err(e)) => {
            log::warn!("transfer_conversation failed: {e}");
            if e.contains("not transferred") {
                api_error(&locale, StatusCode::CONFLICT, "error-attendance-not-queued")
            } else if e.contains("belongs to another") {
                api_error(&locale, StatusCode::FORBIDDEN, "error-attendance-not-owner")
            } else if e.contains("has not joined") {
                api_error(&locale, StatusCode::NOT_FOUND, "error-attendance-agent-not-found")
            } else {
                api_error(&locale, StatusCode::INTERNAL_SERVER_ERROR, "error-db-unavailable")
            }
        }
        Err(e) => {
            log::error!("transfer_conversation task failed: {e}");
            api_error(&locale, StatusCode::INTERNAL_SERVER_ERROR, "error-http-500")
        }
    }
}
