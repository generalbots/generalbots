use super::*;
use botlib::kb_scope::KbTenantScope;

/// A research bot paired with the tenant branch that owns it, resolved from
/// the caller's verified claims rather than from a process-global default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResearchScope {
    pub bot_id: uuid::Uuid,
    pub branch_id: uuid::Uuid,
}

/// Pure authorization of a resolved bot against the caller's verified branch.
/// A bot may only be used when the caller branch is known and matches the
/// bot's owner; an unverifiable or mismatched caller is always denied so no
/// knowledge-base row can cross tenants.
pub fn authorize_scope(
    scope: ResearchScope,
    caller_branch: Option<uuid::Uuid>,
) -> Option<ResearchScope> {
    match caller_branch {
        Some(branch) if branch == scope.branch_id => Some(scope),
        _ => None,
    }
}

/// Resolves the caller's research scope from verified JWT claims or an opaque
/// suite session resolved to its organization's active branch.
///
/// The bot is selected by the signed `branch_id` claim, never by the
/// process-global `is_default_for_branch` lookup: every branch has a default
/// bot, so a global lookup let one tenant read another tenant's knowledge
/// base. Returns `None` when the token is missing/invalid or when that branch
/// has no default bot; callers MUST deny the request on `None`.
pub fn resolve_research_scope(
    pool: &DbPool,
    headers: &axum::http::HeaderMap,
) -> Option<ResearchScope> {
    let mut conn = pool.get().ok()?;
    // Accept both signed JWT claims and opaque `gb_*` suite sessions resolved
    // through the auth session cache, like the other tenant-scoped modules.
    let caller_branch = botsecurity_core::tenant::branch_from_request(headers, &mut conn)?;

    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct ScopeRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: uuid::Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        branch_id: uuid::Uuid,
    }

    let row = diesel::sql_query(
        "SELECT id, branch_id FROM bots \
         WHERE branch_id = $1 AND is_default_for_branch = TRUE \
         ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(caller_branch)
    .get_result::<ScopeRow>(&mut conn)
    .ok()?;

    authorize_scope(
        ResearchScope {
            bot_id: row.id,
            branch_id: row.branch_id,
        },
        Some(caller_branch),
    )
}

/// Builds the SQL fragment that constrains a KB query to the caller's tenant.
/// `scope` is `None` only when the caller's tenant could not be verified, in
/// which case the fragment denies every row. An empty fragment would expose
/// the whole knowledge base and is never returned. The bot id is a validated
/// `Uuid`, so its display form cannot inject SQL.
pub fn bot_scope_clause(scope: &Option<ResearchScope>) -> String {
    match scope {
        Some(s) => format!(" AND bot_id = '{}'", s.bot_id),
        None => " AND 1 = 0".to_string(),
    }
}

