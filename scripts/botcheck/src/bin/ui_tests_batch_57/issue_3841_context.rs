use super::sheet_context_fixture::{
    other_book, plan_book, selection_range, value_text, ContextEnv, I18N_KEYS,
};
use super::sheet_model::Cell;
use super::support::{has_ftl_key, read, require_match, require_text, ui_catalog, LOCALES};
use serde_json::{json, Value};

#[test]
fn sheet_context_sources_and_locales_cover_the_dialog() {
    let request = read("botui/ui/suite/sheet/sheet-inline/01c_ai_request.js");
    let range = read("botui/ui/suite/sheet/sheet-inline/01f_ai_range.js");
    let transport = read("botui/ui/suite/sheet/sheet-inline/01g_ai_transport.js");
    let result = read("botui/ui/suite/sheet/sheet-inline/01_sidebar_a.js");
    require_text(&request, "var MAX_CELLS = 500;", "cell bound");
    require_text(&request, "parameters.sheet_id = snapshot.sheetId;", "workbook id emitted");
    require_text(&request, "parameters.id = snapshot.sheetId;", "legacy id rewritten");
    require_text(&request, "parameters.worksheet_index = snapshot.worksheetIndex;", "worksheet index emitted");
    require_text(&request, "parameters.worksheet_id = snapshot.worksheetId", "worksheet id emitted");
    require_text(&request, "parameters.selection = selection;", "selection emitted");
    require_text(&request, "parameters.active_cell = selection.active_cell;", "active cell emitted");
    require_text(&request, "\"sheet-ai-stale-workbook\"", "stale workbook key");
    require_text(&request, "This AI request belongs to another workbook. Close and reopen the assistant.", "stale message");
    require_match(&request, r"staleReason\(snapshot, form\)", "stale check before transport");
    require_text(&range, "data-sheet-ai-change-range", "change range control");
    require_text(&range, "data-sheet-ai-picker", "range picker");
    require_text(&range, "data-sheet-ai-range-hint", "picker hint");
    require_text(&range, "data-sheet-ai-range-input", "picker input");
    require_text(&range, "data-sheet-ai-range-cancel", "picker cancel");
    require_text(&range, "form.__sheetAiPicking = snapshot.selection || null;", "picker stores previous target");
    require_text(&range, "delete form.__sheetAiPicking;", "picker clears session");
    require_text(&range, "form.__sheetAiPicking || panel.querySelector(\"[data-sheet-ai-picker]\")", "duplicate picker refused");
    require_text(&range, "window.SheetAIRange = {", "range API exposed");
    require_text(&transport, "window.SheetAITransport = {", "transport API exposed");
    require_text(&result, "if (action === \"sheet.cell.set\") {", "cell set proposal supported");
    require_text(&result, "target.setAttribute(\"data-state\", \"stale\");", "stale result state");

    for locale in LOCALES {
        let catalog = ui_catalog(locale);
        for key in I18N_KEYS {
            assert!(has_ftl_key(&catalog, key), "{locale} carries {key}");
        }
    }
    let pt = ui_catalog("pt-BR");
    require_match(&pt, r"(?m)^sheet-ai-change-range = Alterar intervalo$", "pt-BR change range label");
    require_match(&pt, r"(?m)^sheet-ai-select-cells = Selecione as células…$", "pt-BR select cells label");
}

