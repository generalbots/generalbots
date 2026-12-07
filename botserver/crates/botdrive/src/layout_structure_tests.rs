//! #3102 — offline tests for the document outline and its typed locators.
//!
//! Layouts are built from JSON (the same shape the parser answers `to_json_value`
//! with), so the tests exercise the real `Deserialize` path instead of a
//! parallel constructor that could drift from the parser's field names.

use crate::layout_structure::{
    render_structured_text, DocumentStructure, EntryKind, LayoutLocation,
};
use botvision::DocumentLayout;
use serde_json::json;

fn layout(value: serde_json::Value) -> DocumentLayout {
    serde_json::from_value(value).expect("a layout fixture must deserialize")
}

fn text_block(id: &str, order: u32, kind: &str, text: &str) -> serde_json::Value {
    json!({
        "id": id,
        "kind": kind,
        "text": text,
        "bbox": {"x": 0.0, "y": 0.0, "width": 1.0, "height": 0.1},
        "reading_order": order,
        "confidence": 1.0,
        "bbox_source": "text_layer",
        "cells": null,
        "latex": null
    })
}

fn table_block(id: &str, order: u32, rows: &[[&str; 3]]) -> serde_json::Value {
    let cells: Vec<serde_json::Value> = rows
        .iter()
        .enumerate()
        .flat_map(|(row, values)| {
            values.iter().enumerate().map(move |(column, text)| {
                json!({
                    "row": row,
                    "column": column,
                    "text": text,
                    "bbox": {"x": 0.0, "y": 0.0, "width": 0.1, "height": 0.1},
                    "row_span": 1,
                    "column_span": 1
                })
            })
        })
        .collect();
    json!({
        "id": id,
        "kind": "table",
        "text": "",
        "bbox": {"x": 0.0, "y": 0.0, "width": 1.0, "height": 0.3},
        "reading_order": order,
        "confidence": 1.0,
        "bbox_source": "text_layer",
        "cells": cells,
        "latex": null
    })
}

fn page(number: u32, blocks: Vec<serde_json::Value>) -> serde_json::Value {
    json!({
        "page": number,
        "width": 612.0,
        "height": 792.0,
        "rotation_deg": 0,
        "status": "completed",
        "blocks": blocks,
        "error": null
    })
}

fn document(pages: Vec<serde_json::Value>, flat: &str) -> DocumentLayout {
    layout(json!({
        "document_id": "doc-1",
        "source": "pdf",
        "page_count": pages.len(),
        "pages": pages,
        "warnings": [],
        "markdown": "",
        "searchable_text": flat
    }))
}

fn receipt() -> DocumentLayout {
    document(
        vec![page(
            1,
            vec![
                text_block("p1-b0", 0, "title", "Ringkasan"),
                text_block("p1-b1", 1, "text", "Total belanja 18.00"),
                text_block("p1-b2", 2, "heading", "Rincian"),
                table_block(
                    "p1-b3",
                    3,
                    &[["Barang", "Qty", "Harga"], ["Notebook", "2", "18.00"]],
                ),
            ],
        )],
        "Ringkasan Total belanja 18.00 Rincian Notebook 2 18.00",
    )
}

#[test]
fn headings_tables_and_body_become_entries() {
    let structure = DocumentStructure::from_layout(&receipt());
    assert!(structure.has_structure());
    assert_eq!(structure.sections().len(), 2, "title + heading");
    let tables = structure.tables();
    assert_eq!(tables.len(), 1);
    let shape = tables[0]
        .table
        .as_ref()
        .expect("a table entry has geometry");
    assert_eq!(shape.rows, 2);
    assert_eq!(shape.columns, 3);
    assert_eq!(shape.header.as_deref(), Some("Barang | Qty | Harga"));
}

#[test]
fn a_phrase_under_a_heading_answers_with_its_section() {
    let structure = DocumentStructure::from_layout(&receipt());
    let location = structure
        .locate("total belanja")
        .expect("the phrase is in the body");
    assert_eq!(location.branch(), "section");
    match location {
        LayoutLocation::Section {
            heading,
            heading_path,
            page,
            ..
        } => {
            assert_eq!(heading, "Ringkasan");
            assert_eq!(heading_path, vec!["Ringkasan".to_string()]);
            assert_eq!(page, 1);
        }
        other => panic!("expected a section locator, got {other:?}"),
    }
}

#[test]
fn a_phrase_inside_a_table_answers_with_the_table() {
    let structure = DocumentStructure::from_layout(&receipt());
    let location = structure.locate("notebook").expect("the row is present");
    assert_eq!(location.branch(), "table");
    match location {
        LayoutLocation::Table {
            rows,
            columns,
            section,
            ..
        } => {
            assert_eq!((rows, columns), (2, 3));
            assert_eq!(section.as_deref(), Some("Rincian"));
        }
        other => panic!("expected a table locator, got {other:?}"),
    }
}

#[test]
fn a_document_without_structure_answers_with_a_page() {
    let flat = document(
        vec![page(
            1,
            vec![text_block("p1-b0", 0, "text", "Notebook 18.00")],
        )],
        "Notebook 18.00",
    );
    let structure = DocumentStructure::from_layout(&flat);
    assert!(!structure.has_structure());
    let location = structure.locate("notebook").expect("phrase present");
    assert_eq!(location.branch(), "page");
}

#[test]
fn a_phrase_only_in_the_flattened_text_answers_with_the_document() {
    let flat = document(
        vec![
            page(1, vec![text_block("p1-b0", 0, "text", "Halaman satu")]),
            page(2, vec![text_block("p2-b0", 0, "text", "Halaman dua")]),
        ],
        "Halaman satu Halaman dua nomor seri 4711",
    );
    let structure = DocumentStructure::from_layout(&flat);
    let location = structure.locate("nomor seri").expect("phrase present");
    assert_eq!(location.branch(), "document");
}

#[test]
fn structure_renders_in_the_chunker_line_format() {
    let text = render_structured_text(&receipt());
    assert!(text.starts_with("[[PAGE:1]]"));
    assert!(text.contains("# Ringkasan"));
    assert!(text.contains("## Rincian"));
    assert!(text.contains("| Barang | Qty | Harga |"));
    assert!(text.contains("| Notebook | 2 | 18.00 |"));
}

#[test]
fn a_failed_page_contributes_no_entries() {
    let failed = layout(json!({
        "document_id": "doc-2",
        "source": "pdf",
        "page_count": 1,
        "pages": [{
            "page": 1,
            "width": 612.0,
            "height": 792.0,
            "rotation_deg": 0,
            "status": "failed",
            "blocks": [],
            "error": "the page could not be read"
        }],
        "warnings": [],
        "markdown": "",
        "searchable_text": ""
    }));
    let structure = DocumentStructure::from_layout(&failed);
    assert!(structure.entries.is_empty());
    assert!(!structure.has_structure());
    assert!(structure.locate("anything").is_none());
}

#[test]
fn every_entry_carries_a_known_kind() {
    let structure = DocumentStructure::from_layout(&receipt());
    assert!(structure
        .entries
        .iter()
        .any(|entry| entry.kind == EntryKind::Table));
    assert!(structure
        .entries
        .iter()
        .any(|entry| entry.kind == EntryKind::Section));
    assert!(structure
        .entries
        .iter()
        .any(|entry| entry.kind == EntryKind::Body));
}

#[test]
fn an_absent_phrase_has_no_location() {
    let structure = DocumentStructure::from_layout(&receipt());
    assert!(structure.locate("tidak ada").is_none());
    assert!(structure.locate("   ").is_none());
}
