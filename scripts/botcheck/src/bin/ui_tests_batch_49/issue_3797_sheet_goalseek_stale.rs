//! Port of `botui/ui/suite/tests/issue_3797_sheet_goalseek_stale_offline.js`.

use super::support::{read_suite, require_text};

include!("issue_3797_model.rs");

#[test]
fn editing_destination_after_solve_blocks_apply_and_writes_nothing() {
    let mut state = GoalSeek::new(base_cells(), "B1", "20", "A1");
    state.solve();
    assert!(!state.apply_disabled);
    assert!(state.result_text.contains("10"));
    assert!(state.writes.is_empty());
    state.edit_input(2, "C1");
    assert!(state.apply_disabled);
    assert_eq!(state.apply_label, "Re-solve first");
    assert!(state.status_text.contains("Solve again"));
    assert!(state.result_text.contains("Solve again"));
    assert!(!state.result_text.contains("10"));
    state.apply();
    assert!(state.writes.is_empty());
    assert_eq!(state.cell_value("A1"), "3");
    assert_eq!(state.cell_value("C1"), "0");

    state.set_input_silent(0, "D1");
    state.set_input_silent(1, "6");
    state.solve();
    assert!(!state.apply_disabled);
    assert!(state.result_text.contains("12"));
    state.apply();
    assert_eq!(state.writes.len(), 1);
    assert_eq!(
        state.writes[0],
        ("C1".to_string(), "12".to_string())
    );
    assert_eq!(state.cell_value("A1"), "3");
    assert_eq!(state.cell_value("B1"), "6");
    assert_eq!(state.cell_value("C1"), "12");
    assert!(state.status_text.contains("Wrote"));

    state.set_input_silent(0, "B1");
    state.set_input_silent(1, "20");
    state.set_input_silent(2, "A1");
    state.solve();
    let writes_before = state.writes.len();
    state.edit_input(0, "D1");
    assert!(state.apply_disabled);
    state.apply();
    assert_eq!(state.writes.len(), writes_before);
}

#[test]
fn invalid_solve_clears_old_result_and_disables_apply() {
    let mut state = GoalSeek::new(base_cells(), "B1", "20", "A1");
    state.solve();
    assert!(!state.apply_disabled);
    state.set_input_silent(1, "");
    state.solve();
    assert!(state.apply_disabled);
    assert!(state.focus_value);
    assert!(!state.result_text.contains("10"));
    assert!(state.status_text.contains("Enter numeric values"));
    state.apply();
    assert!(state.writes.is_empty());
    assert_eq!(state.cell_value("A1"), "3");
}

#[test]
fn formula_or_worksheet_change_invalidates_preview() {
    let mut state = GoalSeek::new(base_cells(), "B1", "20", "A1");
    state.solve();
    assert!(!state.apply_disabled);
    state.set_cell("B1", "=A1*4", "12");
    state.apply();
    assert!(state.writes.is_empty());
    assert!(state.apply_disabled);
    assert!(state.status_text.contains("Solve again"));

    state.solve();
    assert!(!state.apply_disabled);
    state.set_worksheet(1);
    state.apply();
    assert!(state.writes.is_empty());
    assert!(state.apply_disabled);
}

#[test]
fn shipped_goalseek_contract_matches_preview_invalidation() {
    let source = read_suite("sheet/js/modules-sheet-advanced/41_structured_goalseek.js");
    require_text(&source, "function capturePreview(target, goal, changing, solution)", "preview snapshot");
    require_text(&source, "Object.freeze({", "frozen preview");
    require_text(&source, "targetFormula: formulaOf(targetPos.row, targetPos.col),", "formula snapshot");
    require_text(&source, "changingStart: cellText(changingPos.row, changingPos.col),", "changing cell snapshot");
    require_text(&source, "workbook: context.workbook, worksheet: context.worksheet, grid: context.grid,", "workbook scope snapshot");
    require_text(&source, "function previewStillValid()", "preview validity");
    require_text(
        &source,
        "if (inputs.target !== preview.target || inputs.changing !== preview.changing || inputs.goal !== preview.goal) return false;",
        "input changes invalidate",
    );
    require_text(
        &source,
        "if (context.workbook !== preview.workbook || context.worksheet !== preview.worksheet || context.grid !== preview.grid) return false;",
        "workbook changes invalidate",
    );
    require_text(
        &source,
        "if (formulaOf(targetPos.row, targetPos.col) !== preview.targetFormula) return false;",
        "formula change invalidates",
    );
    require_text(
        &source,
        "if (changingText !== preview.changingStart) return false;",
        "changing value change invalidates",
    );
    require_text(&source, "function clearPreview(announceStale)", "clear preview");
    require_text(&source, "apply.disabled = true;", "disable Apply");
    require_text(&source, "The inputs changed. Solve again.", "stale announcement");
    require_text(&source, "form.addEventListener(\"input\", invalidateFromInput);", "input invalidation");
    require_text(&source, "form.addEventListener(\"change\", invalidateFromInput);", "change invalidation");
    require_text(&source, "Enter numeric values for the target and changing cells.", "invalid solve copy");
    require_text(&source, "if (!reviewed) {", "missing preview guard");
    require_text(&source, "if (!previewStillValid()) {", "stale guard before write");
    require_text(&source, "S.writeValue(changing, proposed", "write uses reviewed destination");
    require_text(&source, "Wrote {value} to {cell}; undo is available.", "acknowledged write copy");
    require_text(&source, "\"Re-solve first\"", "stale Apply label");
}
