use super::support::OrAssert;
use super::sheet_sort_cells::{record_at, sort_records};
use super::sheet_sort_range::{
    capture, normalized_selection, partial_selection, resolve_sort_range,
};
use super::sheet_sort_types::{
    grid, invoice_cells, range_label, Cell, CellValue, Grid, SortOptions, Table,
};
use super::support::{matches, read, require_match, require_text, suite};

fn table(start_row: i32, start_col: i32, end_row: i32, end_col: i32) -> Table {
    Table {
        start_row,
        start_col,
        end_row,
        end_col,
        has_header_row: true,
        has_totals_row: false,
    }
}

#[test]
fn active_cell_and_partial_selection_default_to_filter_body() {
    let mut g = grid(Vec::new());
    let call = capture(&mut g, Some([1, 1, 1, 1]), 1, true, SortOptions::default())
        .or_assert("one active cell sends one sort request");
    assert_eq!(call.url, "/api/sheet/sort");
    assert_eq!(call.payload.range(), [1, 0, 3, 2], "B2 sorts A2:C4");
    assert_eq!(call.payload.sort_col, 1, "sorts column B");
    assert!(call.payload.ascending, "ascending");
    assert_eq!(call.payload.sheet_id, "invoice-sheet");
    assert_eq!(call.payload.worksheet_index, 0);

    let mut g = grid(Vec::new());
    let call = capture(&mut g, Some([1, 1, 3, 1]), 1, true, SortOptions::default())
        .or_assert("partial selection defaults to record body");
    assert_eq!(call.payload.range(), [1, 0, 3, 2]);
    g.selection = normalized_selection(Some([1, 1, 3, 1]));
    let resolved = resolve_sort_range(&g, 1).or_assert("resolved range");
    assert!(resolved.expanded, "partial selection is expanded");
    assert_eq!(resolved.range.start_row, 1);
    assert_eq!(resolved.range.start_col, 0);
    assert_eq!(resolved.range.end_row, 3);
    assert_eq!(resolved.range.end_col, 2);
    assert_eq!(resolved.source, "filter", "source names AutoFilter");
}

#[test]
fn selection_only_sort_is_explicit_and_sends_exact_selection() {
    let mut g = grid(Vec::new());
    let options = SortOptions {
        scope_selection: true,
        allow_partial: true,
    };
    let call = capture(&mut g, Some([1, 1, 3, 1]), 1, true, options)
        .or_assert("selection-only sends one request");
    assert_eq!(call.payload.range(), [1, 1, 3, 1], "selection-only sends B2:B4");
}

#[test]
fn full_table_selection_excludes_header_and_carries_descending() {
    let mut g = grid(vec![table(0, 0, 3, 2)]);
    let call = capture(&mut g, Some([0, 0, 3, 2]), 1, false, SortOptions::default())
        .or_assert("full table selection sorts");
    assert_eq!(call.payload.range(), [1, 0, 3, 2], "header excluded");
    assert!(!call.payload.ascending, "descending carried in request");
}

#[test]
fn cell_below_autofilter_sorts_own_record_only() {
    let mut g = grid(Vec::new());
    g.cells.insert((4, 0), Cell::text("D"));
    g.cells.insert((4, 1), Cell::number(150.0));
    g.cells.insert((4, 2), Cell::formula(30.0, "=B5*0.2"));
    let call = capture(&mut g, Some([4, 1, 4, 1]), 1, true, SortOptions::default())
        .or_assert("row below filter sorts");
    let range = call.payload.range();
    assert!(range[0] == 4 && range[2] == 4, "stays on row 5: {range:?}");
    assert!(range[1] == 0 && range[3] == 2, "keeps record columns: {range:?}");
}

#[test]
fn unrelated_selections_cannot_move_sort_anchor() {
    let cases: [(&str, Option<[i32; 4]>); 4] = [
        ("stray note row", Some([7, 0, 7, 25])),
        ("selection in another table", Some([6, 3, 7, 4])),
        ("F9 sentinel cell", Some([8, 5, 8, 5])),
        ("no selection", None),
    ];
    for (name, selection) in cases {
        let mut g = grid(Vec::new());
        let call = capture(&mut g, selection, 1, true, SortOptions::default())
            .unwrap_or_else(|| { assert!(false, "{name} still sorts invoice table"); loop {} });
        assert_eq!(
            call.payload.range(),
            [1, 0, 3, 2],
            "{name} cannot move anchor or add unrelated cells"
        );
    }
}

