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

pub async fn handle_collections_save<S: ResearchState>(
    State(state): State<Arc<S>>,
    headers: axum::http::HeaderMap,
    Json(payload): Json<serde_json::Value>,
) -> impl IntoResponse {
    let Some(scope) = state.resolve_scope(&headers) else {
        return Json(serde_json::json!({ "ok": false, "error": "tenant_scope_unavailable" }));
    };
    let bot_id = scope.bot_id;
    let pool = state.db_pool().clone();
    let collection_id = payload
        .get("collection_id")
        .and_then(|v| v.as_str())
        .and_then(|s| uuid::Uuid::parse_str(s).ok());
    let title = payload
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Untitled")
        .to_string();
    let content = payload
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let url = payload
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let res = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| e.to_string())?;
        let id = uuid::Uuid::new_v4();
        diesel::sql_query(
            "INSERT INTO research_collection_items (id, bot_id, collection_id, title, content, url, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, NOW())",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(collection_id)
        .bind::<diesel::sql_types::Text, _>(&title)
        .bind::<diesel::sql_types::Text, _>(&content)
        .bind::<diesel::sql_types::Text, _>(&url)
        .execute(&mut conn)
        .map_err(|e| e.to_string())
    })
    .await;

    match res {
        Ok(Ok(_)) => Json(serde_json::json!({ "ok": true, "saved": true })),
        Ok(Err(e)) => {
            log::error!("research collection save failed: {e}");
            Json(serde_json::json!({ "ok": false, "error": "save_failed" }))
        }
        Err(e) => {
            log::error!("research collection save join failed: {e}");
            Json(serde_json::json!({ "ok": false, "error": "internal" }))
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
mod tests {
    use super::*;

    fn malicious_doc(file_path: &str, collection_name: &str) -> KbDocumentRow {
        KbDocumentRow {
            id: "test-id".to_string(),
            file_path: file_path.to_string(),
            collection_name: collection_name.to_string(),
            metadata: None,
        }
    }

    #[test]
    fn closing_script_tag_cannot_break_out() {
        let html =
            render_citations_html(&[malicious_doc("x</script><img onerror=alert(1)>", "notes")]);
        assert!(
            !html.contains("</script><img"),
            "raw breakout sequence leaked: {html}"
        );
        assert!(
            !html[..html.len() - "</script>".len()].contains("</script>"),
            "an inner </script> closed the element early: {html}"
        );
        assert!(html.contains("\\u003c/script\\u003e"));
    }

    #[test]
    fn img_onerror_cannot_break_out() {
        let literal = js_string_literal("<img src=x onerror=alert(1)>");
        assert!(!literal.contains('<'), "raw '<' leaked: {literal}");
        assert!(!literal.contains('>'), "raw '>' leaked: {literal}");
        assert!(literal.contains("\\u003cimg src=x onerror=alert(1)\\u003e"));
    }

    #[test]
    fn quotes_are_valid_js_string_literal() {
        let literal = js_string_literal("say \"hi\" and 'bye' & <tag>");
        assert!(literal.starts_with('"') && literal.ends_with('"'));
        assert!(
            literal.contains("\\\""),
            "quotes were not escaped: {literal}"
        );
        assert!(
            literal.contains("\\u0026"),
            "ampersand not escaped: {literal}"
        );
        assert!(!literal.contains('<') && !literal.contains('>'));
    }

    #[test]
    fn line_separators_are_escaped() {
        let literal = js_string_literal("a\u{2028}b\u{2029}c");
        assert!(
            !literal.contains('\u{2028}'),
            "raw U+2028 leaked: {literal}"
        );
        assert!(
            !literal.contains('\u{2029}'),
            "raw U+2029 leaked: {literal}"
        );
        assert!(literal.contains("\\u2028"));
        assert!(literal.contains("\\u2029"));
    }

    #[test]
    fn full_pipeline_from_db_fields_is_safe() {
        let docs = [
            malicious_doc("../../</script><svg onload=alert(1)>", "col\"&<x>\u{2028}"),
            malicious_doc("normal.txt", "safe"),
        ];
        let html = render_citations_html(&docs);
        let script_body_end = html.rfind("</script>").unwrap_or(html.len());
        let script_body = &html[..script_body_end];
        // The wrapper's own `<script>` opening tag is expected; what matters
        // is that no DB-sourced literal `<`, `>` or `</script>` survives.
        for dangerous in ["</script>", "<svg", "<img"] {
            assert!(
                !script_body.contains(dangerous),
                "DB text broke out of script body via {dangerous}: {html}"
            );
        }
        assert!(
            !script_body.contains("&"),
            "raw ampersand in script body: {html}"
        );
        assert!(!script_body.contains('\u{2028}'));
        assert!(!script_body.contains('\u{2029}'));
    }
}

#[cfg(test)]
mod sources_tests {
    use super::*;

    #[test]
    fn all_categories_skip_the_collection_filter() {
        let (sql, bind) = sources_query("all", " AND bot_id = 'x'");
        assert!(!sql.contains("collection_name ILIKE"));
        assert!(sql.contains("bot_id = 'x'"));
        assert!(bind.is_none());

        let (empty_sql, empty_bind) = sources_query("", "");
        assert!(!empty_sql.contains("collection_name ILIKE"));
        assert!(empty_bind.is_none());
    }

    #[test]
    fn knowledge_aliases_list_the_whole_knowledge_base() {
        for category in ["kb", "Knowledge"] {
            let (sql, bind) = sources_query(category, " AND bot_id = 'x'");
            assert!(!sql.contains("collection_name ILIKE"), "{category}");
            assert!(sql.contains("bot_id = 'x'"), "{category}");
            assert!(bind.is_none(), "{category}");
        }
    }

    #[test]
    fn the_web_category_lists_documents_that_carry_a_url() {
        let (sql, bind) = sources_query("Web", " AND bot_id = 'x'");
        assert!(sql.contains("metadata ? 'url'"));
        assert!(sql.contains("metadata ? 'source_url'"));
        assert!(sql.contains("metadata ? 'href'"));
        assert!(sql.contains("bot_id = 'x'"));
        assert!(bind.is_none());
    }

    #[test]
    fn the_documents_category_lists_non_web_sources() {
        for category in ["docs", "Documents"] {
            let (sql, bind) = sources_query(category, " AND bot_id = 'x'");
            assert!(!sql.contains("collection_name ILIKE"), "{category}");
            assert!(sql.contains("NOT COALESCE"), "{category}");
            assert!(sql.contains("metadata ? 'url'"), "{category}");
            assert!(sql.contains("bot_id = 'x'"), "{category}");
            assert!(bind.is_none(), "{category}");
        }
    }

    #[test]
    fn a_collection_category_filters_on_the_collection_name() {
        let (sql, bind) = sources_query("contracts", " AND bot_id = 'x'");
        assert!(sql.contains("collection_name ILIKE $1"));
        assert!(sql.contains("bot_id = 'x'"));
        assert_eq!(bind.as_deref(), Some("%contracts%"));
    }
}
