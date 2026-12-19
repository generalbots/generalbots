//! Rust port of botui/ui/suite/tests/webtest-sheet-ocr/20_confidence_treatment.js.
//! Runtime VM assertions are pinned to shipped 62_ingest_review.js contracts
//! and mirrored by the pure-Rust ingest preview/correction models.

use super::ingest_model::{
    cell_at, cell_key, reviewable_cells, Override, State, FIXED_ISO,
};
use super::ingest_preview::{build_preview, provenance_line, record_correction};
use super::support::{require_text, suite};

fn review_source() -> String {
    suite("sheet/js/modules-sheet-advanced/62_ingest_review.js")
}

fn override_fixture(row: usize, col: usize, cell: &str, original: &str, corrected: &str) -> Override {
    Override {
        key: format!("stmt:{row}:{col}"),
        file_id: "stmt".to_string(),
        row,
        col,
        cell: cell.to_string(),
        original: original.to_string(),
        corrected: corrected.to_string(),
        author: "Local reviewer".to_string(),
        timestamp: FIXED_ISO.to_string(),
    }
}

#[test]
fn local_preview_is_deterministic_and_workbook_scoped() {
    let review = review_source();
    require_text(&review, "function buildPreview(current, fileId) {", "preview builder");
    require_text(
        &review,
        "return { fileId: fileId, rows: rows, createdAt: new Date().toISOString() };",
        "preview result shape and timestamp",
    );
    let state = State::seeded();
    let preview = build_preview(&state, "stmt");
    assert_eq!(preview.file_id, "stmt");
    assert_eq!(preview.created_at, FIXED_ISO);
    assert_eq!(preview.rows.len(), 7);
    assert!(preview.rows.iter().all(|row| row.cells.len() == 5));
    assert_eq!(preview.rows[0].cells[0].label, "A2");
    assert_eq!(preview.rows[0].cells[4].formula, "=E2");
    assert_eq!(preview.rows[1].cells[4].formula, "=E2+D3-C3");
}

#[test]
fn high_confidence_values_render_and_low_cells_are_blanked_and_blocked() {
    let review = review_source();
    require_text(
        &review,
        "var unconfirmed = C.isLow(raw) && !C.isResolved(current, fileId, row, col);",
        "unconfirmed low gate",
    );
    require_text(
        &review,
        "var status = blocked ? \"blocked\" : (isBalance && flag && !flag.blocked ? \"mismatch\" : \"ok\");",
        "preview status mapping",
    );
    require_text(
        &review,
        "value: blocked ? \"\" : C.effectiveValue(current, fileId, row, col),",
        "blocked cells blanked",
    );
    let state = State::seeded();
    let preview = build_preview(&state, "stmt");
    let row2 = &preview.rows[1].cells;
    assert_eq!(row2[0].value, "03/03/2026");
    assert_eq!(row2[0].status, "ok");
    assert_eq!(row2[2].label, "C3");
    assert_eq!(row2[2].status, "blocked");
    assert_eq!(row2[2].value, "");
    let row8 = &preview.rows[5].cells[4];
    assert_eq!(row8.label, "E9");
    assert_eq!(row8.status, "blocked");
    assert_eq!(row8.value, "");
}

#[test]
fn confirming_flagged_value_flips_its_preview_cell_to_ok() {
    let mut state = State::seeded();
    let before = build_preview(&state, "stmt");
    assert_eq!(before.rows[1].cells[2].status, "blocked");
    state.confirmations.insert(cell_key("stmt", 2, 2));
    let after = build_preview(&state, "stmt");
    assert_eq!(after.rows[1].cells[2].status, "ok");
    assert_eq!(after.rows[1].cells[2].value, "120.50");
}

#[test]
fn override_clears_gate_for_affected_cell_only() {
    let mut state = State::seeded();
    state.overrides.push(override_fixture(4, 2, "C5", "", "77.70"));
    let preview = build_preview(&state, "stmt");
    assert_eq!(preview.rows[3].cells[2].status, "ok");
    assert_eq!(preview.rows[3].cells[2].value, "77.70");
    assert_eq!(preview.rows[5].cells[4].status, "blocked");
    assert_eq!(preview.rows[1].cells[2].status, "blocked");
}

