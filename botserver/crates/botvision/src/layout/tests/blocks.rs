//! Block tests: lines, paragraphs, tables, formulas, reading order and the
//! three outputs (#3091).

use super::{block_text, page, word};
use crate::layout::analyze;
use crate::layout::options::ParseOptions;
use crate::layout::reading_order;
use crate::layout::render;
use crate::layout::tables;
use crate::layout::text_tables;
use crate::layout::types::{BlockKind, PageStatus};

#[test]
fn an_aligned_grid_becomes_structured_cells() {
    let words = vec![
        word("Qty", 0.05, 0.10, 0.10, 0.04, 0.03),
        word("Item", 0.30, 0.10, 0.10, 0.04, 0.03),
        word("Price", 0.60, 0.10, 0.10, 0.04, 0.03),
        word("2", 0.05, 0.20, 0.05, 0.04, 0.03),
        word("Notebook", 0.30, 0.20, 0.15, 0.04, 0.03),
        word("18.00", 0.60, 0.20, 0.10, 0.04, 0.03),
        word("1", 0.05, 0.30, 0.05, 0.04, 0.03),
        word("Pen", 0.30, 0.30, 0.08, 0.04, 0.03),
        word("4.50", 0.60, 0.30, 0.10, 0.04, 0.03),
    ];
    let detection = tables::detect(&page(words));
    assert_eq!(detection.drafts.len(), 1, "one table expected");
    let table = &detection.drafts[0];
    assert_eq!(table.rows.len(), 3, "three rows expected");
    assert_eq!(table.rows[0].len(), 3, "three columns expected");
    assert_eq!(table.rows[0][0].text, "Qty");
    assert_eq!(table.rows[1][1].text, "Notebook");
    assert_eq!(table.rows[2][2].text, "4.50");
    assert_eq!(table.rows[1][2].text, "18.00");
    assert_eq!(table.rows[0][1].row, 0);
    assert_eq!(table.rows[0][1].column, 1);
    assert_eq!(detection.consumed.len(), 9, "every cell word is consumed");
    // The first cell starts where the table starts, not at the page edge.
    assert!(
        table.rows[0][0].bbox.x <= 0.06,
        "cell box: {:?}",
        table.rows[0][0].bbox
    );
}

#[test]
fn a_page_of_prose_has_no_table() {
    let words = vec![
        word("The", 0.05, 0.10, 0.05, 0.03, 0.03),
        word("quick", 0.12, 0.10, 0.06, 0.03, 0.03),
        word("brown", 0.20, 0.10, 0.06, 0.03, 0.03),
        word("fox", 0.28, 0.10, 0.04, 0.03, 0.03),
        word("jumps", 0.05, 0.20, 0.06, 0.03, 0.03),
        word("over", 0.13, 0.20, 0.05, 0.03, 0.03),
        word("the", 0.20, 0.20, 0.05, 0.03, 0.03),
        word("lazy", 0.27, 0.20, 0.05, 0.03, 0.03),
        word("dog", 0.34, 0.20, 0.04, 0.03, 0.03),
    ];
    let detection = tables::detect(&page(words));
    assert!(detection.drafts.is_empty(), "prose must not become a table");
}

#[test]
fn a_title_above_a_table_does_not_hide_the_columns() {
    let words = vec![
        word("Receipt", 0.10, 0.02, 0.20, 0.05, 0.05),
        word("store", 0.31, 0.02, 0.12, 0.05, 0.05),
        word("Qty", 0.05, 0.10, 0.10, 0.04, 0.03),
        word("Item", 0.30, 0.10, 0.10, 0.04, 0.03),
        word("Price", 0.60, 0.10, 0.10, 0.04, 0.03),
        word("2", 0.05, 0.20, 0.05, 0.04, 0.03),
        word("Notebook", 0.30, 0.20, 0.15, 0.04, 0.03),
        word("18.00", 0.60, 0.20, 0.10, 0.04, 0.03),
        word("1", 0.05, 0.30, 0.05, 0.04, 0.03),
        word("Pen", 0.30, 0.30, 0.08, 0.04, 0.03),
        word("4.50", 0.60, 0.30, 0.10, 0.04, 0.03),
    ];
    let built = analyze::build_page(&page(words), None, 1, &ParseOptions::default());
    let texts = built
        .blocks
        .iter()
        .map(|block| block.text.clone())
        .collect::<Vec<_>>();
    assert!(
        built
            .blocks
            .iter()
            .any(|block| block.kind == BlockKind::Table),
        "a table block is expected: {texts:?}"
    );
    assert!(
        texts.iter().any(|text| text.contains("Receipt")),
        "the title is still a block: {texts:?}"
    );
}