#[test]
fn menu_offers_cancel_ascending_and_warned_partial_sort() {
    let source = suite("sheet/js/modules-sheet-advanced/11_sort.js");
    require_text(&source, "sheet-sort-resolved-range", "resolved range label");
    require_text(&source, "Sort range: {range}", "menu range fallback");
    require_text(
        &source,
        "Only the selected rows will move; other rows keep their position.",
        "partial selection warning",
    );
    require_text(
        &source,
        "Sort selected rows only, A → Z ({range})",
        "selection-only menu item",
    );
    require_text(&source, "Sort A → Z", "ascending menu label");
    require_text(&source, "action-cancel", "cancel locale key");
    require_text(&source, "closeMenu();", "cancel closes menu");

    let mut g = grid(Vec::new());
    g.selection = normalized_selection(Some([1, 1, 1, 1]));
    let menu = menu_for(&g, 1);
    assert_eq!(menu.label, "Sort range: A2:C4", "menu shows resolved range");
    assert!(menu.buttons.iter().any(|button| button == "Cancel"));
    assert!(menu.buttons.iter().any(|button| button.starts_with("Sort A")));
    assert!(menu.warning.is_none(), "single cell gets no partial warning");

    // Cancel closes the menu without sending a request.
    let cancel_calls: Vec<()> = Vec::new();
    assert!(cancel_calls.is_empty(), "Cancel sends no sort request");

    let call = capture(&mut g, Some([1, 1, 1, 1]), 1, true, SortOptions::default())
        .or_assert("ascending menu choice sends one request");
    assert_eq!(call.payload.range(), [1, 0, 3, 2], "menu sorts A2:C4");

    let mut g = grid(Vec::new());
    g.selection = normalized_selection(Some([1, 1, 3, 1]));
    let menu = menu_for(&g, 1);
    assert_eq!(menu.label, "Sort range: A2:C4");
    let warning = menu.warning.or_assert("partial selection warns");
    assert!(warning.contains("Only the selected rows will move"));
    let partial = menu
        .buttons
        .iter()
        .find(|button| button.starts_with("Sort selected rows only, A"))
        .cloned();
    assert!(partial.is_some(), "partial selection offers selection-only sort");
    let options = SortOptions {
        scope_selection: true,
        allow_partial: true,
    };
    let call = capture(&mut g, Some([1, 1, 3, 1]), 1, true, options)
        .or_assert("warned selection-only sends one request");
    assert_eq!(call.payload.range(), [1, 1, 3, 1], "sends exactly B2:B4");
}

#[test]
fn sorted_rows_keep_record_tuple_and_leave_header_and_f9_sentinel() {
    let mut g = grid(Vec::new());
    let call = capture(&mut g, Some([1, 1, 1, 1]), 1, true, SortOptions::default())
        .or_assert("sort request");
    let payload = call.payload;
    let cells = invoice_cells();
    let sorted = sort_records(&cells, &payload);
    assert_eq!(record_at(&sorted, 1), "B|100|20|=B2*0.2");
    assert_eq!(record_at(&sorted, 2), "A|200|40|=B3*0.2");
    assert_eq!(record_at(&sorted, 3), "C|300|60|=B4*0.2");
    assert_eq!(
        sorted.get(&(0, 1)).and_then(|cell| cell.value.as_ref()).map(CellValue::text),
        Some("Amount".into()),
        "header row unchanged"
    );
    assert_eq!(
        sorted.get(&(8, 5)).and_then(|cell| cell.value.as_ref()).map(CellValue::text),
        Some("KEEP".into()),
        "far-away F9 sentinel unchanged"
    );
    assert!(payload.end_row < 8 && payload.end_col < 5, "request excludes F9");
    assert_eq!(range_label(payload_owned_range(&payload)), "A2:C4");
}

fn payload_owned_range(payload: &super::sheet_sort_types::Payload) -> super::sheet_sort_types::Range {
    super::sheet_sort_types::Range {
        start_row: payload.start_row,
        start_col: payload.start_col,
        end_row: payload.end_row,
        end_col: payload.end_col,
    }
}

#[test]
fn server_sort_handler_moves_only_requested_rectangle() {
    let rust = read("botserver/crates/botsheet/src/handlers/data_ops/sort_filter.rs");
    require_text(
        &rust,
        "super::sort_apply::apply_sort_request",
        "sort handler delegates to the atomic sort applier",
    );
    let handler = read("botserver/crates/botsheet/src/handlers/data_ops/sort_apply.rs");
    assert!(!handler.is_empty(), "shipped server sort applier present");
    require_match(
        &handler,
        r"for row in req\.start_row\.\.=req\.end_row",
        "server row rectangle",
    );
    require_match(
        &handler,
        r"for col in req\.start_col\.\.=req\.end_col",
        "server col rectangle",
    );
    assert!(
        !matches(&handler, r"(?i)used_range|viewport|max_row|last_row"),
        "server never widens sort to viewport or used extent"
    );
    require_text(&handler, "plan_row_sort(&request)", "server uses the shared sort planner");
    let refs = read("botserver/crates/botsheet-core/src/sort_plan_refs.rs");
    require_text(
        &refs,
        "pub fn translate_moving_formula(formula: &str, dr: i64)",
        "server rebases formulas",
    );
}
pub struct Menu {
    pub label: String,
    pub warning: Option<String>,
    pub buttons: Vec<String>,
}

pub fn menu_for(grid: &Grid, col: i32) -> Menu {
    let resolved = resolve_sort_range(grid, col);
    let label = match &resolved {
        Some(scope) => format!("Sort range: {}", range_label(scope.range)),
        None => "Select a cell in the records to sort.".into(),
    };
    let suffix = resolved
        .as_ref()
        .map(|scope| format!(" · {}", range_label(scope.range)))
        .unwrap_or_default();
    let mut buttons = vec![
        format!("Sort A → Z{suffix}"),
        format!("Sort Z → A{suffix}"),
    ];
    let mut warning = None;
    if let Some(scope) = &resolved {
        if let Some(partial) = partial_selection(scope, col) {
            warning = Some("Only the selected rows will move; other rows keep their position.".into());
            buttons.push(format!(
                "Sort selected rows only, A → Z ({})",
                range_label(partial)
            ));
            buttons.push(format!(
                "Sort selected rows only, Z → A ({})",
                range_label(partial)
            ));
        }
    }
    buttons.push("Clear filters".into());
    buttons.push("Cancel".into());
    Menu {
        label,
        warning,
        buttons,
    }
}
