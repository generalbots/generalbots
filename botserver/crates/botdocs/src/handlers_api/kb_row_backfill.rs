//! Persisted `kb_documents` row reindex for legacy document ingestion (#4543).
//!
//! The in-memory KB index is process-local and starts empty after a restart or
//! redeploy. This module rebuilds cited chunks from the metadata stored on each
//! persisted `kb_documents` row so imported documents remain searchable without
//! being re-imported.

use botcore::kb::structured::SourceRef;
use serde::Deserialize;
use serde_json::Value;

use crate::state::DocState;

/// One persisted `kb_documents` row needed to rebuild the in-memory KB
/// projection after a restart/redeploy (#4543).
#[derive(Debug, Clone)]
pub struct PersistedKbDocument {
    pub id: String,
    pub bot_id: String,
    pub file_path: String,
    pub collection_name: String,
    pub metadata: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct StoredKbChunk {
    source: SourceRef,
    #[serde(default)]
    heading_path: Vec<String>,
    content: String,
}

/// Rebuild cited KB chunks from the metadata persisted on a `kb_documents`
/// row. New rows carry the exact projected `chunks`; pre-#4543-fix rows fall
/// back to their stored Q&A entries or answer/excerpt so they stay searchable
/// without re-importing.
fn chunks_from_kb_metadata(
    metadata: Option<&Value>,
    file_path: &str,
) -> Vec<(SourceRef, Vec<String>, String)> {
    let Some(metadata) = metadata else {
        return Vec::new();
    };
    if metadata
        .get("blocked_from_shared")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Vec::new();
    }
    if let Some(stored) = metadata.get("chunks").and_then(Value::as_array) {
        let chunks: Vec<(SourceRef, Vec<String>, String)> = stored
            .iter()
            .filter_map(|value| serde_json::from_value::<StoredKbChunk>(value.clone()).ok())
            .filter(|chunk| !chunk.content.trim().is_empty())
            .map(|chunk| (chunk.source, chunk.heading_path, chunk.content))
            .collect();
        if !chunks.is_empty() {
            return chunks;
        }
    }

    let title = metadata
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| file_path.to_string());
    let heading = if title.trim().is_empty() {
        Vec::new()
    } else {
        vec![title.clone()]
    };

    if let Some(entries) = metadata.get("qa").and_then(Value::as_array) {
        let chunks: Vec<(SourceRef, Vec<String>, String)> = entries
            .iter()
            .filter_map(|entry| {
                let question = entry.get("question").and_then(Value::as_str).unwrap_or("");
                let answer = entry.get("answer").and_then(Value::as_str).unwrap_or("");
                if question.trim().is_empty() && answer.trim().is_empty() {
                    return None;
                }
                let locator = entry
                    .get("locator")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty());
                let source = match locator {
                    Some(locator) => SourceRef::cell(locator.to_string()),
                    None => SourceRef::page(1),
                };
                Some((
                    source,
                    heading.clone(),
                    format!("Q: {question}\nA: {answer}"),
                ))
            })
            .collect();
        if !chunks.is_empty() {
            return chunks;
        }
    }

    let content = ["answer", "excerpt", "text", "markdown"]
        .iter()
        .find_map(|key| metadata.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let Some(content) = content else {
        return Vec::new();
    };
    let source = if title.trim().is_empty() {
        SourceRef::page(1)
    } else {
        SourceRef::section(title)
    };
    vec![(source, heading, content.to_string())]
}

fn metadata_version(metadata: Option<&Value>) -> String {
    match metadata.and_then(|value| value.get("version")) {
        Some(Value::String(version)) if !version.trim().is_empty() => version.trim().to_string(),
        Some(Value::Number(version)) => version.to_string(),
        _ => "1".to_string(),
    }
}