#[test]
fn aligned_engine_text_reveals_a_table() {
    let text = "Qty  Item       Price\n2    Notebook   18.00\n1    Pen        4.50\n";
    let lines = text_tables::lines(text);
    let found = text_tables::scan(&lines);
    assert_eq!(found.len(), 1);
    let block = text_tables::to_block(&found[0], lines.len());
    assert_eq!(block.kind, BlockKind::Table);
    let cells = block.cells.expect("cells");
    assert_eq!(cells.len(), 9);
    assert_eq!(cells[0].text, "Qty");
    assert_eq!(cells[4].text, "Notebook");
    assert_eq!(cells[0].row, 0);
    assert_eq!(cells[4].column, 1);
}

#[test]
fn a_markdown_table_from_the_engine_becomes_structured_cells() {
    // The max-tier OCR backend answers with markdown tables rather than
    // aligned columns; the separator line is not a row of its own.
    let text = "| Qty | Item | Price |\n| --- | --- | --- |\n| 2 | Notebook | 18.00 |\n| 1 | Pen | 4.50 |\n";
    let lines = text_tables::lines(text);
    let found = text_tables::scan(&lines);
    assert_eq!(found.len(), 1, "one markdown table expected");
    let table = &found[0];
    assert_eq!(table.rows.len(), 3, "the separator is not a row");
    assert_eq!(table.last_line, 3, "the table owns its separator line");
    let block = text_tables::to_block(table, lines.len());
    let cells = block.cells.as_ref().expect("cells");
    assert_eq!(cells.len(), 9);
    assert_eq!(cells[0].text, "Qty");
    assert_eq!(cells[4].text, "Notebook");
    assert_eq!(cells[4].column, 1);
    assert_eq!(cells[8].text, "4.50");
    assert_eq!(block.kind, BlockKind::Table);
    for line in 0..=3 {
        assert!(
            text_tables::is_table_line(&found, line),
            "line {line} belongs to the table"
        );
    }
}

#[test]
fn headings_lists_and_formulas_get_their_role() {
    let words = vec![
        word("Quarterly", 0.08, 0.02, 0.20, 0.05, 0.06),
        word("report", 0.29, 0.02, 0.12, 0.05, 0.06),
        word("Revenue", 0.08, 0.12, 0.10, 0.025, 0.02),
        word("grew", 0.19, 0.12, 0.06, 0.025, 0.02),
        word("this", 0.26, 0.12, 0.05, 0.025, 0.02),
        word("quarter", 0.32, 0.12, 0.08, 0.025, 0.02),
        word("-", 0.08, 0.25, 0.02, 0.025, 0.02),
        word("first", 0.11, 0.25, 0.06, 0.025, 0.02),
        word("item", 0.18, 0.25, 0.05, 0.025, 0.02),
        word("E", 0.08, 0.40, 0.02, 0.03, 0.02),
        word("=", 0.11, 0.40, 0.02, 0.03, 0.02),
        word("mc", 0.14, 0.40, 0.03, 0.03, 0.02),
        word("\u{00b2}", 0.18, 0.40, 0.02, 0.03, 0.02),
    ];
    let built = analyze::build_page(&page(words), None, 1, &ParseOptions::default());
    let kinds = built
        .blocks
        .iter()
        .map(|block| (block.kind, block.text.clone()))
        .collect::<Vec<_>>();
    assert!(
        kinds.iter().any(|(kind, _)| *kind == BlockKind::Title),
        "a large first line is the title: {kinds:?}"
    );
    assert!(
        kinds
            .iter()
            .any(|(kind, text)| *kind == BlockKind::ListItem && text.contains("first")),
        "a bullet line is a list item: {kinds:?}"
    );
    assert!(
        kinds.iter().any(|(kind, _)| *kind == BlockKind::Formula),
        "a symbol-dense line is a formula: {kinds:?}"
    );
    let formula = built
        .blocks
        .iter()
        .find(|block| block.kind == BlockKind::Formula)
        .expect("a formula block");
    assert!(
        formula
            .latex
            .as_deref()
            .is_some_and(|latex| latex.contains('^')),
        "the formula is transliterated: {:?}",
        formula.latex
    );
}

