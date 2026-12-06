//! #3102 — the structured, bounded summary of a parsed layout.
//!
//! A chat turn must receive counts and locations, not a generated markdown
//! file: pages with their status, the heading outline, the tables with their
//! geometry and the sanitized per-page failures. Split from the verb catalog
//! to keep both files small.

use super::*;

/// Pages listed in one answer; a longer document still parses, the summary
/// only stops enumerating.
#[cfg(feature = "vision")]
pub(super) const MAX_PAGES: usize = 50;

/// Tables described in one answer.
#[cfg(feature = "vision")]
pub(super) const MAX_TABLES: usize = 10;

/// Headings described in one answer.
#[cfg(feature = "vision")]
pub(super) const MAX_SECTIONS: usize = 40;

/// Characters of flattened text carried in one answer.
#[cfg(feature = "vision")]
pub(super) const MAX_EXCERPT_CHARS: usize = 2_000;

/// Deterministic summary of a parsed layout: what the model turns into an
/// answer instead of inventing prose from raw blocks.
#[cfg(feature = "vision")]
pub(super) fn layout_summary(
    file_name: &str,
    drive_key: &str,
    layout: &botvision::DocumentLayout,
) -> Value {
    let structure = botdrive::layout_structure::DocumentStructure::from_layout(layout);
    let pages: Vec<Value> = layout
        .pages
        .iter()
        .take(MAX_PAGES)
        .map(|page| {
            json!({
                "page": page.page,
                "status": page.status,
                "blocks": page.blocks.len(),
                "error": page.error,
            })
        })
        .collect();
    let sections: Vec<Value> = structure
        .sections()
        .iter()
        .take(MAX_SECTIONS)
        .map(|entry| {
            json!({
                "heading": entry.heading,
                "page": entry.page,
                "block": entry.block_id,
                "path": entry.heading_path,
            })
        })
        .collect();
    let tables: Vec<Value> = structure
        .tables()
        .iter()
        .take(MAX_TABLES)
        .map(|entry| {
            let shape = entry.table.as_ref();
            json!({
                "page": entry.page,
                "block": entry.block_id,
                "rows": shape.map(|shape| shape.rows).unwrap_or(0),
                "columns": shape.map(|shape| shape.columns).unwrap_or(0),
                "header": shape.and_then(|shape| shape.header.clone()),
                "section": entry.heading,
            })
        })
        .collect();
    let formulas = layout
        .blocks()
        .filter(|block| block.kind == botvision::BlockKind::Formula)
        .count();
    let failed_pages = layout
        .pages
        .iter()
        .filter(|page| page.status == botvision::PageStatus::Failed)
        .count();
    let blocks = layout.blocks().count();
    let excerpt: String = layout
        .searchable_text
        .chars()
        .take(MAX_EXCERPT_CHARS)
        .collect();
    let message = format!(
        "Parsed {file_name}: {} pages, {blocks} blocks, {} sections, {} tables, {failed_pages} failed pages.",
        layout.page_count,
        sections.len(),
        tables.len()
    );
    json!({
        "file": file_name,
        "path": drive_key,
        "document_id": layout.document_id,
        "source": layout.source,
        "page_count": layout.page_count,
        "blocks": blocks,
        "sections": sections.len(),
        "tables": tables.len(),
        "formulas": formulas,
        "failed_pages": failed_pages,
        "pages": pages,
        "sections_detail": sections,
        "tables_detail": tables,
        "has_structure": structure.has_structure(),
        "warnings": layout.warnings,
        "searchable_chars": layout.searchable_text.chars().count(),
        "excerpt": excerpt,
        "message": message,
    })
}
