use super::*;

pub async fn handle_export_citations<S: ResearchState>(
    State(state): State<Arc<S>>,
    headers: axum::http::HeaderMap,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> axum::response::Response {
    let query = params.get("q").cloned().unwrap_or_else(String::new);

    if query.trim().is_empty() {
        return Html(
            "<script>alert('No search results to export. Run a search first.');</script>"
                .to_string(),
        )
        .into_response();
    }

    let conn = state.db_pool().clone();
    let scope = bot_scope_clause(&state.resolve_scope(&headers));
    let search_pattern = format!("%{}%", query.to_lowercase());

    let docs = tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                log::error!("DB connection error: {e}");
                return Vec::new();
            }
        };

        diesel::sql_query(format!(
            "SELECT id, file_path, collection_name, metadata FROM kb_documents WHERE (LOWER(file_path) LIKE $1 OR metadata::text ILIKE $1){} ORDER BY file_path ASC LIMIT 20",
            scope
        ))
        .bind::<diesel::sql_types::Text, _>(&search_pattern)
        .load::<KbDocumentRow>(&mut db_conn)
        .unwrap_or_else(|e| {
            log::warn!("Failed to load cited documents: {e}");
            Vec::new()
        })
    })
    .await
    .unwrap_or_else(|e| {
        log::warn!("Citation export task failed: {e}");
        Vec::new()
    });

    let docs: Vec<KbDocumentRow> = docs
        .into_iter()
        .filter(row_visible_in_search)
        .collect();
    if params.get("format").is_some_and(|format| format == "json") {
        return Json(serde_json::json!({
            "bibtex": render_citations_bibtex(&docs),
            "count": docs.len(),
        }))
        .into_response();
    }

    Html(render_citations_html(&docs)).into_response()
}

