//! Port of `botui/ui/suite/tests/webtest-docs-table/10_table.js` runtime tests (part 1).

use super::support::require_text;
use super::table_helpers::{
    cell, grid, header_table, merged_table, occ_at, plain_cell, ref_html, require_model, row,
    section, table,
};
use super::table_model::{cell_at, layout};
use super::table_ops::{
    active_table, cell_from_selection, focus_cell, make_range, selected_cells, selection_rect,
    TableEnv,
};

#[test]
fn table_runtime_modules_export_api() {
    let sources = format!(
        "{}\n{}",
        super::support::suite("docs/modules/33_tables_model.js"),
        super::support::suite("docs/modules/33b_tables_commit.js")
    );
    for name in [
        "activeTable", "cellAt", "cellFromSelection", "selectedCells", "selectionRect",
        "focusCell", "replaceTable", "buildModel", "layout", "modelToTable",
        "ownCells", "ownCell", "closestEl", "cellText", "resolveDesign", "setDesignState",
    ] {
        require_text(&sources, &format!("NS.{name} ="), "exported table API");
    }
}

#[test]
fn table_runtime_build_model_layout_and_cell_at() {
    let mut env = TableEnv::new(true);
    let t = header_table(&mut env.dom);
    env.attach(t);
    let model = require_model(&env, t);
    assert_eq!((model.rows, model.cols), (2, 2));
    assert_eq!(model.row_sections[0], "thead");
    assert_eq!(model.row_sections[1], "tbody");
    let occ = layout(&model);
    let first = match occ_at(&occ, 0, 0) {
        Some(value) => value,
        None => {
            assert!(false, "header cell occupied");
            return;
        }
    };
    assert_eq!(ref_html(&model, first), "H1");
    let bottom = match occ_at(&occ, 1, 1) {
        Some(value) => value,
        None => {
            assert!(false, "body cell occupied");
            return;
        }
    };
    assert_eq!(ref_html(&model, bottom), "B");
    assert!(first.start);
    let second = match occ_at(&occ, 0, 1) {
        Some(value) => value,
        None => {
            assert!(false, "second header cell occupied");
            return;
        }
    };
    assert_eq!(ref_html(&model, second), "H2");

    let mut env = TableEnv::new(true);
    let t = grid(&mut env.dom, 2, 3);
    env.attach(t);
    let expected = env.dom.own_cells(t);
    for r in 0..2 {
        for c in 0..3 {
            assert_eq!(cell_at(&env.dom, t, r as i64, c as i64), Some(expected[r * 3 + c]));
        }
    }
    let mut env = TableEnv::new(true);
    let t = grid(&mut env.dom, 2, 2);
    env.attach(t);
    assert_eq!(cell_at(&env.dom, usize::MAX, 0, 0), None);
    assert_eq!(cell_at(&env.dom, t, -1, 0), None);
    assert_eq!(cell_at(&env.dom, t, 0, -1), None);
    assert_eq!(cell_at(&env.dom, t, 2, 0), None);
    assert_eq!(cell_at(&env.dom, t, 0, 2), None);
}

#[test]
fn table_runtime_merged_cells_and_active_table_resolution() {
    let mut env = TableEnv::new(true);
    let (t, _) = merged_table(&mut env.dom);
    env.attach(t);
    let own = env.dom.own_cells(t);
    let head = own[0];
    let merged = own[1];
    let model = require_model(&env, t);
    assert_eq!((model.rows, model.cols), (3, 2));
    assert_eq!(model.placements.len(), 4);
    assert_eq!(cell_at(&env.dom, t, 0, 1), Some(head));
    assert_eq!(cell_at(&env.dom, t, 2, 0), Some(merged));
    assert_eq!(cell_at(&env.dom, t, 1, 1), Some(own[2]));
    assert_eq!(cell_at(&env.dom, t, 2, 1), Some(own[3]));

    let mut env = TableEnv::new(true);
    let (inner_cell, inner_anchor) = cell(&mut env.dom, "inner", "td", None, None, None, true);
    let inner_anchor = match inner_anchor {
        Some(value) => value,
        None => {
            assert!(false, "inner anchor");
            return;
        }
    };
    let inner_row = row(&mut env.dom, &[inner_cell], &[]);
    let inner_body = section(&mut env.dom, "tbody", &[inner_row], &[]);
    let inner = table(&mut env.dom, &[inner_body], &[]);
    let (host, _) = cell(&mut env.dom, "", "td", None, None, None, false);
    env.dom.append(host, inner);
    let outer_row = row(&mut env.dom, &[host], &[]);
    let outer_body = section(&mut env.dom, "tbody", &[outer_row], &[]);
    let outer = table(&mut env.dom, &[outer_body], &[]);
    env.attach(outer);
    env.selection.anchor_node = Some(inner_anchor);
    assert_eq!(active_table(&env), Some(inner));
    assert_eq!(env.dom.own_cells(outer), vec![host]);
    assert_eq!(env.dom.own_cells(inner), vec![inner_cell]);

    let mut env = TableEnv::new(true);
    let t = grid(&mut env.dom, 2, 2);
    env.attach(t);
    let cell0 = env.dom.own_cells(t)[0];
    let span = env.dom.create("span", &[]);
    env.dom.append(cell0, span);
    let text_node = env.dom.create_text("x");
    env.dom.append(span, text_node);
    env.selection.anchor_node = Some(text_node);
    assert_eq!(active_table(&env), Some(t));
    let found = match cell_from_selection(&env) {
        Some(value) => value,
        None => {
            assert!(false, "text node maps to cell");
            return;
        }
    };
    assert_eq!(found.cell, cell0);

    let mut env = TableEnv::new(true);
    let t = grid(&mut env.dom, 1, 1);
    env.attach(t);
    let div = env.dom.create("div", &[]);
    env.selection.anchor_node = Some(div);
    assert_eq!(active_table(&env), None);
    env.selection.anchor_node = Some(env.article);
    assert_eq!(active_table(&env), None);

    let mut env = TableEnv::new(true);
    let (t, anchor) = merged_table(&mut env.dom);
    env.attach(t);
    let head = env.dom.own_cells(t)[0];
    env.selection.anchor_node = Some(anchor);
    let found = match cell_from_selection(&env) {
        Some(value) => value,
        None => {
            assert!(false, "selection maps to placement origin");
            return;
        }
    };
    assert_eq!((found.table, found.cell, found.row, found.col), (t, head, 0, 0));
    assert_eq!(found.col_span, 2);
}

