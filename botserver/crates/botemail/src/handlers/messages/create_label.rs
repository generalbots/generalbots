use super::*;

pub async fn create_label(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<CreateLabelRequest>,
) -> Result<Json<ApiResponse<()>>, EmailError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| EmailError("Authentication required".to_string()))?;
    let pool = state.pool.clone();
    let default_bot = state.get_default_bot.clone();

    tokio::task::spawn_blocking(move || {
        let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;
        let label_id = Uuid::new_v4();
        // `email_labels.branch_id` is NOT NULL and `bot_id` has a foreign key.
        // Resolve both from the workspace instead of inserting nils, which
        // failed with a constraint error (#3028).
        let (branch_id, _) = default_bot(&mut db_conn);
        #[derive(diesel::QueryableByName)]
        #[diesel(check_for_backend(diesel::pg::Pg))]
        struct BotIdRow {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            id: Uuid,
        }
        let bot_id = diesel::sql_query(
            "SELECT id FROM bots WHERE branch_id = $1 AND is_active = true \
             ORDER BY is_default_for_branch DESC, created_at ASC LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<BotIdRow>(&mut db_conn)
        .map(|row| row.id)
        .map_err(|_| "No active bot for this workspace".to_string())?;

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
        message: Some("Label created successfully".to_string()),
    }))
}