#[test]
fn correction_form_records_provenance_and_never_edits_source_cell() {
    let review = review_source();
    require_text(&review, "function renderCorrectionForm(host, ctx) {", "correction form");
    require_text(&review, "var corrected = input.value.trim();", "trim correction");
    require_text(&review, "if (!corrected) {", "blank correction guard");
    require_text(
        &review,
        "ctx.setStatus(t(\"sheet-ingest-correction-required\", \"Enter a corrected value.\"), true);",
        "blank correction error",
    );
    require_text(&review, "target.overrides.push({", "override append");
    require_text(
        &review,
        "original: C.isUnreadable(original) ? \"\" : original.value,",
        "unreadable original blanked",
    );
    require_text(&review, "corrected: corrected.slice(0, 200),", "corrected capped");
    require_text(&review, "timestamp: new Date().toISOString(),", "provenance timestamp");
    require_text(&review, "input.value = \"\";", "input cleared");
    require_text(&review, "ctx.rerender();", "rerender after correction");
    let mut state = State::seeded();
    let parse = match state.parses.get("stmt") {
        Some(item) => item,
        None => {
            assert!(false, "seeded parse missing");
            return;
        }
    };
    let expected_options = reviewable_cells(Some(parse)).len();
    let outcome = record_correction(&mut state, "4:2", "  77.70  ");
    assert!(outcome.recorded);
    assert_eq!(outcome.picker_options, expected_options);
    assert_eq!(state.overrides.len(), 1);
    assert_eq!(state.overrides[0].key, "stmt:4:2");
    assert_eq!(state.overrides[0].cell, "C5");
    assert_eq!(state.overrides[0].original, "");
    assert_eq!(state.overrides[0].corrected, "77.70");
    assert_eq!(state.overrides[0].timestamp, FIXED_ISO);
    let parse_after = state.parses.get("stmt");
    match cell_at(parse_after, 4, 2) {
        Some(item) => assert_eq!(item.value, ""),
        None => assert!(false, "source cell remains present"),
    }
    assert_eq!(outcome.input_after, "");
    assert!(outcome.rerenders > 0);
}

#[test]
fn blank_correction_is_rejected_without_writing_override() {
    let review = review_source();
    require_text(
        &review,
        "\"Enter a corrected value.\"",
        "required correction copy",
    );
    let mut state = State::seeded();
    let outcome = record_correction(&mut state, "4:2", "   ");
    assert!(!outcome.recorded);
    assert!(state.overrides.is_empty());
    assert_eq!(outcome.statuses.len(), 1);
    assert!(outcome.statuses[0].is_error);
    assert_eq!(outcome.input_after, "   ");
}

#[test]
fn provenance_log_renders_override_beside_untouched_original() {
    let review = review_source();
    require_text(&review, "function renderLog(host, ctx) {", "provenance log renderer");
    require_text(&review, "\"ss-ingest-detail\"", "provenance detail class");
    require_text(&review, "t(\"sheet-ingest-override-item\",", "override item template");
    require_text(&review, "\"sheet-ingest-source-empty\"", "empty original fallback");
    let mut state = State::seeded();
    state
        .overrides
        .push(override_fixture(2, 2, "C3", "120.50", "125.00"));
    let line = provenance_line(&state.overrides[0]);
    assert!(line.starts_with("C3"), "log line starts with cell label");
    assert!(line.find("125.00").map_or(false, |at| at > 0), "log line shows correction");
    let parse = state.parses.get("stmt");
    match cell_at(parse, 2, 2) {
        Some(item) => assert_eq!(item.value, "120.50"),
        None => assert!(false, "original source cell remains"),
    }
}

#[test]
fn rendered_preview_markup_exposes_blocked_status_and_formula_cells() {
    let review = review_source();
    require_text(
        &review,
        "var td = C.element(\"td\", \"ss-ingest-status-\" + item.status, statusText);",
        "status class per preview cell",
    );
    require_text(
        &review,
        "tr.appendChild(C.element(\"td\", \"ss-ingest-formula-cell\", item.formula || \"\"));",
        "formula cell class",
    );
    require_text(&review, "renderPreview(body, ctx);", "preview rendered into body");
    let state = State::seeded();
    let built = build_preview(&state, "stmt");
    let mut blocked = 0usize;
    let mut ok = 0usize;
    let mut formula_cells = 0usize;
    for row in &built.rows {
        for item in &row.cells {
            formula_cells += 1;
            match item.status.as_str() {
                "blocked" => blocked += 1,
                "ok" => ok += 1,
                _ => {}
            }
        }
    }
    assert_eq!(blocked, 3);
    assert_eq!(ok, 32);
    assert_eq!(formula_cells, 35);
}
