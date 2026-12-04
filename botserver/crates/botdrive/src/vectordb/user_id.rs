use super::*;

#[cfg(feature = "vectordb")]
use botqdrant::drive_vectordb::{chunk_is_authorized, AccessVerifier, VectorScope};
#[cfg(feature = "vectordb")]
use std::sync::OnceLock;

/// Process-wide current-ACL verifier for Drive vector search (#2820). Installed
/// once at startup from a trusted source (Drive/OtterIO object + `drive_shares`).
/// The first installation wins; a second attempt is returned for logging.
#[cfg(feature = "vectordb")]
static ACCESS_VERIFIER: OnceLock<Arc<AccessVerifier>> = OnceLock::new();

#[cfg(feature = "vectordb")]
pub fn set_drive_access_verifier(verifier: Arc<AccessVerifier>) -> Result<(), Arc<AccessVerifier>> {
    ACCESS_VERIFIER.set(verifier)
}

impl UserDriveVectorDB {
    pub fn new(user_id: Uuid, bot_id: Uuid, db_path: PathBuf) -> Self {
        let collection_name = format!("drive_{}_{}", bot_id, user_id);

        Self {
            user_id,
            bot_id,
            collection_name,
            db_path,
            #[cfg(feature = "vectordb")]
            client: None,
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

    #[cfg(feature = "vectordb")]
    pub async fn initialize(&mut self, qdrant_url: &str) -> Result<()> {
        log::trace!(
            "Initializing vectordb, fallback path: {}",
            self.db_path.display()
        );
        let client = Qdrant::from_url(qdrant_url).build()?;

        let collections = client.list_collections().await?;
        let exists = {
            let collections_guard = collections.collections;
            collections_guard
                .iter()
                .any(|c| c.name == self.collection_name)
        };

        if !exists {
            botqdrant::CreateCollectionBuilder::new(&self.collection_name)
                .vectors_config(VectorParams {
                    size: 1536,
                    distance: Distance::Cosine,
                })
                .build(&client)
                .await?;

            log::info!("Initialized vector DB collection: {}", self.collection_name);
        }

        self.client = Some(Arc::new(client));
        Ok(())
    }

    #[cfg(not(feature = "vectordb"))]
    pub async fn initialize(&mut self, _qdrant_url: &str) -> Result<()> {
        log::warn!("Vector DB feature not enabled, using fallback storage");
        fs::create_dir_all(&self.db_path).await?;
        Ok(())
    }

    #[cfg(feature = "vectordb")]
    pub async fn index_file(&self, file: &FileDocument, embedding: Vec<f32>) -> Result<()> {
        let client = self
            .client
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Vector DB not initialized"))?;

        let scope = VectorScope::new(self.bot_id, self.user_id);
        let payload = file_payload(file, &scope)?;

        // #3204: this entry point only has one embedding, so the file is stored
        // as its single whole-file chunk — the same payload shape and derived
        // chunk id the multi-chunk indexer writes. There is no separate
        // file-level point.
        let point = PointStruct::new(
            botqdrant::drive_vectordb::chunk_point_id(&file.id, 0),
            embedding,
            payload,
        );

        botqdrant::UpsertPointsBuilder::new(&self.collection_name, vec![point])
            .build(client)
            .await?;

        log::debug!("Indexed file: {} - {}", file.id, file.file_name);
        Ok(())
    }

    #[cfg(not(feature = "vectordb"))]
    pub async fn index_file(&self, file: &FileDocument, _embedding: Vec<f32>) -> Result<()> {
        let file_path = self.db_path.join(format!("{}.json", file.id));
        let json = serde_json::to_string_pretty(file)?;
        fs::write(file_path, json).await?;
        Ok(())
    }

    pub async fn index_files_batch(&self, files: &[(FileDocument, Vec<f32>)]) -> Result<()> {
        #[cfg(feature = "vectordb")]
        {
            let client = self
                .client
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("Vector DB not initialized"))?;

            let scope = VectorScope::new(self.bot_id, self.user_id);
            let points: Vec<PointStruct> = files
                .iter()
                .filter_map(|(file, embedding)| {
                    file_payload(file, &scope).ok().map(|payload| {
                        PointStruct::new(
                            botqdrant::drive_vectordb::chunk_point_id(&file.id, 0),
                            embedding.clone(),
                            payload,
                        )
                    })
                })
                .collect();

            if !points.is_empty() {
                botqdrant::UpsertPointsBuilder::new(&self.collection_name, points)
                    .build(client)
                    .await?;
            }
        }

        #[cfg(not(feature = "vectordb"))]
        {
            for (file, embedding) in files {
                self.index_file(file, embedding.clone()).await?;
            }
        }

        Ok(())
    }

    #[cfg(feature = "vectordb")]
    pub async fn search(
        &self,
        query: &FileSearchQuery,
        query_embedding: Vec<f32>,
    ) -> Result<Vec<FileSearchResult>> {
        let client = self
            .client
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Vector DB not initialized"))?;

        // One effective Qdrant filter: trusted tenant scope (#2820) plus the
        // caller's per-file conditions (#2819) in a single `must`. The native
        // `match.value` shape is required by Qdrant; `Condition::matches` used
        // to emit a flat `value` that never matched, cancelling the scope and
        // ACL rechecks below by returning zero points.
        let scope = VectorScope::new(self.bot_id, self.user_id);
        let filter = build_effective_filter(&scope, query);
        let points = client
            .search_points(
                &self.collection_name,
                &query_embedding,
                query.limit,
                Some(filter),
            )
            .await?;

        let mut results = Vec::new();
        for point in points {
            let payload = point
                .get("payload")
                .and_then(|p| p.as_object())
                .cloned()
                .unwrap_or_else(serde_json::Map::new);
            if !payload.is_empty() {
                let get_str = |key: &str| -> String {
                    payload
                        .get(key)
                        .and_then(|v: &serde_json::Value| v.as_str())
                        .map(|s: &str| s.to_string())
                        .unwrap_or_else(String::new)
                };

                let file = FileDocument {
                    id: get_str("id"),
                    file_path: get_str("file_path"),
                    file_name: get_str("file_name"),
                    file_type: get_str("file_type"),
                    file_size: payload
                        .get("file_size")
                        .and_then(|v: &serde_json::Value| v.as_i64())
                        .unwrap_or(0) as u64,
                    bucket: get_str("bucket"),
                    content_text: get_str("content_text"),
                    content_summary: payload
                        .get("content_summary")
                        .and_then(|v: &serde_json::Value| v.as_str())
                        .map(|s: &str| s.to_string()),
                    created_at: chrono::Utc::now(),
                    modified_at: chrono::Utc::now(),
                    indexed_at: chrono::Utc::now(),
                    mime_type: payload
                        .get("mime_type")
                        .and_then(|v: &serde_json::Value| v.as_str())
                        .map(|s: &str| s.to_string()),
                    tags: vec![],
                };

                // Re-check the trusted stamp and the current ACL before any
                // embedded text leaves the index (#2820).
                let access_verifier = ACCESS_VERIFIER.get().map(|v| v.as_ref());
                if !chunk_is_authorized(
                    &scope,
                    &payload,
                    &file.file_path,
                    &file.bucket,
                    access_verifier,
                ) {
                    log::warn!(
                        "Dropping Qdrant point '{}': server scope or current ACL rejected it",
                        file.id
                    );
                    continue;
                }

                let snippet = Self::create_snippet(&file.content_text, &query.query_text, 200);
                let highlights = Self::extract_highlights(&file.content_text, &query.query_text, 3);

                let score = point.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                results.push(FileSearchResult {
                    file,
                    score,
                    snippet,
                    highlights,
                });
            }
        }

        Ok(results)
    }
}

/// Build a point payload with native JSON values and the trusted scope stamp.
/// The old `Value::String(v.to_string())` double-encoded every field (`"x"` ->
/// `"\"x\""`), so no per-file Qdrant filter could ever match (#2819).
#[cfg(feature = "vectordb")]
fn file_payload(file: &FileDocument, scope: &VectorScope) -> Result<botqdrant::Payload> {
    let mut payload: botqdrant::Payload = serde_json::to_value(file)?
        .as_object()
        .cloned()
        .unwrap_or_else(serde_json::Map::new);
    // #3204: one point = one chunk. This path embeds the whole file, so it
    // reports chunk 0 of 1; the multi-chunk indexer overwrites these fields.
    payload.insert("point_type".into(), serde_json::json!("chunk"));
    payload.insert("chunk_index".into(), serde_json::json!(0));
    payload.insert("total_chunks".into(), serde_json::json!(1));
    payload.insert("start_char".into(), serde_json::json!(0));
    payload.insert(
        "end_char".into(),
        serde_json::json!(file.content_text.chars().count()),
    );
    scope.stamp(&mut payload);
    Ok(payload)
}

/// Build the single Qdrant filter for a Drive search (#2819): the trusted
/// server-derived scope plus the caller's per-file conditions, in the `must`
/// shape Qdrant's REST API accepts. Pure so the filter is testable offline.
#[cfg(feature = "vectordb")]
fn build_effective_filter(scope: &VectorScope, query: &FileSearchQuery) -> serde_json::Value {
    let mut filter = scope.as_qdrant_filter();
    if let Some(must) = filter
        .get_mut("must")
        .and_then(serde_json::Value::as_array_mut)
    {
        if let Some(v) = &query.bucket {
            must.push(serde_json::json!({"key":"bucket","match":{"value":v}}));
        }
        if let Some(v) = &query.file_type {
            must.push(serde_json::json!({"key":"file_type","match":{"value":v}}));
        }
        for v in &query.tags {
            must.push(serde_json::json!({"key":"tags","match":{"value":v}}));
        }
    }
    filter
}

#[cfg(test)]
mod tests;
