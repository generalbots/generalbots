use super::*;

pub(super) async fn list_kb_articles(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let branch_id = resolve_branch_id(&state, &headers);
    let conn = state.pool.clone();

    let rows: Vec<KbArticleRow> = tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                log::error!("DB connection error: {e}");
                return Vec::new();
            }
        };
        #[derive(diesel::QueryableByName)]
        #[diesel(check_for_backend(diesel::pg::Pg))]
        struct Row {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            id: Uuid,
            #[diesel(sql_type = diesel::sql_types::Text)]
            title: String,
            #[diesel(sql_type = diesel::sql_types::Text)]
            body: String,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
            category: Option<String>,
            #[diesel(sql_type = diesel::sql_types::Array<diesel::sql_types::Text>)]
            tags: Vec<String>,
            #[diesel(sql_type = diesel::sql_types::Bool)]
            is_published: bool,
        }
        diesel::sql_query(
            "SELECT id, title, body, category, tags, is_published FROM ticket_kb_articles WHERE branch_id = $1 ORDER BY title ASC LIMIT 100",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .load::<Row>(&mut db_conn)
        .map(|rows| {
            rows.into_iter()
                .map(|r| KbArticleRow {
                    id: r.id,
                    title: r.title,
                    body: r.body,
                    category: r.category,
                    tags: r.tags,
                    is_published: r.is_published,
                })
                .collect()
        })
        .unwrap_or_else(|e| {
            log::error!("Failed to list KB articles: {e}");
            Vec::new()
        })
    })
    .await
    .unwrap_or_else(|e| {
        log::error!("List KB articles task error: {e}");
        Vec::new()
    });

    Json(rows)
}
pub(super) async fn create_kb_article(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Json(payload): Json<NewKbArticleRequest>,
) -> Result<Json<KbArticleRow>, (axum::http::StatusCode, String)> {
    if payload.title.trim().is_empty() {
        return Err((axum::http::StatusCode::BAD_REQUEST, "title is required".to_string()));
    }

    let branch_id = resolve_branch_id(&state, &headers);
    let conn = state.pool.clone();
    let id = Uuid::new_v4();
    let title = payload.title.clone();
    let body = payload.body.clone();
    let category = payload.category.clone();
    let tags = match payload.tags.clone() {
        Some(tags) => tags,
        None => Vec::new(),
    };
    let is_published = payload.is_published.unwrap_or(true);

    let (title_c, body_c, category_c, tags_c) = (
        title.clone(),
        body.clone(),
        category.clone(),
        tags.clone(),
    );

    tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                log::error!("DB connection error: {e}");
                return;
            }
        };
        if let Err(e) = diesel::sql_query(
            "INSERT INTO ticket_kb_articles (id, org_id, branch_id, title, body, category, tags, is_published) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind::<diesel::sql_types::Uuid, _>(&id)
        .bind::<diesel::sql_types::Uuid, _>(&Uuid::nil())
        .bind::<diesel::sql_types::Uuid, _>(&branch_id)
        .bind::<diesel::sql_types::Text, _>(&title_c)
        .bind::<diesel::sql_types::Text, _>(&body_c)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(&category_c)
        .bind::<diesel::sql_types::Array<diesel::sql_types::Text>, _>(&tags_c)
        .bind::<diesel::sql_types::Bool, _>(&is_published)
        .execute(&mut db_conn)
        {
            log::error!("Failed to create KB article: {e}");
        }
    })
    .await
    .map_err(|e| (axum::http::StatusCode::INTERNAL_SERVER_ERROR, format!("Task error: {e}")))?;

    Ok(Json(KbArticleRow {
        id,
        title,
        body,
        category,
        tags,
        is_published,
    }))
}
pub(super) async fn get_kb_article(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    let branch_id = resolve_branch_id(&state, &headers);
    let conn = state.pool.clone();

    let row: Option<KbArticleRow> = tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                log::error!("DB connection error: {e}");
                return None;
            }
        };
        #[derive(diesel::QueryableByName)]
        #[diesel(check_for_backend(diesel::pg::Pg))]
        struct Row {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            id: Uuid,
            #[diesel(sql_type = diesel::sql_types::Text)]
            title: String,
            #[diesel(sql_type = diesel::sql_types::Text)]
            body: String,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
            category: Option<String>,
            #[diesel(sql_type = diesel::sql_types::Array<diesel::sql_types::Text>)]
            tags: Vec<String>,
            #[diesel(sql_type = diesel::sql_types::Bool)]
            is_published: bool,
        }
        diesel::sql_query(
            "SELECT id, title, body, category, tags, is_published FROM ticket_kb_articles WHERE id = $1 AND branch_id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(&id)
        .bind::<diesel::sql_types::Uuid, _>(&branch_id)
        .get_result::<Row>(&mut db_conn)
        .ok()
        .map(|r| KbArticleRow {
            id: r.id,
            title: r.title,
            body: r.body,
            category: r.category,
            tags: r.tags,
            is_published: r.is_published,
        })
    })
    .await
    .unwrap_or(None);

    match row {
        Some(r) => Json(r).into_response(),
        None => (axum::http::StatusCode::NOT_FOUND, "KB article not found").into_response(),
    }
}
pub(super) async fn update_kb_article(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(payload): Json<NewKbArticleRequest>,
) -> Result<Json<KbArticleRow>, (axum::http::StatusCode, String)> {
    let branch_id = resolve_branch_id(&state, &headers);
    let conn = state.pool.clone();
    let title = payload.title.clone();
    let body = payload.body.clone();
    let category = payload.category.clone();
    let tags = match payload.tags.clone() {
        Some(tags) => tags,
        None => Vec::new(),
    };
    let is_published = payload.is_published.unwrap_or(true);

    let (title_c, body_c, category_c, tags_c) = (
        title.clone(),
        body.clone(),
        category.clone(),
        tags.clone(),
    );

    let updated = tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                log::error!("DB connection error: {e}");
                return 0;
            }
        };
        diesel::sql_query(
            "UPDATE ticket_kb_articles SET title = $1, body = $2, category = $3, tags = $4, is_published = $5, updated_at = NOW() WHERE id = $6 AND branch_id = $7",
        )
        .bind::<diesel::sql_types::Text, _>(&title_c)
        .bind::<diesel::sql_types::Text, _>(&body_c)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(&category_c)
        .bind::<diesel::sql_types::Array<diesel::sql_types::Text>, _>(&tags_c)
        .bind::<diesel::sql_types::Bool, _>(&is_published)
        .bind::<diesel::sql_types::Uuid, _>(&id)
        .bind::<diesel::sql_types::Uuid, _>(&branch_id)
        .execute(&mut db_conn)
        .unwrap_or(0)
    })
    .await
    .map_err(|e| (axum::http::StatusCode::INTERNAL_SERVER_ERROR, format!("Task error: {e}")))?;

    if updated == 0 {
        return Err((axum::http::StatusCode::NOT_FOUND, "KB article not found".to_string()));
    }

    Ok(Json(KbArticleRow {
        id,
        title,
        body,
        category,
        tags,
        is_published,
    }))
}
pub(super) async fn delete_kb_article(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    let branch_id = resolve_branch_id(&state, &headers);
    let conn = state.pool.clone();
    let deleted = match tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                log::error!("DB connection error: {e}");
                return 0;
            }
        };
        diesel::sql_query("DELETE FROM ticket_kb_articles WHERE id = $1 AND branch_id = $2")
            .bind::<diesel::sql_types::Uuid, _>(&id)
            .bind::<diesel::sql_types::Uuid, _>(&branch_id)
            .execute(&mut db_conn)
            .unwrap_or(0)
    })
    .await
    {
        Ok(count) => count,
        Err(e) => {
            log::error!("Delete KB article task error: {e}");
            0
        }
    };

    if deleted == 0 {
        return axum::http::StatusCode::NOT_FOUND.into_response();
    }

    axum::http::StatusCode::NO_CONTENT.into_response()
}

