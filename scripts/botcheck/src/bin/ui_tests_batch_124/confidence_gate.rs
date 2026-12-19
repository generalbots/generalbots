//! Rust port of botui/ui/suite/tests/webtest-sheet-ocr/10_confidence_gate.js.
//! Runtime VM assertions are pinned to shipped source contracts and mirrored
//! by pure-Rust fixture models in sibling modules.

use super::ingest_model::{
    cell_at, cell_key, cell_label, column_types, effective_value, formula_blocked, is_confirmed,
    is_low_cell, is_low_value, is_resolved, is_unreadable, override_for, reviewable_cells,
    to_number, Cell, Override, Region, State, FIXED_ISO,
};
use super::ingest_preview::{
    detect_profile, is_data_row, running_balance, ProfileColumns,
};
use super::support::{require_text, suite};

fn model_cell(value: &str, confidence: f64, unreadable: bool) -> Cell {
    Cell {
        value: value.to_string(),
        confidence,
        page: 1,
        region: Region { x: 0, y: 0, w: 10, h: 10 },
        unreadable,
    }
}

#[test]
fn confidence_threshold_is_point_eight_five_and_strictly_less_than() {
    let core = suite("sheet/js/modules-sheet-advanced/59_ingest_core.js");
    let cells = suite("sheet/js/modules-sheet-advanced/59b_ingest_cells.js");
    require_text(&core, "var THRESHOLD = 0.85;", "shipped threshold");
    require_text(&core, "THRESHOLD: THRESHOLD,", "threshold exported");
    require_text(&cells, "function isLow(cellValue) {", "isLow helper");
    require_text(
        &cells,
        "return Boolean(cellValue) && (!Number.isFinite(Number(cellValue.confidence)) || Number(cellValue.confidence) < C.THRESHOLD);",
        "isLow fails closed on non-numeric confidence",
    );
    assert_eq!(super::ingest_model::THRESHOLD, 0.85);
    assert!(!is_low_cell(Some(&model_cell("120.50", 0.85, false))));
    assert!(is_low_cell(Some(&model_cell("120.50", 0.849, false))));
    assert!(!is_low_cell(Some(&model_cell("120.50", 0.851, false))));
    assert!(is_low_value(true, Some(0.62)));
    assert!(is_low_value(true, None));
    assert!(!is_low_value(false, None));
}

#[test]
fn unreadable_is_source_flag_independent_of_numeric_gate() {
    let cells = suite("sheet/js/modules-sheet-advanced/59b_ingest_cells.js");
    require_text(&cells, "function isUnreadable(cellValue) {", "isUnreadable helper");
    require_text(
        &cells,
        "return Boolean(cellValue) && Boolean(cellValue.unreadable);",
        "unreadable reads source flag only",
    );
    assert!(is_unreadable(Some(&model_cell("x", 0.96, true))));
    assert!(is_unreadable(Some(&model_cell("x", 0.30, true))));
    assert!(!is_unreadable(Some(&model_cell("x", 0.96, false))));
    assert!(!is_unreadable(Some(&model_cell("", 0.96, false))));
    assert!(!is_unreadable(None));
}

#[test]
fn review_queue_selects_low_or_unreadable_cells_and_skips_headers() {
    let review = suite("sheet/js/modules-sheet-advanced/62_ingest_review.js");
    require_text(&review, "function reviewableCells(parse, fileId) {", "queue helper");
    require_text(&review, "if (!parse) return out;", "null parse returns empty");
    require_text(
        &review,
        "if (C.isLow(cellValue) || C.isUnreadable(cellValue)) {",
        "queue predicate",
    );
    let state = State::seeded();
    let parse = match state.parses.get("stmt") {
        Some(item) => item,
        None => {
            assert!(false, "seeded statement parse missing");
            return;
        }
    };
    let cells = reviewable_cells(Some(parse));
    assert_eq!(cells.len(), 3, "three flagged fixture cells");
    let labels: Vec<String> = cells
        .iter()
        .map(|(row, col)| cell_label(Some(parse), *row, *col))
        .collect();
    assert_eq!(labels, vec!["C3".to_string(), "C5".to_string(), "E9".to_string()]);
    assert!(cells.iter().all(|(row, col)| {
        is_low_cell(cell_at(Some(parse), *row, *col))
    }));
    assert!(cells.iter().all(|(row, _)| *row != 0), "header row excluded");
    assert!(reviewable_cells(None).is_empty());
}

