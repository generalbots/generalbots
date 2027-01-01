//! JSON `/api/research` cited KB answer and not-found surface (#4543).

use super::*;
use axum::extract::Query;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Debug, Default, Deserialize)]
pub struct ResearchApiQuery {
    pub q: Option<String>,
    pub query: Option<String>,
    pub limit: Option<usize>,
}

pub(super) fn query_tokens(query: &str) -> Vec<String> {
    let mut tokens: Vec<String> = query
        .split_whitespace()
        .map(|token| {
            token
                .trim_matches(|ch: char| !ch.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|token| token.len() >= 2)
        .filter(|token| {
            !matches!(
                token.as_str(),
                "a" | "an" | "and" | "are" | "as" | "at" | "be" | "by" | "do" | "does" | "for"
                    | "from" | "how" | "i" | "in" | "is" | "it" | "of" | "on" | "or" | "the"
                    | "this" | "to" | "was" | "what" | "when" | "where" | "which" | "who"
                    | "why" | "with"
            )
        })
        .collect();
    tokens.sort();
    tokens.dedup();
    tokens
}

fn score_row(tokens: &[String], row: &KbDocumentRow) -> usize {
    if tokens.is_empty() {
        return 0;
    }
    let haystack = format!(
        "{} {} {}",
        row.file_path,
        row.collection_name,
        row.metadata
            .as_ref()
            .map(Value::to_string)
            .unwrap_or_default()
    )
    .to_lowercase();
    tokens
        .iter()
        .filter(|token| haystack.contains(token.as_str()))
        .count()
}

fn level_blocks_search(raw: &str) -> bool {
    let level = raw.trim().to_ascii_lowercase().replace(['_', '-'], " ");
    match level.as_str() {
        "public" | "internal" | "unclassified" | "open" | "shareable" | "general"
        | "company" | "company internal" | "" => false,
        _ => true,
    }
}

fn classification_blocks_search(classification: Option<&Value>) -> bool {
    let Some(value) = classification else {
        return false;
    };
    match value {
        Value::String(text) => level_blocks_search(text),
        Value::Object(map) => {
            if map.get("searchable").and_then(Value::as_bool) == Some(false)
                || map.get("allowSearchExcerpt").and_then(Value::as_bool) == Some(false)
            {
                return true;
            }
            match map.get("level") {
                Some(Value::String(level)) => level_blocks_search(level),
                Some(other) if !other.is_null() => true,
                _ => false,
            }
        }
        _ => false,
    }
}

fn metadata_blocks_search(metadata: Option<&Value>) -> bool {
    let Some(metadata) = metadata else {
        return false;
    };
    if metadata
        .get("blocked_from_shared")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || metadata
            .get("restricted")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    {
        return true;
    }
    if metadata
        .get("searchable")
        .and_then(Value::as_bool)
        .map(|value| !value)
        .unwrap_or(false)
    {
        return true;
    }
    for key in [
        "classification",
        "classificationLevel",
        "classification_level",
        "classificationLabel",
    ] {
        if let Some(value) = metadata.get(key) {
            if key == "classificationLabel" {
                if value.as_str().is_some_and(level_blocks_search) {
                    return true;
                }
                continue;
            }
            if classification_blocks_search(Some(value)) {
                return true;
            }
        }
    }
    false
}

pub fn row_visible_in_search(row: &KbDocumentRow) -> bool {
    !metadata_blocks_search(row.metadata.as_ref())
}

pub(super) fn metadata_str(row: &KbDocumentRow, keys: &[&str]) -> String {
    let Some(metadata) = row.metadata.as_ref() else {
        return String::new();
    };
    for key in keys {
        if let Some(value) = metadata.get(*key).and_then(Value::as_str) {
            if !value.trim().is_empty() {
                return value.trim().to_string();
            }
        }
    }
    String::new()
}

fn citation_for(row: &KbDocumentRow) -> Value {
    json!({
        "id": row.id,
        "file": row.file_path,
        "collection": row.collection_name,
        "title": metadata_str(row, &["title"]),
        "citation": metadata_str(row, &["citation"]),
        "locator": metadata_str(row, &["locator", "source_ref"]),
        "version": metadata_str(row, &["version"]),
        "sha256": metadata_str(row, &["sha256"]),
        "destination": metadata_str(row, &["destination"]),
    })
}

/// `GET /api/research?q=...` — cited answer from imported KB documents, or an
/// explicit not-found response. Never invents an answer without a citation.
pub async fn handle_api_search<S: ResearchState>(
    State(state): State<Arc<S>>,
    headers: axum::http::HeaderMap,
    Query(query): Query<ResearchApiQuery>,
) -> Response {
    let text = query
        .q
        .or(query.query)
        .unwrap_or_default()
        .trim()
        .to_string();
    let limit = query.limit.unwrap_or(5).clamp(1, 20);
    let conn = state.db_pool().clone();
    let scope = bot_scope_clause(&state.resolve_scope(&headers));
    let rows = tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(conn) => conn,
            Err(error) => {
                log::error!("Research API pool error: {error}");
                return Vec::new();
            }
        };
        diesel::sql_query(format!(
            "SELECT id::text AS id, file_path, collection_name, metadata \
             FROM kb_documents WHERE 1 = 1{} ORDER BY updated_at DESC LIMIT 500",
            scope
        ))
        .load::<KbDocumentRow>(&mut db_conn)
        .unwrap_or_else(|error| {
            log::warn!("Research API query failed: {error}");
            Vec::new()
        })
    })
    .await
    .unwrap_or_else(|error| {
        log::warn!("Research API task failed: {error}");
        Vec::new()
    });

    let rows: Vec<KbDocumentRow> = rows
        .into_iter()
        .filter(row_visible_in_search)
        .collect();

    if text.is_empty() {
        let total = rows.len();
        return Json(json!({
            "format": "gb-research-citation",
            "query": "",
            "found": false,
            "not_found": false,
            "answer": Value::Null,
            "citations": [],
            "hits": [],
            "documents": total,
            "service": "available",
        }))
        .into_response();
    }

    let tokens = query_tokens(&text);
    let mut scored: Vec<(usize, KbDocumentRow)> = rows
        .into_iter()
        .filter_map(|row| {
            let score = score_row(&tokens, &row);
            if score > 0 {
                Some((score, row))
            } else {
                None
            }
        })
        .collect();
    scored.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| left.1.file_path.cmp(&right.1.file_path))
    });
    scored.truncate(limit);

    if scored.is_empty() {
        return Json(json!({
            "format": "gb-research-citation",
            "query": text,
            "found": false,
            "not_found": true,
            "answer": "Not found in the knowledge base.",
            "citations": [],
            "hits": [],
            "service": "available",
        }))
        .into_response();
    }

    let mut citations = Vec::new();
    let mut hits = Vec::new();
    let mut parts = Vec::new();
    for (score, row) in &scored {
        let citation = citation_for(row);
        let answer = {
            let value = metadata_str(row, &["answer", "excerpt", "summary"]);
            if value.trim().is_empty() {
                row.file_path.clone()
            } else {
                value
            }
        };
        let label = {
            let value = metadata_str(row, &["citation"]);
            if value.trim().is_empty() {
                row.file_path.clone()
            } else {
                value
            }
        };
        parts.push(format!("{answer} [{label}]"));
        citations.push(citation.clone());
        hits.push(json!({
            "score": score,
            "citation": citation,
            "answer": answer,
        }));
    }
    Json(json!({
        "format": "gb-research-citation",
        "query": text,
        "found": true,
        "not_found": false,
        "answer": parts.join("\n\n"),
        "citations": citations,
        "hits": hits,
        "service": "available",
    }))
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn query_tokens_drop_stopwords_and_dedupe() {
        let tokens = query_tokens("What is the vacation policy policy?");
        assert_eq!(tokens, vec!["policy".to_string(), "vacation".to_string()]);
        assert!(query_tokens("zzzz_absent_policy_4543").len() == 1);
    }

    fn row(metadata: Value) -> KbDocumentRow {
        KbDocumentRow {
            id: "row".to_string(),
            file_path: "/kb/policy.md".to_string(),
            collection_name: "Policies".to_string(),
            metadata: Some(metadata),
        }
    }

    #[test]
    fn confidential_and_blocked_rows_are_excluded_from_research_search() {
        assert!(row_visible_in_search(&row(json!({"summary": "Annual leave"}))));
        assert!(row_visible_in_search(&row(json!({"classification": "internal"}))));
        assert!(!row_visible_in_search(&row(json!({
            "classification": {"level": "confidential", "label": "Confidential"}
        }))));
        assert!(!row_visible_in_search(&row(json!({
            "classification": "restricted"
        }))));
        assert!(!row_visible_in_search(&row(json!({
            "blocked_from_shared": true, "summary": "Payroll"
        }))));
    }
}