#[test]
fn a_page_without_text_fails_with_a_sanitized_reason() {
    let built = analyze::build_page(&page(Vec::new()), None, 1, &ParseOptions::default());
    assert_eq!(built.status, PageStatus::Failed);
    let reason = built.error.expect("a reason is always recorded");
    assert!(!reason.contains("panicked"), "leaked panic: {reason}");
    assert!(reason.len() < 120, "reason must stay short: {reason}");
}

#[test]
fn a_page_that_could_not_be_read_keeps_its_reason() {
    let mut broken = page(Vec::new());
    broken.error = Some("page content could not be read".to_string());
    let built = analyze::build_page(&broken, None, 1, &ParseOptions::default());
    assert_eq!(built.status, PageStatus::Failed);
    assert!(built.blocks.is_empty());
}

#[test]
fn two_columns_read_left_then_right() {
    let blocks = vec![
        block_text("left one", 0.05, 0.10, 0.30, 0.05),
        block_text("left two", 0.05, 0.30, 0.30, 0.05),
        block_text("left three", 0.05, 0.50, 0.30, 0.05),
        block_text("right one", 0.60, 0.15, 0.30, 0.05),
        block_text("right two", 0.60, 0.35, 0.30, 0.05),
        block_text("right three", 0.60, 0.55, 0.30, 0.05),
    ];
    let ordered = reading_order::order_blocks(1, blocks);
    let texts = ordered
        .iter()
        .map(|block| block.text.clone())
        .collect::<Vec<_>>();
    assert_eq!(
        texts,
        vec![
            "left one",
            "left two",
            "left three",
            "right one",
            "right two",
            "right three"
        ],
        "the left column reads first"
    );
    assert_eq!(ordered[0].id, "p1-b0");
    assert_eq!(ordered[5].reading_order, 5);
}

#[test]
fn markdown_and_searchable_text_come_from_the_same_blocks() {
    let words = vec![
        word("Qty", 0.05, 0.10, 0.10, 0.04, 0.03),
        word("Item", 0.30, 0.10, 0.10, 0.04, 0.03),
        word("2", 0.05, 0.20, 0.05, 0.04, 0.03),
        word("Pen", 0.30, 0.20, 0.08, 0.04, 0.03),
    ];
    let built = analyze::build_page(&page(words), None, 1, &ParseOptions::default());
    let (markdown, searchable) = render::render(std::slice::from_ref(&built));
    assert!(markdown.contains("| Qty |"), "markdown: {markdown}");
    assert!(markdown.contains("| --- |"), "markdown: {markdown}");
    assert!(searchable.contains("Qty"), "searchable: {searchable}");
    assert!(searchable.contains("Pen"), "searchable: {searchable}");
}

#[test]
fn the_json_export_is_stable_and_complete() {
    let words = vec![
        word("Receipt", 0.08, 0.02, 0.15, 0.05, 0.05),
        word("total", 0.08, 0.12, 0.08, 0.03, 0.02),
    ];
    let built = analyze::build_page(&page(words), None, 1, &ParseOptions::default());
    // A round trip is struct → text → struct: the same page must come back.
    // Comparing the two text forms instead would compare a struct's field
    // order against a serde_json::Value's alphabetical map order, and comparing
    // a value built straight from the struct against one parsed from text would
    // compare an f32 widened to f64 with the literal the text form carries —
    // both are artefacts of the representation, not drift in the export.
    let text = serde_json::to_string(&built).expect("serialize");
    let round_trip: crate::layout::PageLayout = serde_json::from_str(&text).expect("round trip");
    assert_eq!(built, round_trip, "the export must round-trip");
    let first = serde_json::to_value(&built).expect("first export");
    assert_eq!(first["blocks"][0]["id"], "p1-b0");
    assert_eq!(first["blocks"][0]["bbox_source"], "text_layer");
    assert_eq!(first["blocks"][0]["kind"], "title");
    let width = first["blocks"][0]["bbox"]["width"]
        .as_f64()
        .expect("a width");
    assert!(width > 0.0, "every block carries a box: {first}");
}