#[test]
fn table_runtime_selections_focus_and_rectangles() {
    let mut env = TableEnv::new(true);
    let t = grid(&mut env.dom, 2, 2);
    env.attach(t);
    let first = env.dom.own_cells(t)[0];
    let anchor = env.dom.create("span", &[]);
    env.dom.append(first, anchor);
    env.selection.set_ranges(vec![make_range(&[first])]);
    env.selection.anchor_node = Some(anchor);
    env.selection.focus_node = Some(first);
    let found = selected_cells(&env, t);
    assert_eq!(found, vec![first]);

    let mut env = TableEnv::new(true);
    let t = grid(&mut env.dom, 2, 2);
    env.attach(t);
    env.selection.set_ranges(Vec::new());
    env.selection.anchor_node = None;
    env.selection.focus_node = None;
    assert_eq!(selected_cells(&env, t).len(), 0);
    assert_eq!(selection_rect(&env, t), None);
    assert!(cell_from_selection(&env).is_none());

    let mut env = TableEnv::new(true);
    let t = grid(&mut env.dom, 3, 4);
    env.attach(t);
    let cells = env.dom.own_cells(t);
    env.selection.set_ranges(vec![make_range(&[cells[1], cells[11]])]);
    let rect = match selection_rect(&env, t) {
        Some(value) => value,
        None => {
            assert!(false, "disjoint rectangle");
            return;
        }
    };
    assert_eq!((rect.min_r, rect.min_c, rect.max_r, rect.max_c), (0, 1, 2, 3));

    let mut env = TableEnv::new(true);
    let h1 = cell(&mut env.dom, "H1", "th", Some("col"), None, None, false).0;
    let h2 = cell(&mut env.dom, "H2", "th", Some("col"), None, None, false).0;
    let h3 = cell(&mut env.dom, "H3", "th", Some("col"), None, None, false).0;
    let head_row = row(&mut env.dom, &[h1, h2, h3], &[]);
    let head = section(&mut env.dom, "thead", &[head_row], &[]);
    let m = cell(&mut env.dom, "M", "td", None, None, Some(3), false).0;
    let a = plain_cell(&mut env.dom, "A");
    let b = plain_cell(&mut env.dom, "B");
    let c = plain_cell(&mut env.dom, "C");
    let merged_row = row(&mut env.dom, &[m], &[]);
    let body_row = row(&mut env.dom, &[a, b, c], &[]);
    let body = section(&mut env.dom, "tbody", &[merged_row, body_row], &[]);
    let t = table(&mut env.dom, &[head, body], &[]);
    env.attach(t);
    let cells = env.dom.own_cells(t);
    env.selection.set_ranges(vec![make_range(&[cells[0], cells[3]])]);
    let rect = match selection_rect(&env, t) {
        Some(value) => value,
        None => {
            assert!(false, "merged rectangle");
            return;
        }
    };
    assert_eq!(rect.max_c, 2);
    assert_eq!((rect.min_r, rect.max_r), (0, 1));

    let mut env = TableEnv::new(true);
    let t = grid(&mut env.dom, 2, 2);
    env.attach(t);
    let before = make_range(&[env.dom.own_cells(t)[0]]);
    env.selection.set_ranges(vec![before]);
    focus_cell(&mut env, t, 1, 1);
    assert_eq!(env.selection.range_count(), 1);
    let expected = match cell_at(&env.dom, t, 1, 1) {
        Some(value) => value,
        None => {
            assert!(false, "focus target exists");
            return;
        }
    };
    if let Some(range) = env.selection.range_at(0) {
        assert_eq!(range.contents, Some(expected));
        assert!(range.collapsed);
    }

    let mut env = TableEnv::new(true);
    let t = grid(&mut env.dom, 1, 1);
    env.attach(t);
    let original = make_range(&[env.dom.own_cells(t)[0]]);
    env.selection.set_ranges(vec![original.clone()]);
    focus_cell(&mut env, t, 5, 5);
    assert_eq!(env.selection.range_count(), 1);
    if let Some(range) = env.selection.range_at(0) {
        assert_eq!(range.contents, None);
        assert_eq!(range.intersects, original.intersects);
        assert!(!range.collapsed);
    }
}