// UI fragments for the ITSM-style tabs in the tickets app.
pub(super) async fn render_ci_list(state: &Arc<TicketsState>, headers: &HeaderMap) -> String {
    let branch_id = resolve_branch_id(state, headers);
    let conn = state.pool.clone();

    let rows = tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                log::error!("DB connection error: {e}");
                return Vec::new();
            }
        };
        #[derive(diesel::QueryableByName)]
        #[diesel(check_for_backend(diesel::pg::Pg))]
        struct Row {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            id: Uuid,
            #[diesel(sql_type = diesel::sql_types::Text)]
            name: String,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
            ci_type: Option<String>,
            #[diesel(sql_type = diesel::sql_types::Text)]
            status: String,
        }
        match diesel::sql_query(
            "SELECT id, name, ci_type, status FROM ticket_cis WHERE branch_id = $1 ORDER BY name ASC LIMIT 100",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .load::<Row>(&mut db_conn)
        {
            Ok(rows) => rows,
            Err(e) => {
                log::error!("Failed to list CIs for tickets UI: {e}");
                Vec::new()
            }
        }
    })
    .await
    .unwrap_or_else(|e| {
        log::error!("List CIs fragment task error: {e}");
        Vec::new()
    });

    if rows.is_empty() {
        return "<div class=\"empty-state\"><p data-i18n=\"tickets-itsm-no-cis\">No CIs configured yet</p></div>".to_string();
    }

    let mut html = String::from(
        "<table class=\"tickets-table\"><thead><tr><th data-i18n=\"tickets-itsm-ci-name\">Name</th><th data-i18n=\"tickets-itsm-ci-type\">Type</th><th data-i18n=\"tickets-table-status\">Status</th></tr></thead><tbody>",
    );
    for r in &rows {
        html.push_str(&format!(
            "<tr data-ci-id=\"{id}\"><td>{name}</td><td>{ci_type}</td><td>{status}</td></tr>",
            id = r.id,
            name = html_escape(&r.name),
            ci_type = html_escape(r.ci_type.as_deref().unwrap_or("-")),
            status = html_escape(&r.status),
        ));
    }
    html.push_str("</tbody></table>");
    html
}
