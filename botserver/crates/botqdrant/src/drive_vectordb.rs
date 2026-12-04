use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::fs;
use uuid::Uuid;

use crate::qdrant_native::QdrantClient;
use crate::re_cache::cached_re;

pub mod scope;
pub use scope::*;
pub mod chunks;
pub use chunks::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileDocument {
    pub id: String,
    pub file_path: String,
    pub file_name: String,
    pub file_type: String,
    pub file_size: u64,
    pub bucket: String,
    pub content_text: String,
    pub content_summary: Option<String>,
    pub created_at: DateTime<Utc>,
    pub modified_at: DateTime<Utc>,
    pub indexed_at: DateTime<Utc>,
    pub mime_type: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSearchQuery {
    pub query_text: String,
    pub bucket: Option<String>,
    pub file_type: Option<String>,
    pub date_from: Option<DateTime<Utc>>,
    pub date_to: Option<DateTime<Utc>>,
    pub tags: Vec<String>,
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSearchResult {
    pub file: FileDocument,
    pub score: f32,
    pub snippet: String,
    pub highlights: Vec<String>,
    /// Position of the matched chunk inside the file (#3204). `None` for a
    /// legacy whole-file point indexed before chunking existed.
    #[serde(default)]
    pub chunk_index: Option<usize>,
    /// Number of chunks written for the file in the last indexing pass.
    #[serde(default)]
    pub total_chunks: Option<usize>,
    /// Offset of the matched chunk in the cleaned file text.
    #[serde(default)]
    pub start_char: Option<usize>,
    /// Exclusive end offset of the matched chunk in the cleaned file text.
    #[serde(default)]
    pub end_char: Option<usize>,
}

pub struct UserDriveVectorDB {
    user_id: Uuid,
    bot_id: Uuid,
    collection_name: String,
    db_path: PathBuf,
    client: Option<Arc<QdrantClient>>,
    /// Trusted owner stamp written to every point at index time (#2820).
    scope: VectorScope,
    /// Optional current-ACL recheck installed by the caller from a trusted
    /// source. Without one the scope stamp is still enforced on every read.
    access_verifier: Option<Arc<AccessVerifier>>,
}

impl UserDriveVectorDB {
    pub fn new(user_id: Uuid, bot_id: Uuid, db_path: PathBuf) -> Self {
        let collection_name = format!("drive_{}_{}", bot_id, user_id);
        Self {
            user_id,
            bot_id,
            scope: VectorScope::new(bot_id, user_id),
            collection_name,
            db_path,
            client: None,
            access_verifier: None,
        }
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn bot_id(&self) -> Uuid {
        self.bot_id
    }

    pub fn collection_name(&self) -> &str {
        &self.collection_name
    }

    pub fn db_path(&self) -> &std::path::Path {
        &self.db_path
    }

    pub async fn initialize(&mut self, qdrant_url: &str) -> Result<()> {
        let client = QdrantClient::from_url(qdrant_url).build()?;
        let collections = client.list_collections().await?;
        let exists = collections
            .collections
            .iter()
            .any(|c| c.name == self.collection_name);

        if !exists {
            client
                .create_collection(&self.collection_name, 1536, "Cosine")
                .await?;
            log::info!("Initialized vector DB collection: {}", self.collection_name);
        }

        self.client = Some(Arc::new(client));
        Ok(())
    }

    /// Index a file whose chunks were embedded by the caller (#3204).
    ///
    /// Replaces every previous point of the file first, so re-indexing after a
    /// file shrinks never leaves orphan chunks behind.
    pub async fn index_file_chunks(
        &self,
        file: &FileDocument,
        chunks: &[(FileChunk, Vec<f32>)],
    ) -> Result<()> {
        if chunks.is_empty() {
            log::debug!("No chunks to index for file: {}", file.id);
            return Ok(());
        }

        self.delete_file(&file.id).await?;

        let mut payloads = Vec::with_capacity(chunks.len());
        for (chunk, embedding) in chunks {
            let mut payload = match serde_json::to_value(file)? {
                Value::Object(map) => map,
                _ => Map::new(),
            };
            // The payload identifies the *file* (`id`) plus the slice it holds,
            // so a chunk is never mistaken for a second copy of the file.
            payload.insert("content_text".into(), Value::String(chunk.content.clone()));
            payload.insert("point_type".into(), Value::String("chunk".into()));
            payload.insert("chunk_index".into(), json!(chunk.chunk_index));
            payload.insert("total_chunks".into(), json!(chunk.total_chunks));
            payload.insert("start_char".into(), json!(chunk.start_char));
            payload.insert("end_char".into(), json!(chunk.end_char));
            // Stamp identifiers from trusted server state, never from the
            // document or the request (#2820). A payload without it is unreadable.
            self.scope.stamp(&mut payload);
            payloads.push((chunk_point_id(&file.id, chunk.chunk_index), embedding, payload));
        }

        if let Some(client) = self.client.as_ref() {
            let points = payloads
                .iter()
                .map(|(id, embedding, payload)| {
                    json!({
                        "id": id,
                        "vector": embedding,
                        "payload": payload,
                    })
                })
                .collect::<Vec<_>>();
            client
                .upsert_points(&self.collection_name, points)
                .await?;
            log::debug!(
                "Indexed {} chunks for file: {} - {}",
                payloads.len(),
                file.id,
                file.file_name
            );
        } else {
            // Fallback store: one JSON array per file, mirroring the points.
            let file_path = self.db_path.join(format!("{}.json", file.id));
            let payloads = payloads
                .into_iter()
                .map(|(_, _, payload)| Value::Object(payload))
                .collect::<Vec<_>>();
            let json = serde_json::to_string_pretty(&payloads)?;
            fs::write(file_path, json).await?;
        }
        Ok(())
    }

    /// Whole-file indexing kept for callers that only have one embedding. It
    /// writes a single chunk, so no duplicate file-level point exists.
    pub async fn index_file(&self, file: &FileDocument, embedding: Vec<f32>) -> Result<()> {
        let end_char = file.content_text.chars().count();
        let chunk = FileChunk {
            chunk_index: 0,
            total_chunks: 1,
            start_char: 0,
            end_char,
            content: file.content_text.clone(),
            embedding_text: file.content_text.clone(),
        };
        self.index_file_chunks(file, &[(chunk, embedding)]).await
    }

    pub async fn index_files_batch(&self, files: &[(FileDocument, Vec<f32>)]) -> Result<()> {
        for (file, embedding) in files {
            self.index_file(file, embedding.clone()).await?;
        }
        Ok(())
    }

    /// Remove every point of a file (#3204).
    ///
    /// Chunk ids are derived from the file id, so the removal is a payload
    /// filter on `id` (the file id carried by every chunk) — this also removes
    /// legacy whole-file points written before chunking existed.
    pub async fn delete_file(&self, file_id: &str) -> Result<()> {
        if let Some(client) = self.client.as_ref() {
            let filter = json!({
                "must": [{"key": "id", "match": {"value": file_id}}]
            });
            client
                .delete_points_by_filter(&self.collection_name, filter)
                .await?;
            log::debug!("Deleted every chunk of file from index: {}", file_id);
        } else {
            let file_path = self.db_path.join(format!("{}.json", file_id));
            if file_path.exists() {
                fs::remove_file(file_path).await?;
            }
        }
        Ok(())
    }

    pub async fn get_count(&self) -> Result<u64> {
        if let Some(client) = self.client.as_ref() {
            let info = client.collection_info(&self.collection_name).await?;
            Ok(info.points_count.unwrap_or(0))
        } else {
            let mut count = 0u64;
            let mut entries = fs::read_dir(&self.db_path).await?;
            while let Some(entry) = entries.next_entry().await? {
                if entry.path().extension().and_then(|s| s.to_str()) == Some("json") {
                    count += 1;
                }
            }
            Ok(count)
        }
    }

    pub async fn clear(&self) -> Result<()> {
        if let Some(client) = self.client.as_ref() {
            client.delete_collection(&self.collection_name).await?;
            client
                .create_collection(&self.collection_name, 1536, "Cosine")
                .await?;
            log::info!("Cleared drive vector collection: {}", self.collection_name);
        } else if self.db_path.exists() {
            fs::remove_dir_all(&self.db_path).await?;
            fs::create_dir_all(&self.db_path).await?;
        }
        Ok(())
    }
}

/// One Qdrant filter: trusted scope + caller conditions (#2819), pure for tests.
fn effective_filter(scope: &VectorScope, query: &FileSearchQuery) -> Value {
    let mut filter = scope.as_qdrant_filter();
    if let Some(must) = filter.get_mut("must").and_then(Value::as_array_mut) {
        if let Some(v) = &query.bucket { must.push(json!({"key":"bucket","match":{"value":v}})); }
        if let Some(v) = &query.file_type { must.push(json!({"key":"file_type","match":{"value":v}})); }
        for v in &query.tags { must.push(json!({"key":"tags","match":{"value":v}})); }
    }
    filter
}

mod access;
mod file_content_extractor;
mod search;
pub use file_content_extractor::*;

#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn snippet_around_a_multibyte_match_snaps_to_char_boundaries() {
        let content = "relatório café açúcar mascavo";
        let snippet = UserDriveVectorDB::create_snippet(content, "café", 10);
        assert!(snippet.contains("café"), "the match must survive: {snippet}");
        assert!(snippet.starts_with("..."), "{snippet}");
    }

    #[test]
    fn snippet_without_a_match_truncates_on_a_char_boundary() {
        let content = "relatório de açúcar";
        assert_eq!(UserDriveVectorDB::create_snippet(content, "ausente", 6), "relat...");
    }

    /// The filter is present, non-empty and carries scope + caller conditions;
    /// a document from a foreign bucket/tag cannot satisfy it (#2819).
    #[test]
    fn effective_filter_is_non_empty_and_excludes_a_foreign_bucket_and_tag() {
        let db = UserDriveVectorDB::new(Uuid::new_v4(), Uuid::new_v4(), PathBuf::from("/tmp/v"));
        let query = FileSearchQuery {
            query_text: "q".into(), bucket: Some("finance".into()), file_type: None,
            date_from: None, date_to: None, tags: vec!["hr".into()], limit: 10,
        };
        let filter = effective_filter(db.scope(), &query);
        let must = filter["must"].as_array().expect("must");
        assert!(must.len() >= 4 && must.iter().any(|c| c["key"] == "bucket"
            && c["match"]["value"] == "finance") && must.iter().any(|c| c["key"] == "tags"
            && c["match"]["value"] == "hr"), "{filter}");

        let mut payload = Map::new();
        db.scope().stamp(&mut payload);
        payload.insert("bucket".into(), Value::String("other".into()));
        payload.insert("tags".into(), json!(["other"]));
        let matches = must.iter().all(|c| match c["key"].as_str() {
            Some("tags") => payload["tags"].as_array().is_some_and(|t| t.contains(&c["match"]["value"])),
            Some(key) => payload.get(key) == Some(&c["match"]["value"]),
            None => false,
        });
        assert!(!matches, "a foreign bucket/tag must yield no results");
    }

    fn chunk_test_document(content: &str) -> FileDocument {
        FileDocument {
            id: "6f1e7f8a-0000-4000-8000-0000000000aa".into(),
            file_path: "bot.gbai/bot.gbdrive/report.md".into(),
            file_name: "report.md".into(),
            file_type: "markdown".into(),
            file_size: content.len() as u64,
            bucket: "bot.gbai".into(),
            content_text: content.into(),
            content_summary: None,
            created_at: chrono::Utc::now(),
            modified_at: chrono::Utc::now(),
            indexed_at: chrono::Utc::now(),
            mime_type: Some("text/markdown".into()),
            tags: Vec::new(),
        }
    }

    fn embed_all(chunks: Vec<FileChunk>) -> Vec<(FileChunk, Vec<f32>)> {
        chunks.into_iter().map(|c| (c, vec![0.0])).collect()
    }

    async fn stored_chunks(db_path: &std::path::Path, file_id: &str) -> Vec<Value> {
        let path = db_path.join(format!("{file_id}.json"));
        if !path.exists() {
            return Vec::new();
        }
        let raw = fs::read_to_string(&path).await.expect("stored chunks");
        serde_json::from_str(&raw).expect("chunk array")
    }

    /// Re-indexing must replace the previous chunk set (no orphans), and
    /// deleting the file must remove every chunk (#3204). Exercised on the
    /// local fallback store so no Qdrant server is needed.
    #[tokio::test]
    async fn reindexing_replaces_chunks_and_delete_removes_them() {
        let dir = std::env::temp_dir().join(format!("drivevdb-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).await.expect("temp dir");
        let db = UserDriveVectorDB::new(Uuid::new_v4(), Uuid::new_v4(), dir.clone());

        let long_text = (0..20)
            .map(|i| format!("section {i} {}", "needle haystack ".repeat(20)))
            .collect::<Vec<_>>()
            .join("\n");
        let file = chunk_test_document(&long_text);
        let chunks = split_file_into_chunks(&file);
        let expected_chunks = chunks.len();
        assert!(expected_chunks > 2, "long text must chunk: {expected_chunks}");

        db.index_file_chunks(&file, &embed_all(chunks))
            .await
            .expect("first index");
        let stored = stored_chunks(&dir, &file.id).await;
        assert_eq!(stored.len(), expected_chunks);

        // A shorter revision must not leave the higher chunk indices behind.
        let file = chunk_test_document("short revision, still has a needle");
        db.index_file_chunks(&file, &embed_all(split_file_into_chunks(&file)))
            .await
            .expect("re-index");
        let stored = stored_chunks(&dir, &file.id).await;
        assert_eq!(stored.len(), 1, "re-index must replace, not append");

        let query = FileSearchQuery {
            query_text: "needle".into(),
            bucket: None,
            file_type: None,
            date_from: None,
            date_to: None,
            tags: Vec::new(),
            limit: 10,
        };
        let found = db.search(&query, vec![0.0]).await.expect("search");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].chunk_index, Some(0));
        assert_eq!(found[0].total_chunks, Some(1));

        db.delete_file(&file.id).await.expect("delete");
        assert!(
            stored_chunks(&dir, &file.id).await.is_empty(),
            "delete must remove every chunk of the file"
        );
        assert!(db.search(&query, vec![0.0]).await.expect("search").is_empty());
    }
}
