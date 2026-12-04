//! Chunk contract for Drive/office files (#3204).
//!
//! A file is embedded as **one point per chunk** produced by the KB chunker
//! (`botcore::kb::DocumentProcessor`, 1000 chars / 200 overlap, boundary
//! snapping, `MAX_CHUNKS` cap) — the same window the `.gbkb` path uses, so the
//! two paths share one implementation.
//!
//! Contracts:
//! - **No file-level point.** The pre-#3204 whole-file point is *replaced* by
//!   its chunks; every point carries `point_type: "chunk"` plus the file
//!   metadata (`id` = the file id) and `chunk_index` / `total_chunks` /
//!   `start_char` / `end_char`.
//! - **Stable ids.** Qdrant point ids must be UUIDs, so a chunk id is the
//!   UUIDv5 of `<file_id>:<chunk_index>` under a fixed namespace.
//! - **Delete by payload.** Because ids are derived, removing a file means
//!   deleting every point whose payload `id` equals the file id (see
//!   `UserDriveVectorDB::delete_file`), which also removes legacy whole-file
//!   points from an older index.

use super::*;

/// Fixed namespace for chunk point ids. Any change to this value orphans every
/// chunk already in a collection, so it must stay stable.
fn chunk_id_namespace() -> Uuid {
    Uuid::from_u128(0x3204_0000_0000_4000_8000_0000_0000_3204)
}

/// Deterministic Qdrant point id for one chunk of one file.
pub fn chunk_point_id(file_id: &str, chunk_index: usize) -> String {
    Uuid::new_v5(
        &chunk_id_namespace(),
        format!("{file_id}:{chunk_index}").as_bytes(),
    )
    .to_string()
}

/// One indexable slice of a file, ready to embed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChunk {
    /// Dense position among the chunks written for this file (0-based).
    pub chunk_index: usize,
    /// Number of chunks written for this file in this pass.
    pub total_chunks: usize,
    /// Offset into the cleaned file text.
    pub start_char: usize,
    /// Exclusive end offset into the cleaned file text.
    pub end_char: usize,
    /// The chunk text stored as `content_text` in the payload and used for the
    /// snippet.
    pub content: String,
    /// The text handed to the embedding model (file header + chunk text), so
    /// every chunk keeps the filename/type signal.
    pub embedding_text: String,
}

fn file_header(file: &FileDocument) -> String {
    format!("File: {}\nType: {}", file.file_name, file.file_type)
}

/// Split a file document into embeddable chunks with the KB chunker.
///
/// A file whose `content_text` is empty (nothing extracted) still yields one
/// header-only chunk, which preserves the pre-#3204 behaviour of keeping the
/// file findable by name/type instead of dropping it from the index.
pub fn split_file_into_chunks(file: &FileDocument) -> Vec<FileChunk> {
    let processor = botcore::kb::DocumentProcessor::default();
    let source = Path::new(&file.file_path);

    let content_chunks = if file.content_text.trim().is_empty() {
        Vec::new()
    } else {
        processor.chunk_text(&file.content_text, source)
    };

    if content_chunks.is_empty() {
        let header = file_header(file);
        let end_char = header.chars().count();
        return vec![FileChunk {
            chunk_index: 0,
            total_chunks: 1,
            start_char: 0,
            end_char,
            content: header.clone(),
            embedding_text: header,
        }];
    }

    let header = file_header(file);
    let total_chunks = content_chunks.len();
    content_chunks
        .into_iter()
        .enumerate()
        .map(|(chunk_index, chunk)| FileChunk {
            chunk_index,
            total_chunks,
            start_char: chunk.metadata.start_char,
            end_char: chunk.metadata.end_char,
            content: chunk.content.clone(),
            embedding_text: format!("{header}\n\n{}", chunk.content),
        })
        .collect()
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    fn document(content: &str) -> FileDocument {
        FileDocument {
            id: "6f1e7f8a-0000-4000-8000-000000000001".into(),
            file_path: "bot.gbai/bot.gbdrive/long.md".into(),
            file_name: "long.md".into(),
            file_type: "markdown".into(),
            file_size: content.len() as u64,
            bucket: "bot.gbai".into(),
            content_text: content.to_string(),
            content_summary: None,
            created_at: chrono::Utc::now(),
            modified_at: chrono::Utc::now(),
            indexed_at: chrono::Utc::now(),
            mime_type: Some("text/markdown".into()),
            tags: Vec::new(),
        }
    }

    #[test]
    fn a_short_file_stays_one_chunk() {
        let chunks = split_file_into_chunks(&document("A short note about invoices."));
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].chunk_index, 0);
        assert_eq!(chunks[0].total_chunks, 1);
        assert!(chunks[0].content.contains("invoices"));
        assert!(chunks[0].embedding_text.starts_with("File: long.md"));
    }

    #[test]
    fn a_long_file_is_split_into_overlapping_chunks() {
        // 25 paragraphs of 80 chars: ~2000 chars -> at least three 1000-char windows.
        let text = (0..25)
            .map(|i| format!("paragraph {i} {}", "lorem ipsum dolor sit amet ".repeat(3)))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.chars().count() > 1500, "fixture must be long");

        let chunks = split_file_into_chunks(&document(&text));
        assert!(chunks.len() >= 2, "a long document must produce chunks");
        assert_eq!(chunks[0].total_chunks, chunks.len());

        for (index, chunk) in chunks.iter().enumerate() {
            assert_eq!(chunk.chunk_index, index, "chunk indices are dense");
            assert!(chunk.start_char < chunk.end_char);
            assert!(chunk.end_char <= text.chars().count());
            assert!(!chunk.content.is_empty());
        }
        // Consecutive windows never leave a gap: the next chunk starts at or
        // before the previous end (the KB chunker rewinds by its 200-char
        // overlap and then advances to the next line boundary).
        for pair in chunks.windows(2) {
            assert!(
                pair[1].start_char <= pair[0].end_char,
                "chunks must not leave a gap: {:?}",
                pair
            );
            assert!(
                pair[1].start_char > pair[0].start_char,
                "chunking must make progress: {:?}",
                pair
            );
        }
        assert!(
            chunks
                .windows(2)
                .any(|pair| pair[1].start_char < pair[0].end_char),
            "adjacent chunks of this fixture must overlap"
        );
    }

    #[test]
    fn a_file_without_extracted_text_keeps_one_header_chunk() {
        let chunks = split_file_into_chunks(&document("   "));
        assert_eq!(chunks.len(), 1);
        assert!(chunks[0].content.contains("File: long.md"));
        assert_eq!(chunks[0].start_char, 0);
    }

    #[test]
    fn chunk_ids_are_deterministic_and_distinct() {
        let file_id = "6f1e7f8a-0000-4000-8000-000000000001";
        assert_eq!(
            chunk_point_id(file_id, 0),
            chunk_point_id(file_id, 0),
            "the same file/chunk must reuse its id on every re-index"
        );
        assert_ne!(chunk_point_id(file_id, 0), chunk_point_id(file_id, 1));
        assert_ne!(
            chunk_point_id(file_id, 0),
            chunk_point_id("6f1e7f8a-0000-4000-8000-000000000002", 0)
        );
        // Qdrant accepts UUID point ids only.
        assert!(Uuid::parse_str(&chunk_point_id(file_id, 7)).is_ok());
    }
}