fn persisted_document_id(metadata: Option<&Value>, file_path: &str) -> String {
    metadata
        .and_then(|value| value.get("document_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| crate::ingest::document_id_for_path(file_path))
}

/// Re-project persisted `kb_documents` rows into the process-local KB index.
/// Called at boot after a restart/redeploy; returns the number of documents
/// with searchable chunks. Best effort: malformed metadata is skipped.
pub fn reindex_kb_document_rows(state: &DocState, rows: &[PersistedKbDocument]) -> usize {
    let mut indexed = 0usize;
    for row in rows {
        let metadata = row.metadata.as_ref();
        let source_file = if !row.file_path.trim().is_empty() {
            row.file_path.clone()
        } else {
            metadata
                .and_then(|value| value.get("source_path"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        if source_file.trim().is_empty() {
            continue;
        }
        let document_id = persisted_document_id(metadata, &source_file);
        let version = metadata_version(metadata);
        let chunks = chunks_from_kb_metadata(metadata, &source_file);
        let had_chunks = !chunks.is_empty();
        state.project_cited_chunks(&document_id, &source_file, &version, &chunks);
        if had_chunks {
            indexed += 1;
        }
    }
    indexed
}

#[cfg(test)]
mod tests {
    use super::*;
    use botcore::kb::permissions::UserContext;
    use botcore::shared::analytics::MetricsCollector;
    use botlib::traits::{
        BoxFutureBool, BoxFutureDriveList, BoxFutureOptionDriveMeta, BoxFutureUnit,
        BoxFutureVecDriveObject, BoxFutureVecString, BoxFutureVecU8, DriveListResult,
        DriveRepository,
    };
    use uuid::Uuid;

    const TENANT: &str = "11111111-1111-1111-1111-111111111111";
    const OWNER: &str = "33333333-3333-3333-3333-333333333333";

    #[derive(Debug)]
    struct BackfillDrive;

    macro_rules! noop_drive_methods {
        ($($method:ident($($arg:ident : $ty:ty),*) -> $ret:ty => $value:expr;)*) => {
            $(
                fn $method(&self, $($arg: $ty),*) -> $ret {
                    let _ = ($($arg,)*);
                    Box::pin(async { Ok($value) })
                }
            )*
        };
    }

    impl DriveRepository for BackfillDrive {
        noop_drive_methods! {
            put_object(bucket: &str, key: &str, data: Vec<u8>, content_type: Option<&str>) -> BoxFutureUnit => ();
            delete_object(bucket: &str, key: &str) -> BoxFutureUnit => ();
            copy_object(bucket: &str, from_key: &str, to_key: &str) -> BoxFutureUnit => ();
            get_object(bucket: &str, key: &str) -> BoxFutureVecU8 => Vec::new();
            list_objects(bucket: &str, prefix: Option<&str>) -> BoxFutureVecString => Vec::new();
            list_objects_with_metadata(bucket: &str, prefix: Option<&str>) -> BoxFutureVecDriveObject => Vec::new();
            list_common_prefixes(bucket: &str, delimiter: &str) -> BoxFutureVecString => Vec::new();
            list_all_buckets() -> BoxFutureVecString => Vec::new();
            object_exists(bucket: &str, key: &str) -> BoxFutureBool => false;
            get_object_metadata(bucket: &str, key: &str) -> BoxFutureOptionDriveMeta => None;
            create_bucket_if_not_exists(bucket: &str) -> BoxFutureUnit => ();
            delete_objects(bucket: &str, keys: Vec<String>) -> BoxFutureUnit => ();
            head_bucket(bucket: &str) -> BoxFutureBool => false;
            list_objects_v2(bucket: &str, prefix: &str, delimiter: Option<&str>) -> BoxFutureDriveList => DriveListResult { objects: Vec::new(), common_prefixes: Vec::new() };
            upload_file(bucket: &str, key: &str, file_path: &str, content_type: Option<&str>) -> BoxFutureUnit => ();
            download_file(bucket: &str, key: &str, file_path: &str) -> BoxFutureUnit => ();
        }
    }

    fn state_with_bucket(bucket: &str) -> std::sync::Arc<DocState> {
        let manager = diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(
            "postgres://unused:unused@127.0.0.1:1/unused",
        );
        let pool = diesel::r2d2::Pool::builder()
            .max_size(1)
            .build_unchecked(manager);
        std::sync::Arc::new(DocState::with_in_memory_kb_index(
            std::sync::Arc::new(pool),
            std::sync::Arc::new(BackfillDrive),
            bucket.to_string(),
            std::sync::Arc::new(MetricsCollector::default()),
        ))
    }

    fn state() -> std::sync::Arc<DocState> {
        state_with_bucket(TENANT)
    }

fn owner() -> UserContext {
        UserContext::authenticated(
            Uuid::parse_str(OWNER).unwrap_or(Uuid::nil()),
            None,
            Some(Uuid::parse_str(TENANT).unwrap_or(Uuid::nil())),
        )
    }

    fn persisted_row(metadata: serde_json::Value) -> PersistedKbDocument {
        PersistedKbDocument {
            id: "row-1".to_string(),
            bot_id: "44444444-4444-4444-4444-444444444444".to_string(),
            file_path: "UAT4543W-W1/FAQ.xlsx".to_string(),
            collection_name: "legacy-import".to_string(),
            metadata: Some(metadata),
        }
    }

    #[test]
    fn boot_reindex_projects_persisted_kb_rows_with_chunks() {
        let state = state();
        assert!(state
            .search_text("UAT4543W-EXPENSE", &owner(), 5)
            .is_empty());
        let rows = vec![persisted_row(serde_json::json!({
            "document_id": "ingest-faq",
            "title": "FAQ",
            "source_path": "UAT4543W-W1/FAQ.xlsx",
            "version": "2",
            "sha256": "abc123",
            "destination": "kb",
            "chunks": [{
                "source": {"kind": "cell", "locator": "sheet:FAQ row:2", "page": null},
                "heading_path": ["FAQ"],
                "content": "Q: What is the expense policy?\nA: Submit receipts within 30 days for UAT4543W-EXPENSE."
            }]
        }))];

        let indexed = reindex_kb_document_rows(&state, &rows);
        assert_eq!(indexed, 1);
        let hits = state.search_text("UAT4543W-EXPENSE", &owner(), 5);
        assert_eq!(hits.len(), 1, "persisted KB document must be searchable at boot");
        assert_eq!(hits[0].source.locator, "sheet:FAQ row:2");
        let meta = state.citation_meta(&hits[0].id);
        assert_eq!(meta.document_id, "ingest-faq");
        assert_eq!(meta.file, "UAT4543W-W1/FAQ.xlsx");
        assert_eq!(meta.version, "2");
    }

    #[test]
    fn boot_reindex_falls_back_to_legacy_metadata_without_chunks() {
        let state = state();
        let rows = vec![persisted_row(serde_json::json!({
            "title": "FAQ",
            "source_path": "UAT4543W-W1/FAQ.xlsx",
            "version": "1",
            "answer": "Submit receipts within 30 days for UAT4543W-EXPENSE.",
            "qa": [
                {
                    "question": "What is the expense policy?",
                    "answer": "Submit receipts within 30 days for UAT4543W-EXPENSE.",
                    "locator": "sheet:FAQ row:2"
                },
                {
                    "question": "What is the security policy?",
                    "answer": "Rotate passwords every 90 days for UAT4543W-SECURITY.",
                    "locator": "sheet:FAQ row:3"
                }
            ]
        }))];

        let indexed = reindex_kb_document_rows(&state, &rows);
        assert_eq!(indexed, 1);
        let hits = state.search_text("UAT4543W-SECURITY", &owner(), 5);
        assert_eq!(hits.len(), 1, "legacy FAQ row must remain searchable");
        assert_eq!(hits[0].source.locator, "sheet:FAQ row:3");
        let meta = state.citation_meta(&hits[0].id);
        assert_eq!(
            meta.document_id,
            crate::ingest::document_id_for_path("UAT4543W-W1/FAQ.xlsx")
        );
        assert_eq!(meta.version, "1");
    }

    #[test]
    fn boot_reindex_replaces_stale_version_chunks() {
        let state = state();
        let mut first = persisted_row(serde_json::json!({
            "document_id": "ingest-handbook",
            "title": "Handbook",
            "source_path": "UAT4543W-W1/Handbook.md",
            "version": "1",
            "answer": "Vacation policy marker UAT4543W-VACATION-V1."
        }));
        first.file_path = "UAT4543W-W1/Handbook.md".to_string();
        assert_eq!(reindex_kb_document_rows(&state, &[first]), 1);
        assert_eq!(
            state.search_text("UAT4543W-VACATION-V1", &owner(), 5).len(),
            1
        );

        let mut second = persisted_row(serde_json::json!({
            "document_id": "ingest-handbook",
            "title": "Handbook",
            "source_path": "UAT4543W-W1/Handbook.md",
            "version": "2",
            "answer": "Vacation policy marker UAT4543W-VACATION-V2."
        }));
        second.file_path = "UAT4543W-W1/Handbook.md".to_string();
        assert_eq!(reindex_kb_document_rows(&state, &[second.clone()]), 1);
        assert!(
            state
                .search_text("UAT4543W-VACATION-V1", &owner(), 5)
                .is_empty(),
            "stale version chunks must be removed"
        );
        let hits = state.search_text("UAT4543W-VACATION-V2", &owner(), 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(state.citation_meta(&hits[0].id).version, "2");

        // Boot reindex is idempotent: replaying the same row does not duplicate.
        assert_eq!(reindex_kb_document_rows(&state, &[second]), 1);
        assert_eq!(
            state.search_text("UAT4543W-VACATION-V2", &owner(), 5).len(),
            1
        );
    }

    #[test]
    fn boot_reindex_projects_org_bucket_legacy_rows_for_deployment_tenant() {
        // Production shape: the process bucket is the instance base (`gbot`)
        // while the imported org bot's rows live under `pragmatismo.gborg`.
        let state = state_with_bucket("gbot");
        let rows = vec![persisted_row(serde_json::json!({
            "document_id": "ingest-org-faq",
            "title": "FAQ",
            "source_path": "UAT4543X-V3/FAQ.xlsx",
            "version": "1",
            "chunks": [{
                "source": {"kind": "cell", "locator": "sheet:FAQ row:2", "page": null},
                "heading_path": ["FAQ"],
                "content": "Org-bucket marker UAT4543X-EXPENSE."
            }]
        }))];

        assert_eq!(reindex_kb_document_rows(&state, &rows), 1);
        let deployment = UserContext::authenticated(
            Uuid::parse_str(OWNER).unwrap_or(Uuid::nil()),
            None,
            Some(DocState::tenant_uuid("gbot")),
        );
        let hits = state.search_text("UAT4543X-EXPENSE", &deployment, 5);
        assert_eq!(
            hits.len(),
            1,
            "org-bucket legacy-import row must be searchable in the deployment KB"
        );
        let foreign = UserContext::authenticated(
            Uuid::parse_str(OWNER).unwrap_or(Uuid::nil()),
            None,
            Some(DocState::tenant_uuid("foreign.gborg")),
        );
        assert!(
            state
                .search_text("UAT4543X-EXPENSE", &foreign, 5)
                .is_empty(),
            "reindexed rows must stay scoped to the deployment tenant"
        );
    }
}
