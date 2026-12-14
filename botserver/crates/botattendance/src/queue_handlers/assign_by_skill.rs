use super::*;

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
                api_error(
                    &locale,
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "error-db-unavailable",
                )
            }
        }
        Err(e) => {
            log::error!("assign_by_skill task failed: {e}");
            api_error(&locale, StatusCode::INTERNAL_SERVER_ERROR, "error-http-500")
        }
    }
}
