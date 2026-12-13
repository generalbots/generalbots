use super::*;

pub async fn handle_share<S: ResearchState>(
    State(state): State<Arc<S>>,
    headers: axum::http::HeaderMap,
    Json(payload): Json<serde_json::Value>,
) -> impl IntoResponse {
    let Some(scope) = state.resolve_scope(&headers) else {
        return Json(serde_json::json!({ "ok": false, "error": "tenant_scope_unavailable" }));
    };
    let bot_id = scope.bot_id;
    let pool = state.db_pool().clone();
    let title = payload
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Research result")
        .to_string();
    let url = payload
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let channel = payload
        .get("channel")
        .and_then(|v| v.as_str())
        .unwrap_or("link")
        .to_string();
    // The shared answer (and the sources the client captured with it) is what
    // a recipient must be able to reopen. `research_shares` has no content
    // column, so the text is kept in `research_collection_items.content`,
    // which already stores answers and is scoped by bot_id.
    let content = payload
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if content.trim().is_empty() {
        return Json(serde_json::json!({ "ok": false, "error": "share_empty" }));
    }
    let id = uuid::Uuid::new_v4();
    let inserted = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| e.to_string())?;
        conn.transaction::<(), diesel::result::Error, _>(|conn| {
            diesel::sql_query(
                "INSERT INTO research_collection_items (id, bot_id, collection_id, title, content, url, created_at)
                 VALUES ($1, $2, NULL, $3, $4, $5, NOW())",
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .bind::<diesel::sql_types::Text, _>(&title)
            .bind::<diesel::sql_types::Text, _>(&content)
            .bind::<diesel::sql_types::Text, _>(&url)
            .execute(conn)?;
            diesel::sql_query(
                "INSERT INTO research_shares (id, bot_id, title, url, channel, created_at)
                 VALUES ($1, $2, $3, $4, $5, NOW())",
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .bind::<diesel::sql_types::Text, _>(&title)
            .bind::<diesel::sql_types::Text, _>(&url)
            .bind::<diesel::sql_types::Text, _>(&channel)
            .execute(conn)?;
            Ok(())
        })
        .map_err(|e| e.to_string())
    })
    .await;

    match inserted {
        Ok(Ok(_)) => {
            let share_url = format!("/research?share={}", id);
            Json(serde_json::json!({ "ok": true, "share_url": share_url }))
        }
        Ok(Err(e)) => {
            log::error!("research share failed: {e}");
            Json(serde_json::json!({ "ok": false, "error": "share_failed" }))
        }
        Err(e) => {
            log::error!("research share join failed: {e}");
            Json(serde_json::json!({ "ok": false, "error": "internal" }))
        }
    }
}

/// `GET /api/ui/research/share/{id}` — reopens a shared answer for an
/// authenticated member of the same tenant.
pub async fn handle_get_share<S: ResearchState>(
    State(state): State<Arc<S>>,
    headers: axum::http::HeaderMap,
    Path(id): Path<uuid::Uuid>,
) -> impl IntoResponse {
    let Some(scope) = state.resolve_scope(&headers) else {
        return Json(serde_json::json!({ "ok": false, "error": "tenant_scope_unavailable" }));
    };
    let bot_id = scope.bot_id;
    let pool = state.db_pool().clone();

    #[derive(diesel::QueryableByName)]
    struct ShareRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        title: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        content: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        url: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        channel: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        created_at: chrono::DateTime<chrono::Utc>,
    }

    let found = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| e.to_string())?;
        diesel::sql_query(
            "SELECT i.title, i.content, i.url, s.channel, i.created_at \
             FROM research_collection_items i \
             LEFT JOIN research_shares s ON s.id = i.id AND s.bot_id = i.bot_id \
             WHERE i.id = $1 AND i.bot_id = $2 LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .get_result::<ShareRow>(&mut conn)
        .optional()
        .map_err(|e| e.to_string())
    })
    .await;

    match found {
        Ok(Ok(Some(row))) => Json(serde_json::json!({
            "ok": true,
            "title": row.title,
            "content": row.content,
            "url": row.url,
            "channel": row.channel.unwrap_or_else(|| "link".to_string()),
            "created_at": row.created_at.to_rfc3339(),
        })),
        Ok(Ok(None)) => Json(serde_json::json!({ "ok": false, "error": "share_not_found" })),
        Ok(Err(e)) => {
            log::error!("research share lookup failed: {e}");
            Json(serde_json::json!({ "ok": false, "error": "internal" }))
        }
        Err(e) => {
            log::error!("research share lookup join failed: {e}");
            Json(serde_json::json!({ "ok": false, "error": "internal" }))
        }
    }
}
