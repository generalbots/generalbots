use super::*;

pub(super) async fn render_kb_list(state: &Arc<TicketsState>, headers: &HeaderMap) -> String {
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
            title: String,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
            category: Option<String>,
        }
        match diesel::sql_query(
            "SELECT id, title, category FROM ticket_kb_articles WHERE branch_id = $1 AND is_published = TRUE ORDER BY title ASC LIMIT 100",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .load::<Row>(&mut db_conn)
        {
            Ok(rows) => rows,
            Err(e) => {
                log::error!("Failed to list KB articles for tickets UI: {e}");
                Vec::new()
            }
        }
    })
    .await
    .unwrap_or_else(|e| {
        log::error!("List KB articles fragment task error: {e}");
        Vec::new()
    });

    if rows.is_empty() {
        return "<div class=\"empty-state\"><p data-i18n=\"tickets-itsm-no-kb\">No KB articles yet</p></div>".to_string();
    }

    let mut html = String::from("<div class=\"kb-articles-list\">");
    for r in &rows {
        html.push_str(&format!(
            "<div class=\"kb-article-item\" data-article-id=\"{id}\"><h4><a href=\"/api/ui/tickets/kb/{id}\" target=\"_blank\" rel=\"noopener\">{title}</a></h4><span class=\"badge\">{category}</span></div>",
            id = r.id,
            title = html_escape(&r.title),
            category = html_escape(r.category.as_deref().unwrap_or("General")),
        ));
    }
    html.push_str("</div>");
    html
}
pub(super) async fn render_kb_article(
    state: &Arc<TicketsState>,
    headers: &HeaderMap,
    id: Uuid,
) -> String {
    let branch_id = resolve_branch_id(state, headers);
    let conn = state.pool.clone();
    let row: Option<(Uuid, String, String, Option<String>)> = tokio::task::spawn_blocking(move || {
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
        }
        diesel::sql_query(
            "SELECT id, title, body, category FROM ticket_kb_articles WHERE id = $1 AND branch_id = $2 AND is_published = TRUE",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<Row>(&mut db_conn)
        .ok()
        .map(|r| (r.id, r.title, r.body, r.category))
    })
    .await
    .unwrap_or(None);

    match row {
        Some((article_id, title, body, category)) => format!(
            "<article class=\"kb-article\" data-article-id=\"{}\"><h2>{}</h2><p class=\"kb-article-category\">{}</p><div class=\"kb-article-body\">{}</div></article>",
            article_id,
            html_escape(&title),
            html_escape(category.as_deref().unwrap_or("")),
            html_escape(&body).replace('\n', "<br>"),
        ),
        None => "<div class=\"empty-state\"><p data-i18n=\"tickets-kb-not-found\">KB article not found</p></div>".to_string(),
    }
}
pub fn configure_itsm_ui_routes() -> Router<Arc<TicketsState>> {
    Router::new()
        .route("/api/ui/tickets/cis", get(handle_ci_fragment))
        .route("/api/ui/tickets/kb", get(handle_kb_fragment))
        .route("/api/ui/tickets/kb/:id", get(handle_kb_article_fragment))
}
pub(super) async fn handle_ci_fragment(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    Html(render_ci_list(&state, &headers).await)
}
pub(super) async fn handle_kb_fragment(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    Html(render_kb_list(&state, &headers).await)
}
pub(super) async fn handle_kb_article_fragment(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    Html(render_kb_article(&state, &headers, id).await)
}
