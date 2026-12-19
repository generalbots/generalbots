use super::ingest_model::{cell_at, FIXED_ISO};
use super::ingest_state::{
    empty_state, ensure_parse, override_log_line, push_correction, OverrideEntry,
};
use super::support::{read, require_text};

const REVIEW: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/62_ingest_review.js";

#[test]
fn reviewable_cells_lists_low_confidence_and_unreadable_cells_only() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    let cells = state.reviewable_cells("stmt");
    assert_eq!(cells.len(), 3);
    assert!(cells.contains(&(2, 2)));
    assert!(cells.contains(&(4, 2)));
    assert!(!cells.contains(&(0, 0)));
    assert!(state.reviewable_cells("missing").is_empty());
    assert!(super::ingest_model::reviewable_cells(None).is_empty());
    let source = read(REVIEW);
    require_text(
        &source,
        "if (C.isLow(cellValue) || C.isUnreadable(cellValue)) {",
        "reviewableCells checks low or unreadable",
    );
}

#[test]
fn a_correction_records_original_correction_author_and_fixed_timestamp() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    let picker_children = state.reviewable_cells("stmt").len();
    assert_eq!(picker_children, 3);
    let parse = match state.parses.get("stmt") {
        Some(parse) => parse.clone(),
        None => return,
    };
    let saved = push_correction(&mut state, &parse, "stmt", 4, 2, "  77.70  ");
    assert!(saved);
    assert_eq!(state.overrides.len(), 1);
    let item = match state.overrides.first() {
        Some(item) => item,
        None => return,
    };
    assert_eq!(item.key, "stmt:4:2");
    assert_eq!(item.cell, "C5");
    assert_eq!(item.original, "");
    assert_eq!(item.corrected, "77.70");
    assert_eq!(item.author, "Local reviewer");
    assert_eq!(item.timestamp, FIXED_ISO);
    assert_eq!(state.effective_value("stmt", 4, 2), "77.70");
    assert!(state.is_resolved("stmt", 4, 2));
    assert!(!state.formula_blocked("stmt", 4, 2));
    let source = read(REVIEW);
    for token in [
        "var corrected = input.value.trim();",
        "key: key,",
        "cell: C.cellLabel(parse, row, col),",
        "original: C.isUnreadable(original) ? \"\" : original.value,",
        "corrected: corrected.slice(0, 200),",
        "author: t(\"sheet-ingest-author-local\", \"Local reviewer\"),",
        "timestamp: new Date().toISOString(),",
    ] {
        require_text(&source, token, "correction record contract");
    }
}

#[test]
fn the_provenance_log_renders_a_recorded_override_without_changing_source() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    state.overrides.push(OverrideEntry {
        key: "stmt:2:2".to_string(),
        file_id: "stmt".to_string(),
        row: 2,
        col: 2,
        cell: "C3".to_string(),
        original: "120.50".to_string(),
        corrected: "125.00".to_string(),
        author: "<a>".to_string(),
        timestamp: FIXED_ISO.to_string(),
    });
    let line = match state.overrides.first() {
        Some(item) => override_log_line(item),
        None => String::new(),
    };
    assert!(line.starts_with("C3"));
    match line.find("125.00") {
        Some(index) => assert!(index > 0),
        None => assert!(false, "log line should include corrected value"),
    }
    let parse = match state.parses.get("stmt") {
        Some(parse) => parse,
        None => return,
    };
    match cell_at(Some(parse), 2, 2) {
        Some(item) => assert_eq!(item.value, "120.50"),
        None => assert!(false, "source cell missing"),
    }
    let source = read(REVIEW);
    require_text(&source, "var list = C.element(\"div\", \"ss-ingest-log\");", "log container");
    require_text(&source, "t(\"sheet-ingest-override-item\",", "override item template");
    require_text(
        &source,
        "\"{ $cell }: { $original } \\u2192 { $corrected } by { $author } at { $time }\", {",
        "override item format",
    );
}

#[test]
fn a_blank_correction_is_rejected_and_never_writes_an_override() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    let parse = match state.parses.get("stmt") {
        Some(parse) => parse.clone(),
        None => return,
    };
    let saved = push_correction(&mut state, &parse, "stmt", 4, 2, "   ");
    assert!(!saved);
    assert!(state.overrides.is_empty());
    let source = read(REVIEW);
    require_text(&source, "if (!corrected) {", "blank correction guard");
    require_text(
        &source,
        "ctx.setStatus(t(\"sheet-ingest-correction-required\", \"Enter a corrected value.\"), true);",
        "blank correction error status",
    );
}

#[test]
fn creating_a_preview_persists_formatted_local_rows_with_balance_formulas() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    let built = state.build_preview("stmt");
    state.preview = Some(built);
    let preview = match state.preview.as_ref() {
        Some(preview) => preview,
        None => return,
    };
    assert_eq!(preview.rows.len(), 7);
    assert_eq!(preview.created_at, FIXED_ISO);
    let first = &preview.rows[0].cells;
    assert_eq!(first[0].format, "date");
    assert_eq!(first[4].label, "E2");
    assert_eq!(first[4].formula, "=E2");
    assert_eq!(preview.rows[1].cells[4].formula, "=E2+D3-C3");
    assert!(preview.rows.iter().all(|row| row.cells.len() == 5));
    let source = read(REVIEW);
    for token in [
        "var formula = !blocked && isBalance",
        "? (row === 1",
        "? \"=\" + C.colName(col) + (row + 1)",
        "\"=\" + C.colName(col) + row + \"+\" +",
        "return { fileId: fileId, rows: rows, createdAt: new Date().toISOString() };",
    ] {
        require_text(&source, token, "preview formula contract");
    }
}

#[test]
fn blocked_cells_carry_no_derived_formula_regression_2494() {
    let mut state = empty_state();
    ensure_parse(&mut state, "stmt");
    let preview = state.build_preview("stmt");
    let blocked = &preview.rows[5].cells[4];
    assert_eq!(blocked.label, "E9");
    assert_eq!(blocked.status, "blocked");
    assert_eq!(blocked.value, "");
    assert_eq!(blocked.formula, "");
    let source = read(REVIEW);
    require_text(
        &source,
        "var blocked = unconfirmed || (inputs.indexOf(col) >= 0 && C.formulaBlocked(current, fileId, row, col));",
        "blocked cell detection",
    );
    require_text(
        &source,
        "value: blocked ? \"\" : C.effectiveValue(current, fileId, row, col),",
        "blocked cell value is blank",
    );
}