#[test]
fn cell_keys_and_labels_are_deterministic_a1_provenance() {
    let cells = suite("sheet/js/modules-sheet-advanced/59b_ingest_cells.js");
    require_text(&cells, "function colName(index) {", "column name helper");
    require_text(&cells, "function cellLabel(parse, row, col) {", "cell label helper");
    require_text(
        &cells,
        "if (!parse || !parse.rows[row]) return \"?\";",
        "missing parse label",
    );
    require_text(&cells, "function cellAt(parse, row, col) {", "cellAt helper");
    require_text(&cells, "function cellKey(fileId, row, col) {", "cellKey helper");
    let state = State::seeded();
    let parse = state.parses.get("stmt");
    assert_eq!(cell_key("stmt", 2, 2), "stmt:2:2");
    assert_eq!(cell_label(parse, 0, 0), "A1");
    assert_eq!(cell_label(parse, 8, 4), "E9");
    assert_eq!(cell_label(None, 0, 0), "?");
    assert!(cell_at(parse, 99, 0).is_none());
}

#[test]
fn confirmation_resolves_low_cell_and_clears_formula_block() {
    let cells = suite("sheet/js/modules-sheet-advanced/59b_ingest_cells.js");
    require_text(&cells, "function isConfirmed(current, fileId, row, col) {", "confirmed helper");
    require_text(&cells, "function isResolved(current, fileId, row, col) {", "resolved helper");
    require_text(&cells, "function formulaBlocked(current, fileId, row, col) {", "blocked helper");
    require_text(&cells, "function effectiveValue(current, fileId, row, col) {", "effective value helper");
    let mut state = State::seeded();
    assert!(formula_blocked(&state, "stmt", 2, 2));
    state.confirmations.insert(cell_key("stmt", 2, 2));
    assert!(is_confirmed(&state, "stmt", 2, 2));
    assert!(is_resolved(&state, "stmt", 2, 2));
    assert!(!formula_blocked(&state, "stmt", 2, 2));
    assert_eq!(effective_value(&state, "stmt", 2, 2), "120.50");
}

#[test]
fn override_resolves_gate_without_confirmation_and_wins_value() {
    let cells = suite("sheet/js/modules-sheet-advanced/59b_ingest_cells.js");
    require_text(&cells, "function overrideFor(current, fileId, row, col) {", "override lookup");
    require_text(
        &cells,
        "if (corrected) return String(corrected.corrected);",
        "override wins effective value",
    );
    let mut state = State::seeded();
    state.overrides.push(Override {
        key: "stmt:4:2".to_string(),
        file_id: "stmt".to_string(),
        row: 4,
        col: 2,
        cell: "C5".to_string(),
        original: String::new(),
        corrected: "77.70".to_string(),
        author: "Local reviewer".to_string(),
        timestamp: FIXED_ISO.to_string(),
    });
    let state_ref = &state;
    match override_for(state_ref, "stmt", 4, 2) {
        Some(found) => assert_eq!(found.corrected, "77.70"),
        None => assert!(false, "override must be found"),
    }
    assert!(!is_confirmed(&state, "stmt", 4, 2));
    assert!(is_resolved(&state, "stmt", 4, 2));
    assert!(!formula_blocked(&state, "stmt", 4, 2));
    assert_eq!(effective_value(&state, "stmt", 4, 2), "77.70");
    assert!(override_for(&state, "stmt", 2, 2).is_none());
}

#[test]
fn numeric_parsing_accepts_grouped_decimal_and_rejects_junk() {
    let cells = suite("sheet/js/modules-sheet-advanced/59b_ingest_cells.js");
    require_text(&cells, "function toNumber(value) {", "toNumber helper");
    require_text(
        &cells,
        ".replace(/[^0-9.,-]/g, \"\").replace(/[.,](?=\\d{3}(?:[.,]|$))/g, \"\").replace(/,(?=\\d{1,2}$)/g, \".\").replace(/,/g, \"\")",
        "numeric cleanup pipeline",
    );
    assert_eq!(to_number("1,234.56"), Some(1234.56));
    assert_eq!(to_number("120.50"), Some(120.5));
    assert_eq!(to_number(""), None);
    assert_eq!(to_number("abc"), None);
}