pub async fn handle_source_counts<S: ResearchState>(
    State(state): State<Arc<S>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let conn = state.db_pool().clone();
    let scope = bot_scope_clause(&state.resolve_scope(&headers));

    let (all, web) = tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                log::error!("DB connection error: {}", e);
                return (0i64, 0i64);
            }
        };

        let total: i64 = diesel::sql_query(format!(
            "SELECT COUNT(*) AS n FROM kb_documents WHERE 1 = 1{}",
            scope
        ))
        .get_result::<SourceCountRow>(&mut db_conn)
        .map(|r| r.n)
        .unwrap_or(0);

        // Web sources are the documents that carry a URL in their metadata;
        // the pane's "Documents" count is everything else.
        let web: i64 = diesel::sql_query(format!(
            "SELECT COUNT(*) AS n FROM kb_documents WHERE ((metadata ? 'url') OR (metadata ? 'source_url') OR (metadata ? 'href')){}",
            scope
        ))
        .get_result::<SourceCountRow>(&mut db_conn)
        .map(|r| r.n)
        .unwrap_or(0);

        (total, web)
    })
    .await
    .unwrap_or((0, 0));

    let docs = all.saturating_sub(web);
    Json(serde_json::json!({
        "all": all,
        "web": web,
        "docs": docs,
        "kb": all,
    }))
}
pub async fn handle_list_collections<S: ResearchState>(
    State(state): State<Arc<S>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let conn = state.db_pool().clone();
    let scope = bot_scope_clause(&state.resolve_scope(&headers));

    let collections = tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                log::error!("DB connection error: {}", e);
                return Vec::new();
            }
        };

        let result: Result<Vec<CollectionRow>, _> = diesel::sql_query(format!(
            "SELECT id, name, folder_path, document_count::bigint AS document_count FROM kb_collections WHERE 1 = 1{} ORDER BY name ASC",
            scope
        ))
        .load(&mut db_conn);

        match result {
            Ok(colls) => colls,
            Err(e) => {
                log::error!("Failed to load research collections: {}", e);
                Vec::new()
            }
        }
    })
    .await
    .unwrap_or_else(|e| {
        log::warn!("Research collections task failed: {e}");
        Vec::new()
    });

    let mut html = String::new();

    for c in &collections {
        html.push_str("<div class=\"collection-item\" data-id=\"");
        html.push_str(&html_escape(&c.id.to_string()));
        html.push_str("\">");
        html.push_str("<div class=\"collection-icon\"></div>");
        html.push_str("<div class=\"collection-info\">");
        html.push_str("<span class=\"collection-name\">");
        html.push_str(&html_escape(&c.name));
        html.push_str("</span>");
        html.push_str("<span class=\"collection-desc\">");
        html.push_str(&html_escape(&c.folder_path));
        html.push_str(" · ");
        html.push_str(&c.document_count.to_string());
        html.push_str(" documents</span>");
        html.push_str("</div>");
        html.push_str("<button class=\"btn-icon-sm\" hx-get=\"/api/ui/research/collections/");
        html.push_str(&html_escape(&c.id.to_string()));
        html.push_str("\" hx-target=\"#main-results\">");
        html.push_str("<svg width=\"16\" height=\"16\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\"><polyline points=\"9 18 15 12 9 6\"></polyline></svg>");
        html.push_str("</button>");
        html.push_str("</div>");
    }

    if collections.is_empty() {
        html.push_str("<div class=\"empty-state\">");
        html.push_str("<p>No collections yet</p>");
        html.push_str("<p class=\"hint\">Create a collection to organize your knowledge base</p>");
        html.push_str("</div>");
    }

    Html(html)
}
pub async fn handle_create_collection<S: ResearchState>(
    State(state): State<Arc<S>>,
    headers: axum::http::HeaderMap,
    Json(payload): Json<NewCollectionRequest>,
) -> impl IntoResponse {
    let Some(scope) = state.resolve_scope(&headers) else {
        return Html(String::new());
    };
    let bot_id = scope.bot_id;
    // The friendly name is caller-supplied; the bot/branch pair is not. Derive
    // the physical collection name from the verified scope so two tenants can
    // never collide on the same `kb_<name>` collection (issue #2818).
    let Some(kb_scope) = KbTenantScope::new(bot_id, scope.branch_id) else {
        log::warn!("Refusing KB collection creation without a verified tenant scope");
        return Html(String::new());
    };
    let conn = state.db_pool().clone();
    let id = uuid::Uuid::new_v4();
    let name = payload.name.clone();
    let description = payload.description.unwrap_or_else(String::new);
    let qdrant_collection = kb_scope.collection_name(&name);

    let id_clone = id;
    let name_clone = name.clone();
    let folder_clone = description.clone();
    let folder_for_closure = folder_clone.clone();

    let _ = tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                log::error!("DB connection error: {}", e);
                return;
            }
        };

        let _ = diesel::sql_query(
            "INSERT INTO kb_collections (id, bot_id, name, folder_path, qdrant_collection, document_count) VALUES ($1, $2, $3, $4, $5, 0)",
        )
        .bind::<diesel::sql_types::Uuid, _>(&id_clone)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(Some(bot_id))
        .bind::<diesel::sql_types::Text, _>(&name)
        .bind::<diesel::sql_types::Text, _>(&folder_for_closure)
        .bind::<diesel::sql_types::Text, _>(&qdrant_collection)
        .execute(&mut db_conn);
    })
    .await;

    let mut html = String::new();
    html.push_str("<div class=\"collection-item new-item\" data-id=\"");
    html.push_str(&html_escape(&id_clone.to_string()));
    html.push_str("\">");
    html.push_str("<div class=\"collection-icon\"></div>");
    html.push_str("<div class=\"collection-info\">");
    html.push_str("<span class=\"collection-name\">");
    html.push_str(&html_escape(&name_clone));
    html.push_str("</span>");
    html.push_str("<span class=\"collection-desc\">");
    html.push_str(&html_escape(&folder_clone));
    html.push_str("</span>");
    html.push_str("</div>");
    html.push_str("</div>");

    Html(html)
}
#[derive(Debug, diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct CollectionIdentityRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: uuid::Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
}