#[test]
fn snapshot_carries_workbook_worksheet_selection_formula_and_refreshes_edits() {
    let mut env = ContextEnv::new();
    let plan = plan_book();
    let first = env.add_window(&plan, "sheet-1");
    let form = env.open_dialog(first);
    assert_eq!(env.windows[first].range_line_text, "Actual · B2", "dialog shows worksheet and range");

    let request = env.submit(form);
    assert!(!request.prevented, "a live dialog is allowed to submit");
    assert_eq!(request.parameters.get("sheet_id").map(value_text), Some("s1".to_string()), "request carries workbook id");
    assert_eq!(request.parameters.get("id").map(value_text), Some("s1".to_string()), "legacy id rewritten to snapshot");
    assert_eq!(request.parameters.get("worksheet_index"), Some(&json!(1)), "request carries worksheet_index 1");
    assert_eq!(request.parameters.get("worksheet_id").map(value_text), Some("ws-actual".to_string()), "request carries worksheet id");
    assert_eq!(request.parameters.get("worksheet_name").map(value_text), Some("Actual".to_string()), "request carries worksheet name");
    assert_eq!(selection_range(&request.parameters), Some("B2".to_string()), "request carries selection.range B2");
    let selection = match request.parameters.get("selection") {
        Some(selection) => selection,
        None => { assert!(false, "selection missing"); unreachable!() },
    };
    assert_eq!(selection.get("sheet_id").and_then(Value::as_str), Some("s1"), "selection scoped to workbook");
    assert_eq!(selection.get("worksheet_index"), Some(&json!(1)), "selection scoped to worksheet 1");
    let cells = selection.get("cells").and_then(Value::as_array).cloned().unwrap_or_default();
    assert_eq!(cells.len(), 1, "selection carries one cell");
    assert_eq!(cells[0].get("address").and_then(Value::as_str), Some("B2"));
    assert_eq!(cells[0].get("formula").and_then(Value::as_str), Some("=SUM(A1:A2)"), "selection carries B2 formula");
    assert_eq!(
        request.parameters.get("active_cell").and_then(|cell| cell.get("address")).and_then(Value::as_str),
        Some("B2"),
        "active_cell names B2"
    );

    env.instances[first].set_cell(1, 1, Cell::with_formula("99", "=SUM(A1:A2)+39"));
    let refreshed = env.submit(form);
    let refreshed_cells = refreshed
        .parameters
        .get("selection")
        .and_then(|selection| selection.get("cells"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    assert_eq!(refreshed_cells[0].get("value").and_then(Value::as_str), Some("99"), "unsaved edits refreshed at submit");
    assert_eq!(refreshed_cells[0].get("formula").and_then(Value::as_str), Some("=SUM(A1:A2)+39"));

    let other = other_book();
    env.instances[first].switch_book(&other);
    let stale = env.submit(form);
    assert!(stale.prevented, "a stale dialog is refused before transport");
    assert!(stale.parameters.get("sheet_id").is_none(), "no stale workbook id is emitted");
    assert!(
        env.windows[first].response_text.to_lowercase().contains("another workbook"),
        "panel explains why dialog was refused: {}",
        env.windows[first].response_text
    );
}

#[test]
fn two_windows_keep_independent_snapshots_and_advanced_card_binds_same_one() {
    let mut env = ContextEnv::new();
    let plan = plan_book();
    let other = other_book();
    let first = env.add_window(&plan, "sheet-1");
    let second = env.add_window(&other, "sheet-2");
    env.instances[first].switch_book(&plan);
    let first_form = env.open_dialog(first);
    let second_form = env.open_dialog(second);
    let first_request = env.submit(first_form);
    let second_request = env.submit(second_form);
    assert_eq!(first_request.parameters.get("sheet_id").map(value_text), Some("s1".to_string()), "window 1 keeps own workbook");
    assert_eq!(second_request.parameters.get("sheet_id").map(value_text), Some("s2".to_string()), "window 2 keeps own workbook");
    let second_cells = second_request
        .parameters
        .get("selection")
        .and_then(|selection| selection.get("cells"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    assert_eq!(second_cells[0].get("formula").and_then(Value::as_str), Some("=1+6"), "window 2 captures own formula");

    env.click_advanced_card(second);
    let card_form = env.set_card_form(second, "Explain Beta");
    let card_request = env.submit(card_form);
    assert_eq!(card_request.parameters.get("sheet_id").map(value_text), Some("s2".to_string()), "card binds workbook");
    assert_eq!(card_request.parameters.get("worksheet_index"), Some(&json!(1)), "card binds worksheet");
}

#[test]
fn range_picker_updates_typed_ranges_guards_duplicates_and_cancel_restores() {
    let mut env = ContextEnv::new();
    let plan = plan_book();
    let first = env.add_window(&plan, "sheet-1");
    let range_form = env.open_dialog(first);
    env.instances[first].set_cell(1, 1, Cell::with_formula("99", "=SUM(A1:A2)+39"));
    env.active_window = Some(first);
    assert_eq!(
        env.windows[first].change_button.as_deref(),
        Some("Change range"),
        "dialog offers Alterar intervalo control"
    );
    assert!(env.click_change(first), "Alterar intervalo opens range picker");
    let picker = match env.windows[first].picker.as_ref() {
        Some(picker) => picker,
        None => { assert!(false, "picker missing"); unreachable!() },
    };
    assert!(picker.hint.to_lowercase().contains("select the cells"), "picker asks for cells");
    assert_eq!(picker.input, "B2", "picker starts from current AI target");
    assert!(!env.click_change(first), "a second activation of Alterar intervalo is refused");
    env.click_change(first);
    assert!(env.windows[first].picker.is_some(), "repeated activation never stacks a second picker");

    env.select_bounds(super::sheet_model::Bounds {
        start_row: 0,
        start_col: 0,
        end_row: 1,
        end_col: 1,
    });
    let picker = match env.windows[first].picker.as_ref() {
        Some(picker) => picker,
        None => { assert!(false, "picker missing after select"); unreachable!() },
    };
    assert_eq!(picker.state, "picked", "picker reports picked range");
    assert!(picker.hint.to_lowercase().contains("ai target updated to a1:b2"), "picker confirms new target");
    assert_eq!(env.windows[first].range_line_text, "Actual · A1:B2", "panel line follows picked range");

    let picked = env.submit(range_form);
    assert_eq!(selection_range(&picked.parameters), Some("A1:B2".to_string()), "request carries picked range");
    let picked_cells = picked
        .parameters
        .get("selection")
        .and_then(|selection| selection.get("cells"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    assert_eq!(picked_cells.len(), 4, "picked range refreshes every cell");
    assert!(
        picked_cells
            .iter()
            .any(|cell| cell.get("address").and_then(Value::as_str) == Some("B2")
                && cell.get("value").and_then(Value::as_str) == Some("99")),
        "picked range keeps unsaved edits"
    );

    env.set_picker_input(first, "C3:D4");
    env.press_enter(first);
    assert!(env.windows[first].picker.is_none(), "Use range closes the picker");
    let typed = env.submit(range_form);
    assert_eq!(selection_range(&typed.parameters), Some("C3:D4".to_string()), "typed A1 range becomes AI target");

    assert!(env.click_change(first), "reopening picker succeeds");
    let picker = match env.windows[first].picker.as_ref() {
        Some(picker) => picker,
        None => { assert!(false, "picker missing on reopen"); unreachable!() },
    };
    assert!(picker.hint.to_lowercase().contains("select the cells"), "reopening asks for cells again");
    env.set_picker_input(first, "not-a-range");
    env.press_enter(first);
    let picker = match env.windows[first].picker.as_ref() {
        Some(picker) => picker,
        None => { assert!(false, "picker should stay open for invalid range"); unreachable!() },
    };
    assert_eq!(picker.state, "invalid", "invalid range keeps picker open");
    assert!(picker.hint.to_lowercase().contains("valid range"), "invalid range gives guidance");

    env.select_bounds(super::sheet_model::Bounds {
        start_row: 0,
        start_col: 0,
        end_row: 1,
        end_col: 1,
    });
    env.cancel_picker(first);
    assert!(env.windows[first].picker.is_none(), "Cancel selection closes picker");
    let cancelled = env.submit(range_form);
    assert_eq!(selection_range(&cancelled.parameters), Some("C3:D4".to_string()), "Cancel restores previous AI target");
}
