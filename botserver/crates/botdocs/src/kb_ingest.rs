//! Cited KB projection for legacy document ingestion (#4543).

use botcore::kb::structured::{
    AclMetadata, Citation, DEFAULT_VECTOR_DIMENSION, SourceRef, StructuredChunk, stable_id,
};

use crate::state::{DocState, citation_map, index_key};

impl DocState {
    /// Index ingested legacy content with explicit file/version and per-chunk
    /// citations (sheet/row or section). Repeated calls replace prior versions
    /// of the same document id so stale chunks stop matching.
    pub fn project_cited_chunks(
        &self,
        document_id: &str,
        source_file: &str,
        version: &str,
        chunks: &[(SourceRef, Vec<String>, String)],
    ) {
        self.remove_ingested_document(document_id, source_file);
        let tenant = Self::tenant_uuid(&self.bucket_name).to_string();
        let acl = AclMetadata::public(tenant.clone());
        let mut points = Vec::new();
        for (source, heading_path, content) in chunks {
            if content.trim().is_empty() {
                continue;
            }
            let hash = stable_id(&[
                &tenant,
                document_id,
                version,
                &source.address(),
                &heading_path.join("/"),
                content,
            ]);
            let id = format!("{document_id}-{hash}");
            let chunk = StructuredChunk {
                id,
                document_id: document_id.to_string(),
                file: source_file.to_string(),
                version: version.to_string(),
                tenant_id: tenant.clone(),
                heading_path: heading_path.clone(),
                source: source.clone(),
                content: content.clone(),
                acl: acl.clone(),
            };
            points.push(chunk.to_upsert_point(DEFAULT_VECTOR_DIMENSION));
        }
        if points.is_empty() {
            return;
        }
        if let Err(error) = (self.kb_indexer)(points) {
            log::warn!("botdocs: cited KB projection for {document_id} failed: {error}");
        }
    }

    /// Remove all chunks of one ingested document id/source.
    pub fn remove_ingested_document(&self, document_id: &str, source_file: &str) {
        if let Ok(mut index) = self.kb_index.try_write() {
            let _ = index.remove(document_id);
            let _ = index.remove(source_file);
        } else {
            log::warn!("botdocs: KB index busy; removal for {document_id} skipped");
        }
        let key = index_key(&self.kb_index);
        let mut all = match citation_map().write() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(map) = all.get_mut(&key) {
            map.retain(|_, meta| {
                meta.document_id != document_id && meta.file != source_file
            });
        }
        crate::kb_tokens::forget_document(key, document_id, source_file);
    }

    /// Public citation label lookup for a document chunk (used by ingestion
    /// verification and tests); returns `file · source · vN`.
    pub fn cited_label(&self, id: &str) -> Option<String> {
        let meta = self.citation_meta(id);
        if meta.document_id.trim().is_empty() {
            return None;
        }
        let label = Citation::new(
            &meta.document_id,
            &meta.file,
            &meta.version,
            SourceRef::page(1),
            Vec::new(),
        )
        .label();
        Some(label)
    }
}
