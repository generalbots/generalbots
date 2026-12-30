use super::*;

pub async fn create_label(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<CreateLabelRequest>,
) -> Result<Json<ApiResponse<()>>, EmailError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| EmailError("Authentication required".to_string()))?;
    let locale = botlib::i18n::locale_from_request(
        headers
            .get(botlib::i18n::LOCALE_HEADER)
            .and_then(|value| value.to_str().ok()),
        headers
            .get("accept-language")
            .and_then(|value| value.to_str().ok()),
    );
    let pool = state.pool.clone();
    let default_bot = state.get_default_bot.clone();

    tokio::task::spawn_blocking(move || {
        let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;
        let label_id = Uuid::new_v4();
        // Both columns are NOT NULL / foreign-keyed; resolve them from the
        // workspace instead of inserting nils (#3028).
        let (branch_id, bot_id) = crate::models::workspace_ids(&mut db_conn, &default_bot)?;

        diesel::sql_query(
            "INSERT INTO email_labels (id, user_id, bot_id, name, color, is_system, created_at, branch_id)
             VALUES ($1, $2, $3, $4, $5, false, NOW(), $6)"
        )
        .bind::<diesel::sql_types::Uuid, _>(label_id)
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .bind::<diesel::sql_types::Text, _>(&request.name)
        .bind::<diesel::sql_types::Text, _>(&request.color)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .execute(&mut db_conn)
        .map_err(|e| format!("Failed to create label: {e}"))?;

        Ok::<_, String>(())
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?
    .map_err(EmailError)?;

    Ok(Json(ApiResponse {
        success: true,
        data: Some(()),
        message: Some(botlib::i18n::translate(&locale, "mail-label-created", &[])),
    }))
}
