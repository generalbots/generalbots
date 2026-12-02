//! Engine tests: the tolerant reader for OCR answers, page attribution and
//! the engine-reported table (#3091).

use super::{cell, page, region, word};
use crate::layout::analyze;
use crate::layout::ocr::{EngineBox, EnginePage, EngineResponse};
use crate::layout::options::ParseOptions;
use crate::layout::tables;
use crate::layout::types::{BlockKind, PageStatus};

#[test]
fn engine_regions_stay_on_their_own_page() {
    let response = EngineResponse {
        pages: vec![
            EnginePage {
                page: Some(1),
                text: String::new(),
                regions: vec![region(Some(1), "first")],
            },
            EnginePage {
                page: Some(2),
                text: String::new(),
                regions: vec![region(Some(2), "second")],
            },
        ],
    };
    let first = analyze::regions_for_page(Some(&response), 1, 2);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].text, "first");
    let second = analyze::regions_for_page(Some(&response), 2, 2);
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].text, "second");
    assert!(analyze::regions_for_page(Some(&response), 3, 2).is_empty());
}

#[test]
fn an_unnumbered_engine_answer_only_fits_a_single_page_document() {
    let response = EngineResponse {
        pages: vec![EnginePage {
            page: None,
            text: "receipt".to_string(),
            regions: Vec::new(),
        }],
    };
    assert_eq!(analyze::text_for_page(&response, 1, 1), Some("receipt"));
    assert_eq!(analyze::text_for_page(&response, 1, 3), None);
}

#[test]
fn engine_answers_are_read_in_every_dialect() {
    let plain = crate::layout::ocr_response::parse(&serde_json::json!({"text": "hello"}));
    assert_eq!(plain.pages.len(), 1);
    assert_eq!(plain.pages[0].text, "hello");

    let normalised = crate::layout::ocr_response::parse(&serde_json::json!({
        "regions": [
            {"text": "Qty", "label": "table", "bbox": [0.05, 0.1, 0.15, 0.14]},
            {"text": "2", "label": "table", "box": [0.05, 0.2, 0.15, 0.24]}
        ]
    }));
    let region = &normalised.pages[0].regions[0];
    assert_eq!(region.text, "Qty");
    let box_ = region.bbox.expect("a box");
    assert!(box_.normalized);

    let pixels = crate::layout::ocr_response::parse(&serde_json::json!({
        "blocks": [{"text": "wide", "bbox": [0, 0, 320, 120]}]
    }));
    let box_ = pixels.pages[0].regions[0].bbox.expect("a box");
    assert!(!box_.normalized);
    assert_eq!(box_.x1, 320.0);

    let pages = crate::layout::ocr_response::parse(&serde_json::json!({
        "pages": [{"page": 2, "text": "second"}]
    }));
    assert_eq!(pages.pages[0].page, Some(2));

    let sized = crate::layout::ocr_response::parse(&serde_json::json!({
        "blocks": [{"text": "sized", "bbox": {"x": 10, "y": 20, "width": 30, "height": 8}}]
    }));
    let box_ = sized.pages[0].regions[0].bbox.expect("a box");
    assert_eq!(
        (box_.x0, box_.y0, box_.x1, box_.y1),
        (10.0, 20.0, 40.0, 28.0)
    );
}

#[test]
fn engine_table_cells_win_over_geometry() {
    let table_bbox = EngineBox {
        x0: 0.05,
        y0: 0.10,
        x1: 0.95,
        y1: 0.30,
        normalized: true,
    };
    let cells = vec![
        cell(0, 0, "Qty"),
        cell(0, 1, "Item"),
        cell(1, 0, "2"),
        cell(1, 1, "Pen"),
    ];
    let region = crate::layout::ocr::EngineRegion {
        page: Some(1),
        text: "Qty | Item".to_string(),
        bbox: Some(table_bbox),
        label: Some("table".to_string()),
        confidence: Some(0.93),
        cells,
    };
    let block = tables::from_engine_region(&region, 600.0, 800.0).expect("a table block");
    let cells = block.cells.expect("cells");
    assert_eq!(cells.len(), 4);
    assert_eq!(cells[0].text, "Qty");
    assert_eq!(cells[3].text, "Pen");
    assert_eq!(cells[1].column, 1);
    assert!(cells[0].bbox.width > 0.0, "a cell always has a box");
    assert!(block.text.contains("Pen"), "table text: {}", block.text);
}

#[test]
fn an_engine_region_with_a_box_feeds_the_same_block_pipeline() {
    let response = EngineResponse {
        pages: vec![EnginePage {
            page: Some(1),
            text: String::new(),
            regions: vec![crate::layout::ocr::EngineRegion {
                page: Some(1),
                text: "Total".to_string(),
                bbox: Some(EngineBox {
                    x0: 0.10,
                    y0: 0.40,
                    x1: 0.30,
                    y1: 0.46,
                    normalized: true,
                }),
                label: Some("title".to_string()),
                confidence: Some(0.88),
                cells: Vec::new(),
            }],
        }],
    };
    let built = analyze::build_page(
        &page(vec![word("Qty", 0.05, 0.10, 0.10, 0.04, 0.03)]),
        Some(&response),
        1,
        &ParseOptions::default(),
    );
    let total = built
        .blocks
        .iter()
        .find(|block| block.text == "Total")
        .expect("the engine region is a block");
    assert_eq!(total.bbox_source, crate::layout::types::BboxSource::Engine);
    // The engine's own classification decides the role, not the geometry.
    assert_eq!(total.kind, BlockKind::Heading);
    assert!(total.confidence > 0.5, "the block carries a confidence");
    // The page still has its own text layer, so it is not an OCR page.
    assert_eq!(built.status, PageStatus::Completed);
}