#[derive(Debug, diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct SavedCollectionItemRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: uuid::Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    title: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    content: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    url: String,
}

struct CollectionContents {
    id: uuid::Uuid,
    name: String,
    documents: Vec<KbDocumentRow>,
    saved_items: Vec<SavedCollectionItemRow>,
}

enum CollectionReadFailure {
    NotFound,
    Storage(String),
}

fn collection_error_response(
    status: StatusCode,
    message_key: &str,
    fallback: &str,
) -> axum::response::Response {
    let html = format!(
        r#"<div class="collection-results collection-error" role="alert" aria-live="assertive" data-collection-read-error="true"><p data-i18n="{}">{}</p></div>"#,
        html_escape(message_key),
        html_escape(fallback)
    );
    (status, Html(html)).into_response()
}

fn render_saved_collection_item(item: &SavedCollectionItemRow) -> String {
    let (answer, references) =
        super::handle_export_citations::decode_saved_item_content(&item.content);
    let mut html = format!(
        "<article class=\"collection-saved-item\" data-saved-item-id=\"{}\"><h4 class=\"collection-saved-title\">{}</h4><div class=\"collection-saved-answer\">{}</div>",
        html_escape(&item.id.to_string()),
        html_escape(&item.title),
        html_escape(&answer).replace('\n', "<br>")
    );
    if references.is_empty() && super::handle_export_citations::is_safe_reference_url(&item.url) {
        html.push_str("<div class=\"collection-saved-answer\"><a href=\"");
        html.push_str(&html_escape(&item.url));
        html.push_str("\" target=\"_blank\" rel=\"noopener noreferrer\">");
        html.push_str(&html_escape(&item.url));
        html.push_str("</a></div>");
    }
    if !references.is_empty() {
        html.push_str("<ul class=\"collection-saved-references\">");
        for reference in &references {
            let label = if reference.title.is_empty() { reference.url.as_str() } else { reference.title.as_str() };
            let mut rendered = if super::handle_export_citations::is_safe_reference_url(&reference.url) {
                format!(
                    "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{}</a>",
                    html_escape(&reference.url),
                    html_escape(label)
                )
            } else {
                format!("<span>{}</span>", html_escape(label))
            };
            if !reference.snippet.is_empty() {
                rendered.push_str(&format!("<p>{}</p>", html_escape(&reference.snippet)));
            }
            html.push_str(&format!("<li class=\"collection-saved-reference\">{rendered}</li>"));
        }
        html.push_str("</ul>");
    }
    html.push_str("</article>");
    html
}