/// Build a JavaScript string literal that is safe to embed in an inline HTML
/// `<script>` element.
///
/// `serde_json::to_string` emits a valid JS/JSON string literal (escaping
/// quotes, backslashes and control characters), but leaves `<`, `>`, `&` and
/// U+2028/U+2029 as raw characters. In an inline script those are dangerous:
/// `</script>` terminates the element and lets DB-sourced text escape into the
/// surrounding HTML document, while U+2028/U+2029 are JavaScript line
/// terminators. Replacing each with a `\uXXXX` escape keeps both parsers from
/// being tricked while leaving the runtime string value unchanged.
fn js_string_literal(s: &str) -> String {
    let literal = match serde_json::to_string(s) {
        Ok(literal) => literal,
        Err(_) => "\"\"".to_string(),
    };
    literal
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Render the citation-export response. Kept separate from the handler so the
/// escaping of DB-sourced fields can be exercised by unit tests.
fn render_citations_bibtex(docs: &[KbDocumentRow]) -> String {
    let mut bibtex = String::new();
    for (i, doc) in docs.iter().enumerate() {
        bibtex.push_str(&format!("@misc{{research_{},\n", i));
        bibtex.push_str(&format!("  title = {{{}}},\n", doc.file_path));
        bibtex.push_str(&format!("  note = {{{}}},\n", doc.collection_name));
        bibtex.push_str("}\n\n");
    }
    bibtex
}

fn render_citations_html(docs: &[KbDocumentRow]) -> String {
    let bibtex = render_citations_bibtex(docs);
    let bibtex_js = js_string_literal(&bibtex);
    let count = docs.len();
    format!(
        "<script>navigator.clipboard.writeText({bibtex_js}).then(function(){{alert('BibTeX for {count} results copied to clipboard');}});</script>"
    )
}
/// SQL and optional bind value for the Sources pane category filter.
///
/// `all`, `kb` and `knowledge` list the whole knowledge base in the caller's
/// scope; `web` lists documents that carry a URL in their metadata; `docs` is
/// the complementary "Documents" category (everything that is not a web
/// source); any other value filters on the collection name. Kept separate from
/// the handler so the branch selection is testable without a database (#3350).
pub(super) fn sources_query(category: &str, scope: &str) -> (String, Option<String>) {
    let category = category.trim().to_ascii_lowercase();
    match category.as_str() {
        "" | "all" | "kb" | "knowledge" => (
            format!(
                "SELECT id, file_path, collection_name, metadata FROM kb_documents WHERE 1 = 1{} ORDER BY file_path ASC LIMIT 50",
                scope
            ),
            None,
        ),
        "web" => (
            format!(
                "SELECT id, file_path, collection_name, metadata FROM kb_documents WHERE ((metadata ? 'url') OR (metadata ? 'source_url') OR (metadata ? 'href')){} ORDER BY file_path ASC LIMIT 50",
                scope
            ),
            None,
        ),
        "docs" | "documents" => (
            format!(
                "SELECT id, file_path, collection_name, metadata FROM kb_documents WHERE (NOT COALESCE(((metadata ? 'url') OR (metadata ? 'source_url') OR (metadata ? 'href')), FALSE)){} ORDER BY file_path ASC LIMIT 50",
                scope
            ),
            None,
        ),
        _ => (
            format!(
                "SELECT id, file_path, collection_name, metadata FROM kb_documents WHERE collection_name ILIKE $1{} ORDER BY file_path ASC LIMIT 50",
                scope
            ),
            Some(format!("%{category}%")),
        ),
    }
}

pub async fn handle_sources<S: ResearchState>(
    State(state): State<Arc<S>>,
    headers: axum::http::HeaderMap,
    axum::extract::Query(params): axum::extract::Query<SearchQuery>,
) -> impl IntoResponse {
    let category = params.category.or(params.q).unwrap_or_default();
    let conn = state.db_pool().clone();
    let scope = bot_scope_clause(&state.resolve_scope(&headers));

    let sources: Vec<KbDocumentRow> = tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                log::error!("DB connection error: {}", e);
                return Vec::new();
            }
        };

        let (sql, bind) = sources_query(&category, &scope);
        if let Some(pattern) = bind {
            diesel::sql_query(sql)
                .bind::<diesel::sql_types::Text, _>(pattern)
                .load::<KbDocumentRow>(&mut db_conn)
        } else {
            diesel::sql_query(sql).load::<KbDocumentRow>(&mut db_conn)
        }
        .unwrap_or_else(|e| {
            log::warn!("Failed to load research sources: {e}");
            Vec::new()
        })
    })
    .await
    .unwrap_or_else(|e| {
        log::warn!("Research sources task failed: {e}");
        Vec::new()
    });

    let sources: Vec<KbDocumentRow> = sources
        .into_iter()
        .filter(row_visible_in_search)
        .collect();
    let mut html = String::from(r#"<div class="sources-list-inner">"#);
    if sources.is_empty() {
        html.push_str(
            r#"<div class="sources-empty" data-i18n="research-sources-empty">No sources</div>"#,
        );
    } else {
        for (index, doc) in sources.iter().enumerate() {
            html.push_str(&format_source_item(doc, index + 1));
        }
    }
    html.push_str("</div>");
    Html(html)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct SavedReference {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct SavedItemContent {
    pub answer: String,
    #[serde(default)]
    pub sources: Vec<SavedReference>,
}

fn field_text(value: &serde_json::Value, keys: &[&str]) -> String {
    for key in keys {
        if let Some(text) = value.get(*key).and_then(|v| v.as_str()) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    String::new()
}

pub(super) fn normalize_saved_references(payload: &serde_json::Value) -> Vec<SavedReference> {
    let Some(raw) = payload
        .get("sources")
        .or_else(|| payload.get("references"))
        .and_then(|value| value.as_array())
    else {
        return Vec::new();
    };
    let mut references = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for entry in raw {
        let reference = if let Some(title) = entry.as_str() {
            SavedReference {
                id: String::new(),
                title: title.trim().to_string(),
                url: String::new(),
                snippet: String::new(),
            }
        } else {
            let id = field_text(entry, &["id", "source_id", "document_id"]);
            let url = field_text(entry, &["url", "href", "source_url"]);
            let title = field_text(entry, &["title", "name", "label"]);
            let snippet = field_text(entry, &["snippet", "summary", "passage"]);
            let title = if title.is_empty() { url.clone() } else { title };
            SavedReference {
                id,
                title,
                url,
                snippet,
            }
        };
        if reference.id.is_empty() && reference.url.is_empty() && reference.title.is_empty() {
            continue;
        }
        let key = if !reference.id.is_empty() {
            format!("id:{}", reference.id)
        } else if !reference.url.is_empty() {
            format!("url:{}", reference.url)
        } else {
            format!("title:{}", reference.title)
        };
        if !seen.insert(key) {
            continue;
        }
        references.push(reference);
        if references.len() >= 60 {
            break;
        }
    }
    references
}

pub(super) fn encode_saved_item_content(answer: &str, sources: Vec<SavedReference>) -> String {
    serde_json::to_string(&SavedItemContent {
        answer: answer.to_string(),
        sources,
    })
    .unwrap_or_else(|e| {
        log::warn!("Failed to encode saved research item content: {e}");
        answer.to_string()
    })
}

pub(super) fn decode_saved_item_content(content: &str) -> (String, Vec<SavedReference>) {
    match serde_json::from_str::<SavedItemContent>(content) {
        Ok(saved) => (saved.answer, saved.sources),
        Err(_) => match serde_json::from_str::<serde_json::Value>(content) {
            Ok(value @ serde_json::Value::Object(_)) => {
                if let Some(answer) = value.get("answer").and_then(|v| v.as_str()) {
                    (answer.to_string(), normalize_saved_references(&value))
                } else {
                    (content.to_string(), Vec::new())
                }
            }
            _ => (content.to_string(), Vec::new()),
        },
    }
}

pub(super) fn is_safe_reference_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}
pub async fn handle_collections_save<S: ResearchState>(
    State(state): State<Arc<S>>,
    headers: axum::http::HeaderMap,
    Json(payload): Json<serde_json::Value>,
) -> axum::response::Response {
    let Some(scope) = state.resolve_scope(&headers) else {
        return (StatusCode::FORBIDDEN, Json(serde_json::json!({
            "ok": false, "saved": false, "error": "tenant_scope_unavailable"
        }))).into_response();
    };
    let Some(collection_id) = payload.get("collection_id").and_then(|v| v.as_str()).and_then(|s| uuid::Uuid::parse_str(s.trim()).ok()) else {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({
            "ok": false, "saved": false, "error": "collection_id_required"
        }))).into_response();
    };
    let title = payload
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("Untitled")
        .to_string();
    let answer = payload
        .get("content")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if answer.is_empty() {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({
                "ok": false,
                "saved": false,
                "error": "content_required"
            })),
        )
            .into_response();
    }
    let url = payload
        .get("url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let references = normalize_saved_references(&payload);
    let stored_content = encode_saved_item_content(answer, references);
    let bot_id = scope.bot_id;
    let pool = state.db_pool().clone();
    let res = tokio::task::spawn_blocking(move || -> Result<Option<uuid::Uuid>, String> {
        let mut conn = pool
            .get()
            .map_err(|e| format!("DB connection error: {e}"))?;
        let id = uuid::Uuid::new_v4();
        let inserted = diesel::sql_query(
            "INSERT INTO research_collection_items (id, bot_id, collection_id, title, content, url, created_at)
             SELECT $1, $2, c.id, $3, $4, $5, NOW()
             FROM kb_collections c
             WHERE c.id = $6 AND c.bot_id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .bind::<diesel::sql_types::Text, _>(&title)
        .bind::<diesel::sql_types::Text, _>(&stored_content)
        .bind::<diesel::sql_types::Text, _>(&url)
        .bind::<diesel::sql_types::Uuid, _>(collection_id)
        .execute(&mut conn)
        .map_err(|e| format!("research collection save failed: {e}"))?;
        Ok(if inserted == 0 { None } else { Some(id) })
    })
    .await;

    match res {
        Ok(Ok(Some(id))) => Json(serde_json::json!({
            "ok": true,
            "saved": true,
            "id": id.to_string(),
            "collection_id": collection_id.to_string()
        }))
        .into_response(),
        Ok(Ok(None)) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "ok": false,
                "saved": false,
                "error": "collection_not_found"
            })),
        )
            .into_response(),
        Ok(Err(e)) => {
            log::error!("{e}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({
                    "ok": false,
                    "saved": false,
                    "error": "save_failed"
                })),
            )
                .into_response()
        }
        Err(e) => {
            log::error!("research collection save join failed: {e}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({
                    "ok": false,
                    "saved": false,
                    "error": "internal"
                })),
            )
                .into_response()
        }
    }
}
pub(super) fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
#[path = "handle_export_citations_tests.rs"]
mod tests;