#[test]
fn bank_profile_detection_identifies_five_statement_columns() {
    let cells = suite("sheet/js/modules-sheet-advanced/59b_ingest_cells.js");
    require_text(&cells, "function detectProfile(parse) {", "profile detector");
    require_text(
        &cells,
        "if (!parse || !Array.isArray(parse.columns)) return { kind: \"generic\", columns: {} };",
        "generic fallback",
    );
    let state = State::seeded();
    let profile = detect_profile(state.parses.get("stmt"));
    assert_eq!(profile.kind, "bank");
    let ProfileColumns { date, description, debit, credit, balance } = profile.columns;
    assert_eq!((date, description, debit, credit, balance), (0, 1, 2, 3, 4));
    assert_eq!(detect_profile(None).kind, "generic");
}

#[test]
fn structural_rows_are_excluded_from_data_row_gate() {
    let cells = suite("sheet/js/modules-sheet-advanced/59b_ingest_cells.js");
    require_text(&cells, "function isDataRow(parse, row) {", "data-row gate");
    require_text(
        &cells,
        "if (!parse || !parse.rows[row] || row === 0) return false;",
        "header row excluded",
    );
    require_text(
        &cells,
        "if (item.row === row && (item.kind === \"subtotal\" || item.kind === \"repeated-header\")) return false;",
        "structural rows excluded",
    );
    let state = State::seeded();
    let parse = state.parses.get("stmt");
    assert!(!is_data_row(parse, 0));
    assert!(is_data_row(parse, 2));
    assert!(!is_data_row(parse, 6));
    assert!(!is_data_row(parse, 7));
}

#[test]
fn column_types_use_saved_mapping_else_fixture_target() {
    let cells = suite("sheet/js/modules-sheet-advanced/59b_ingest_cells.js");
    require_text(
        &cells,
        "var TYPES = [\"text\", \"number\", \"date\", \"currency\"];",
        "allowed column types",
    );
    require_text(&cells, "function columnTypes(current, fileId) {", "column types helper");
    let mut state = State::seeded();
    assert_eq!(
        column_types(&state, "stmt"),
        vec!["date", "text", "currency", "currency", "currency"]
    );
    state.mappings.insert(
        "stmt".to_string(),
        vec!["date", "text", "number", "currency", "currency"]
            .iter()
            .map(|item| (*item).to_string())
            .collect(),
    );
    assert_eq!(
        column_types(&state, "stmt"),
        vec!["date", "text", "number", "currency", "currency"]
    );
}

#[test]
fn running_balance_blocks_exactly_unconfirmed_low_rows() {
    let cells = suite("sheet/js/modules-sheet-advanced/59b_ingest_cells.js");
    require_text(&cells, "function runningBalance(current, fileId) {", "running balance helper");
    require_text(&cells, "Math.abs(stated - running) > 0.01", "mismatch tolerance");
    let state = State::seeded();
    let result = running_balance(&state, "stmt");
    assert_eq!(result.kind, "bank");
    assert_eq!(result.blocked, 3);
    assert_eq!(result.mismatch, 0);
    assert_eq!(result.available, 6);
    let rows: Vec<usize> = result.rows.iter().map(|item| item.row).collect();
    assert_eq!(rows, vec![2, 4, 8]);
}

#[test]
fn resolving_flagged_cells_unblocks_rows_and_surfaces_mismatch() {
    let cells = suite("sheet/js/modules-sheet-advanced/59b_ingest_cells.js");
    require_text(&cells, "out.rows.push({ row: row, blocked: true, expected: null, stated: stated });", "blocked row shape");
    let mut state = State::seeded();
    state.confirmations.insert(cell_key("stmt", 2, 2));
    state.overrides.push(Override {
        key: "stmt:4:2".to_string(),
        file_id: "stmt".to_string(),
        row: 4,
        col: 2,
        cell: "C5".to_string(),
        original: String::new(),
        corrected: "77.70".to_string(),
        author: "Local reviewer".to_string(),
        timestamp: FIXED_ISO.to_string(),
    });
    let result = running_balance(&state, "stmt");
    assert_eq!(result.blocked, 1);
    assert_eq!(result.mismatch, 1);
    assert_eq!(result.available, 7);
    assert_eq!(result.rows.len(), 2);
    assert_eq!(result.rows[0].row, 8);
    assert_eq!(result.rows[1].row, 9);
    match result.rows[1].expected {
        Some(value) => assert!((value - 1244.8).abs() < 1e-9, "expected 1244.8"),
        None => assert!(false, "mismatch row has expected balance"),
    }
    match result.rows[1].stated {
        Some(value) => assert_eq!(value, 1322.5),
        None => assert!(false, "mismatch row has stated balance"),
    }
}