pub async fn handle_get_collection<S: ResearchState>(
    State(state): State<Arc<S>>,
    headers: axum::http::HeaderMap,
    Path(id): Path<String>,
) -> axum::response::Response {
    let Some(scope) = state.resolve_scope(&headers) else {
        return collection_error_response(StatusCode::FORBIDDEN, "research-collection-not-found", "Collection not found.");
    };
    let collection_id = match uuid::Uuid::parse_str(id.trim()) {
        Ok(value) => value,
        Err(_) => return collection_error_response(StatusCode::BAD_REQUEST, "research-collection-not-found", "Collection not found."),
    };
    let conn = state.db_pool().clone();
    let loaded = tokio::task::spawn_blocking(move || -> Result<CollectionContents, CollectionReadFailure> {
        let mut db_conn = conn.get().map_err(|e| CollectionReadFailure::Storage(format!("DB connection error: {e}")))?;
        let collection = diesel::sql_query("SELECT id, name FROM kb_collections WHERE id = $1 AND bot_id = $2")
            .bind::<diesel::sql_types::Uuid, _>(collection_id)
            .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
            .get_result::<CollectionIdentityRow>(&mut db_conn)
            .optional()
            .map_err(|e| CollectionReadFailure::Storage(format!("Failed to load collection: {e}")))?;
        let Some(collection) = collection else {
            return Err(CollectionReadFailure::NotFound);
        };
        let documents = diesel::sql_query(
            "SELECT id, file_path, collection_name, metadata FROM kb_documents
             WHERE collection_name = $1 AND bot_id = $2
             ORDER BY file_path ASC LIMIT 50",
        )
        .bind::<diesel::sql_types::Text, _>(&collection.name)
        .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
        .load::<KbDocumentRow>(&mut db_conn)
        .map_err(|e| CollectionReadFailure::Storage(format!("Failed to load collection documents: {e}")))?;
        let saved_items = diesel::sql_query(
            "SELECT i.id, i.title, i.content, i.url
             FROM research_collection_items i
             WHERE i.bot_id = $1 AND i.collection_id = $2
               AND NOT EXISTS (
                   SELECT 1 FROM research_shares s
                   WHERE s.id = i.id AND s.bot_id = i.bot_id
               )
             ORDER BY i.created_at ASC, i.id ASC",
        )
        .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
        .bind::<diesel::sql_types::Uuid, _>(collection_id)
        .load::<SavedCollectionItemRow>(&mut db_conn)
        .map_err(|e| CollectionReadFailure::Storage(format!("Failed to load collection items: {e}")))?;
        Ok(CollectionContents {
            id: collection.id,
            name: collection.name,
            documents,
            saved_items,
        })
    })
    .await;

    match loaded {
        Ok(Ok(mut contents)) => {
            contents.documents.retain(row_visible_in_search);
            let mut html = String::new();
            html.push_str("<div class=\"collection-results\" data-collection-id=\"");
            html.push_str(&html_escape(&contents.id.to_string()));
            html.push_str("\" data-collection-name=\"");
            html.push_str(&html_escape(&contents.name));
            html.push_str("\"><div class=\"results-header\"><h3>Collection Contents</h3><span class=\"result-count\">");
            html.push_str(&(contents.documents.len() + contents.saved_items.len()).to_string());
            html.push_str(" documents</span></div><div class=\"results-list\">");
            if contents.documents.is_empty() && contents.saved_items.is_empty() {
                html.push_str("<div class=\"empty-state\"><p>No documents in this collection</p><p class=\"hint\">Add documents to build your knowledge base</p></div>");
            } else {
                for doc in &contents.documents {
                    html.push_str(&format_search_result(doc));
                }
                for item in &contents.saved_items {
                    html.push_str(&render_saved_collection_item(item));
                }
            }
            html.push_str("</div></div>");
            Html(html).into_response()
        }
        Ok(Err(CollectionReadFailure::NotFound)) => collection_error_response(StatusCode::NOT_FOUND, "research-collection-not-found", "Collection not found."),
        Ok(Err(CollectionReadFailure::Storage(message))) => {
            log::error!("{message}");
            collection_error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "research-collection-load-failed",
                "Could not load this collection. Your current results are still shown.",
            )
        }
        Err(e) => {
            log::error!("Collection documents task failed: {e}");
            collection_error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "research-collection-load-failed",
                "Could not load this collection. Your current results are still shown.",
            )
        }
    }
}

#[cfg(test)]
#[path = "bot_scope_clause_tests.rs"]
mod tests;
