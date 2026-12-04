//! Drive/office search over chunk points (#3204).
//!
//! One point per chunk means one file can occupy several top-k slots. The
//! response shape is unchanged (`FileSearchResult` with the file, score,
//! snippet and highlights) and each result additionally reports the chunk it
//! came from; the snippet is centred on that chunk.

use super::*;

impl UserDriveVectorDB {
    pub async fn search(
        &self,
        query: &FileSearchQuery,
        query_embedding: Vec<f32>,
    ) -> Result<Vec<FileSearchResult>> {
        if let Some(client) = self.client.as_ref() {
            // One effective Qdrant filter: trusted tenant scope (#2820) plus the
            // request's per-file conditions (#2819), in a single `must`. The
            // client-side recheck below only re-validates the stamp/current ACL,
            // so the two layers compose rather than cancelling each other.
            let filter = effective_filter(&self.scope, query);
            // Over-fetch: several chunks of the same file may appear, and only
            // the best one is returned per file.
            let fetch_limit = query.limit.saturating_mul(3).max(query.limit);
            let points = client
                .search_points(
                    &self.collection_name,
                    &query_embedding,
                    fetch_limit,
                    Some(filter),
                )
                .await?;

            let mut results = Vec::new();
            let mut seen_files = std::collections::HashSet::new();
            for point in points {
                if results.len() >= query.limit {
                    break;
                }
                let payload = match point.get("payload").and_then(Value::as_object) {
                    Some(obj) => obj.clone(),
                    None => {
                        log::warn!("Dropping Qdrant point with no payload object");
                        continue;
                    }
                };
                let score = point.get("score").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                if let Some(result) = self.result_from_payload(&payload, query, score) {
                    // Points arrive best-score first, so the first chunk seen for
                    // a file is its best chunk.
                    if seen_files.insert(result.file.id.clone()) {
                        results.push(result);
                    }
                }
            }
            Ok(results)
        } else {
            self.search_fallback_store(query).await
        }
    }

    /// Read the local JSON fallback store (no Qdrant client), which holds one
    /// array of chunk payloads per file (#3204).
    async fn search_fallback_store(
        &self,
        query: &FileSearchQuery,
    ) -> Result<Vec<FileSearchResult>> {
        let mut results = Vec::new();
        let mut seen_files = std::collections::HashSet::new();
        let query_lower = query.query_text.to_lowercase();
        let mut entries = fs::read_dir(&self.db_path).await?;
        while let Some(entry) = entries.next_entry().await? {
            if results.len() >= query.limit {
                break;
            }
            if entry.path().extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let content = fs::read_to_string(entry.path()).await?;
            let value: Value = match serde_json::from_str(&content) {
                Ok(v) => v,
                Err(e) => {
                    log::warn!("Skipping unreadable vector JSON: {}", e);
                    continue;
                }
            };
            for payload in chunk_payloads(&value) {
                let Some(payload) = payload.as_object() else {
                    continue;
                };
                let Some(result) = self.result_from_payload(payload, query, 1.0) else {
                    continue;
                };
                let matches = result.file.file_name.to_lowercase().contains(&query_lower)
                    || result
                        .file
                        .content_text
                        .to_lowercase()
                        .contains(&query_lower);
                if matches && seen_files.insert(result.file.id.clone()) {
                    results.push(result);
                    if results.len() >= query.limit {
                        break;
                    }
                }
            }
        }
        Ok(results)
    }

    /// Rebuild the file result from a point payload, re-checking the trusted
    /// scope/ACL stamp before any embedded text leaves the index (#2820).
    fn result_from_payload(
        &self,
        payload: &Map<String, Value>,
        query: &FileSearchQuery,
        score: f32,
    ) -> Option<FileSearchResult> {
        let get_str = |key: &str| -> String {
            payload
                .get(key)
                .and_then(Value::as_str)
                .map(|s| s.to_string())
                .unwrap_or_else(String::new)
        };

        let file = FileDocument {
            id: get_str("id"),
            file_path: get_str("file_path"),
            file_name: get_str("file_name"),
            file_type: get_str("file_type"),
            file_size: payload
                .get("file_size")
                .and_then(Value::as_i64)
                .unwrap_or(0) as u64,
            bucket: get_str("bucket"),
            content_text: get_str("content_text"),
            content_summary: payload
                .get("content_summary")
                .and_then(Value::as_str)
                .map(|s| s.to_string()),
            created_at: chrono::Utc::now(),
            modified_at: chrono::Utc::now(),
            indexed_at: chrono::Utc::now(),
            mime_type: payload
                .get("mime_type")
                .and_then(Value::as_str)
                .map(|s| s.to_string()),
            tags: vec![],
        };

        if !self.authorize_chunk(payload, &file.file_path, &file.bucket) {
            log::warn!(
                "Dropping Qdrant point '{}': server scope or current ACL rejected it",
                file.id
            );
            return None;
        }

        // The payload's `content_text` is the chunk text, so the snippet is
        // already centred on the matched chunk.
        let snippet = Self::create_snippet(&file.content_text, &query.query_text, 200);
        let highlights = Self::extract_highlights(&file.content_text, &query.query_text, 3);

        Some(FileSearchResult {
            file,
            score,
            snippet,
            highlights,
            chunk_index: get_usize(payload, "chunk_index"),
            total_chunks: get_usize(payload, "total_chunks"),
            start_char: get_usize(payload, "start_char"),
            end_char: get_usize(payload, "end_char"),
        })
    }

