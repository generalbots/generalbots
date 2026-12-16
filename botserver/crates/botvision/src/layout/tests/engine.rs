//! Engine tests: the tolerant reader for OCR answers, page attribution and
//! the engine-reported table (#3091).

use super::{cell, page, region, word};
use crate::layout::analyze;
use crate::layout::ocr::{EngineBox, EnginePage, EngineRegion, EngineResponse};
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
        word: false,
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
                word: false,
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

#[test]
fn a_multi_page_answer_keeps_regions_nested_under_their_page() {
    // A real answer numbers the page and lists its blocks without repeating
    // the number on every block; the parent page owns them.
    let response = EngineResponse {
        pages: vec![
            EnginePage {
                page: Some(1),
                text: String::new(),
                regions: vec![region(None, "first")],
            },
            EnginePage {
                page: Some(2),
                text: String::new(),
                regions: vec![region(None, "second")],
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
fn a_text_only_answer_reports_the_page_as_ocr_completed() {
    let response = EngineResponse {
        pages: vec![EnginePage {
            page: Some(1),
            text: "Nota fiscal\nTotal 42,00".to_string(),
            regions: Vec::new(),
        }],
    };
    let built = analyze::build_page(
        &page(Vec::new()),
        Some(&response),
        1,
        &ParseOptions::default(),
    );
    assert_eq!(built.status, PageStatus::OcrCompleted);
    let texts = built
        .blocks
        .iter()
        .map(|block| block.text.clone())
        .collect::<Vec<_>>();
    assert!(
        texts.iter().any(|text| text.contains("Nota fiscal")),
        "blocks: {texts:?}"
    );
}

#[test]
fn an_engine_table_is_not_also_a_paragraph() {
    let response = EngineResponse {
        pages: vec![EnginePage {
            page: Some(1),
            text: "Qty  2".to_string(),
            regions: vec![EngineRegion {
                page: None,
                text: "Qty | 2".to_string(),
                bbox: Some(EngineBox {
                    x0: 0.05,
                    y0: 0.10,
                    x1: 0.95,
                    y1: 0.30,
                    normalized: true,
                }),
                label: Some("table".to_string()),
                confidence: Some(0.9),
                cells: vec![cell(0, 0, "Qty"), cell(1, 0, "2")],
                word: false,
            }],
        }],
    };
    let built = analyze::build_page(
        &page(Vec::new()),
        Some(&response),
        1,
        &ParseOptions::default(),
    );
    let tables = built
        .blocks
        .iter()
        .filter(|block| block.kind == BlockKind::Table)
        .count();
    let qty = built
        .blocks
        .iter()
        .filter(|block| block.text.contains("Qty"))
        .count();
    assert_eq!(tables, 1, "the region becomes one table block");
    assert_eq!(qty, 1, "the table text is not repeated as a paragraph");
}

#[test]
fn a_full_transcription_does_not_duplicate_the_regions_it_repeats() {
    let response = EngineResponse {
        pages: vec![EnginePage {
            page: Some(1),
            text: "Total\n42.00".to_string(),
            regions: vec![EngineRegion {
                page: None,
                text: "Total".to_string(),
                bbox: Some(EngineBox {
                    x0: 0.10,
                    y0: 0.40,
                    x1: 0.30,
                    y1: 0.46,
                    normalized: true,
                }),
                label: Some("title".to_string()),
                confidence: Some(0.9),
                cells: Vec::new(),
                word: false,
            }],
        }],
    };
    let built = analyze::build_page(
        &page(Vec::new()),
        Some(&response),
        1,
        &ParseOptions::default(),
    );
    let totals = built
        .blocks
        .iter()
        .filter(|block| block.text.trim() == "Total")
        .count();
    assert_eq!(totals, 1, "the transcription does not repeat the region");
    assert!(
        built
            .blocks
            .iter()
            .any(|block| block.text.contains("42.00")),
        "the uncovered line is still kept"
    );
}

#[test]
fn a_rotated_page_maps_the_engine_box_into_the_visual_frame() {
    let mut rotated = page(Vec::new());
    rotated.rotation_deg = 90;
    rotated.width = 800.0;
    rotated.height = 600.0;
    let response = EngineResponse {
        pages: vec![EnginePage {
            page: Some(1),
            text: String::new(),
            regions: vec![EngineRegion {
                page: None,
                text: "corner".to_string(),
                // Normalised in the unrotated 600x800 image the engine read.
                bbox: Some(EngineBox {
                    x0: 0.0,
                    y0: 0.0,
                    x1: 0.1,
                    y1: 0.05,
                    normalized: true,
                }),
                label: None,
                confidence: None,
                cells: Vec::new(),
                word: false,
            }],
        }],
    };
    let built = analyze::build_page(&rotated, Some(&response), 1, &ParseOptions::default());
    let corner = built
        .blocks
        .iter()
        .find(|block| block.text.contains("corner"))
        .expect("the region is a block");
    assert!(
        corner.bbox.x > 0.9,
        "the top-left of the stored image is the top-right when rotated: {:?}",
        corner.bbox
    );
}

#[test]
fn word_boxes_and_scores_reach_the_review_list() {
    let payload = serde_json::json!({
        "text": "Invoice AB1O",
        "words": [
            {"id": "w0", "text": "Invoice", "confidence": 0.99,
             "box": {"left": 10, "top": 10, "width": 80, "height": 20}},
            {"id": "w1", "text": "AB1O", "confidence": 0.42,
             "box": {"left": 100, "top": 10, "width": 60, "height": 20}}
        ]
    });
    let response = crate::layout::ocr_response::parse(&payload);
    let regions = &response.pages[0].regions;
    assert_eq!(regions.len(), 2, "one region per engine word");
    assert!(
        regions[1].word,
        "word entries are flagged apart from layout regions"
    );
    let source_box = regions[1].bbox.expect("a word box");
    assert!(!source_box.normalized, "source pixels are not normalised yet");

    // #4000 — the same words reach the recorded page for the review queue.
    let built = analyze::build_page(
        &page(Vec::new()),
        Some(&response),
        1,
        &ParseOptions::default(),
    );
    assert_eq!(built.words.len(), 2);
    assert_eq!(built.words[1].id, "p1-w1");
    assert_eq!(built.words[1].text, "AB1O");
    assert_eq!(built.words[1].confidence, Some(0.42));
    let review_box = built.words[1].bbox.expect("the review box is normalised");
    assert!(
        (review_box.x - 100.0 / 600.0).abs() < 0.001,
        "the source pixel box is normalised once: {:?}",
        review_box
    );
}