    pub(crate) fn create_snippet(content: &str, query: &str, max_length: usize) -> String {
        let content_lower = content.to_lowercase();
        let query_lower = query.to_lowercase();
        if let Some(pos) = content_lower.find(&query_lower) {
            // `pos` indexes the lowercased copy, so it is only a byte hint for
            // `content`: both edges are snapped to char boundaries, otherwise a
            // query match next to an accented character panics (#1508).
            let start = botlib::text::char_boundary_at_or_before(
                content,
                pos.saturating_sub(max_length / 2),
            );
            let end = botlib::text::char_boundary_at_or_before(
                content,
                (pos + query.len() + max_length / 2).min(content.len()),
            );
            let snippet = &content[start..end];
            if start > 0 && end < content.len() {
                format!("...{}...", snippet)
            } else if start > 0 {
                format!("...{}", snippet)
            } else if end < content.len() {
                format!("{}...", snippet)
            } else {
                snippet.to_string()
            }
        } else if content.len() > max_length {
            format!(
                "{}...",
                botlib::text::truncate_at_char_boundary(content, max_length)
            )
        } else {
            content.to_string()
        }
    }

    pub(crate) fn extract_highlights(
        content: &str,
        query: &str,
        max_highlights: usize,
    ) -> Vec<String> {
        let content_lower = content.to_lowercase();
        let query_lower = query.to_lowercase();
        let mut highlights = Vec::new();
        let mut pos = 0;
        while let Some(found_pos) = content_lower[pos..].find(&query_lower) {
            let actual_pos = pos + found_pos;
            let start = actual_pos.saturating_sub(40);
            let end = (actual_pos + query.len() + 40).min(content.len());
            highlights.push(content[start..end].to_string());
            if highlights.len() >= max_highlights {
                break;
            }
            pos = actual_pos + query.len();
        }
        highlights
    }
}

fn get_usize(payload: &Map<String, Value>, key: &str) -> Option<usize> {
    payload.get(key).and_then(Value::as_u64).map(|n| n as usize)
}

/// A stored file is either an array of chunk payloads (current layout) or one
/// whole-file object (layout written before #3204).
fn chunk_payloads(value: &Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items.clone(),
        Value::Object(_) => vec![value.clone()],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    fn query(text: &str, limit: usize) -> FileSearchQuery {
        FileSearchQuery {
            query_text: text.into(),
            bucket: None,
            file_type: None,
            date_from: None,
            date_to: None,
            tags: Vec::new(),
            limit,
        }
    }

    #[test]
    fn a_legacy_whole_file_entry_is_still_readable() {
        let legacy = json!({"id": "f1", "content_text": "alpha beta"});
        assert_eq!(chunk_payloads(&legacy).len(), 1);
        let chunked = json!([{"id": "f1"}, {"id": "f1"}]);
        assert_eq!(chunk_payloads(&chunked).len(), 2);
    }

    #[test]
    fn a_chunk_payload_reports_its_position_and_snippets_the_chunk() {
        let db = UserDriveVectorDB::new(Uuid::new_v4(), Uuid::new_v4(), PathBuf::from("/tmp/v"));
        let mut payload = Map::new();
        db.scope().stamp(&mut payload);
        payload.insert("id".into(), json!("f1"));
        payload.insert("file_path".into(), json!("docs/a.md"));
        payload.insert("file_name".into(), json!("a.md"));
        payload.insert("bucket".into(), json!("bot.gbai"));
        payload.insert(
            "content_text".into(),
            json!("intro\n\nneedle in the haystack\n\noutro"),
        );
        payload.insert("chunk_index".into(), json!(3));
        payload.insert("total_chunks".into(), json!(7));
        payload.insert("start_char".into(), json!(2400));
        payload.insert("end_char".into(), json!(3400));

        let result = db
            .result_from_payload(&payload, &query("needle", 5), 0.9)
            .expect("authorized payload yields a result");
        assert_eq!(result.chunk_index, Some(3));
        assert_eq!(result.total_chunks, Some(7));
        assert_eq!(result.start_char, Some(2400));
        assert_eq!(result.end_char, Some(3400));
        assert!(result.snippet.contains("needle"), "{}", result.snippet);
        assert_eq!(result.file.id, "f1");
    }

    #[test]
    fn a_foreign_tenant_payload_is_not_returned() {
        let db = UserDriveVectorDB::new(Uuid::new_v4(), Uuid::new_v4(), PathBuf::from("/tmp/v"));
        let mut payload = Map::new();
        // No scope stamp, as if written by another tenant.
        payload.insert("id".into(), json!("f1"));
        payload.insert("content_text".into(), json!("needle"));
        assert!(db
            .result_from_payload(&payload, &query("needle", 5), 1.0)
            .is_none());
    }
}
