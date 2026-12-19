//! Port of `botui/ui/suite/tests/webtest-docs-table/10_table.js` runtime tests (part 2).

use super::table_dom::parse_table_html;
use super::table_helpers::{cell, grid, plain_cell, require_model, row, section, table};
use super::table_model::{cell_at, model_to_table};
use super::table_ops::{cell_text, replace_table, resolve_design, set_design_state, TableEnv};

#[test]
fn table_runtime_model_to_table_and_replace_paths() {
    let mut env = TableEnv::new(true);
    let h = cell(&mut env.dom, "H", "th", Some("col"), None, Some(2), false).0;
    let head_row = row(&mut env.dom, &[h], &[]);
    let head = section(&mut env.dom, "thead", &[head_row], &[("data-docs-thead", "1")]);
    let a = plain_cell(&mut env.dom, "A");
    let b = plain_cell(&mut env.dom, "B");
    let body_row = row(&mut env.dom, &[a, b], &[]);
    let body = section(&mut env.dom, "tbody", &[body_row], &[]);
    let t = table(
        &mut env.dom,
        &[head, body],
        &[("data-docs-tbl-repeat", "1"), ("class", "docs-tbl-style-banded")],
    );
    env.attach(t);
    let model = require_model(&env, t);
    let fresh = model_to_table(&mut env.dom, &model);
    assert_eq!(env.dom.attr(fresh, "data-docs-tbl-repeat"), "1");
    let first_section = env.dom.nodes[fresh].children[0];
    assert_eq!(env.dom.nodes[first_section].tag, "thead");
    assert_eq!(env.dom.attr(first_section, "data-docs-thead"), "1");
    let first_row = env.dom.nodes[first_section].children[0];
    let head_cell = env.dom.nodes[first_row].children[0];
    assert_eq!(env.dom.nodes[head_cell].tag, "th");
    assert_eq!(env.dom.attr(head_cell, "scope"), "col");
    assert_eq!(env.dom.attr(head_cell, "colspan"), "2");

    let mut env = TableEnv::new(false);
    let t = grid(&mut env.dom, 2, 2);
    env.dom.set_attr(t, "data-docs-tables-id", "tbl-2482");
    env.attach(t);
    let model = require_model(&env, t);
    let fresh = model_to_table(&mut env.dom, &model);
    let result = match replace_table(&mut env, t, fresh, None) {
        Some(value) => value,
        None => {
            assert!(false, "fallback replace returns replacement");
            return;
        }
    };
    assert_eq!(env.events.writes.len(), 1);
    assert_eq!(env.events.formats.len(), 0);
    assert_eq!(env.dom.nodes[env.article].children.len(), 1);
    assert_eq!(env.dom.nodes[env.article].children[0], result);
    assert_ne!(result, t);
    assert_eq!(env.dom.attr(result, "data-docs-tables-id"), "tbl-2482");
    assert_eq!(env.events.saves, 1);
    assert_eq!(env.events.refreshes.len(), 1);
    assert_eq!(env.events.refreshes[0], result);

    let mut env = TableEnv::new(false);
    let h = cell(&mut env.dom, "H", "th", Some("col"), None, None, false).0;
    let head_row = row(&mut env.dom, &[h], &[]);
    let head = section(&mut env.dom, "thead", &[head_row], &[("data-docs-thead", "1")]);
    let a = plain_cell(&mut env.dom, "A");
    let body_row = row(&mut env.dom, &[a], &[]);
    let body = section(&mut env.dom, "tbody", &[body_row], &[]);
    let t = table(&mut env.dom, &[head, body], &[("data-docs-tbl-repeat", "1")]);
    env.dom.set_attr(t, "data-docs-tables-id", "tbl-repeat");
    env.attach(t);
    let model = require_model(&env, t);
    let fresh = model_to_table(&mut env.dom, &model);
    let result = match replace_table(&mut env, t, fresh, None) {
        Some(value) => value,
        None => {
            assert!(false, "header replace succeeds");
            return;
        }
    };
    let html = env.dom.serialize(result);
    assert!(html.contains("data-docs-tbl-repeat=\"1\""));
    assert!(html.contains("<thead") && html.contains("scope=\"col\""));
    let reparsed = match parse_table_html(&mut env.dom, &html) {
        Some(value) => value,
        None => {
            assert!(false, "committed markup reparses");
            return;
        }
    };
    let reparsed_model = require_model(&env, reparsed);
    let thead_attrs = match reparsed_model.section_attrs.get("thead") {
        Some(value) => value.clone(),
        None => Vec::new(),
    };
    assert!(thead_attrs.iter().any(|pair| pair.0 == "data-docs-thead" && pair.1 == "1"));
    assert_eq!(reparsed_model.row_sections[0], "thead");

    let mut env = TableEnv::new(false);
    let t = grid(&mut env.dom, 2, 2);
    env.dom.set_attr(t, "data-docs-tables-id", "tbl-focus");
    env.attach(t);
    let model = require_model(&env, t);
    let fresh = model_to_table(&mut env.dom, &model);
    let result = match replace_table(&mut env, t, fresh, Some((1, 1))) {
        Some(value) => value,
        None => {
            assert!(false, "focus replace succeeds");
            return;
        }
    };
    assert_eq!(env.selection.range_count(), 1);
    let focused = cell_at(&env.dom, result, 1, 1);
    if let Some(range) = env.selection.range_at(0) {
        assert_eq!(range.contents, focused);
    }

    let mut env = TableEnv::new(false);
    let t = grid(&mut env.dom, 1, 1);
    let model = require_model(&env, t);
    let fresh = model_to_table(&mut env.dom, &model);
    assert!(replace_table(&mut env, t, fresh, None).is_none());
    assert_eq!(env.events.writes.len(), 0);
    assert_eq!(env.events.saves, 0);

    let mut env = TableEnv::new(true);
    let t = grid(&mut env.dom, 2, 2);
    env.dom.set_attr(t, "data-docs-tables-id", "tbl-exec");
    env.attach(t);
    let model = require_model(&env, t);
    let fresh = model_to_table(&mut env.dom, &model);
    let result = match replace_table(&mut env, t, fresh, None) {
        Some(value) => value,
        None => {
            assert!(false, "execCommand replace succeeds");
            return;
        }
    };
    assert_eq!(env.events.formats.len(), 1);
    assert_eq!(env.events.formats[0].0, "insertHTML");
    assert_eq!(env.events.writes.len(), 0);
    assert_eq!(env.dom.nodes[env.article].children, vec![result]);
    assert_eq!(env.events.saves, 1);

    let mut env = TableEnv::new(true);
    let c = plain_cell(&mut env.dom, "a\u{a0}b");
    assert_eq!(cell_text(&env.dom, c), "a b");

    let mut env = TableEnv::new(true);
    let node = env.dom.create("table", &[("class", "docs-table")]);
    let base = resolve_design(&env.dom, node);
    assert_eq!(base.style, "grid");
    assert!(base.borders);
    let plain = set_design_state(&mut env.dom, node, Some("plain"), None, None);
    assert_eq!(plain.style, "plain");
    assert!(!plain.borders && !plain.banded);
    assert!(env.dom.attr(node, "class").contains("docs-tbl-style-plain"));
    assert!(env.dom.attr(node, "class").contains("docs-tbl-noborders"));
    assert_eq!(env.dom.attr(node, "data-docs-tbl-borders"), "0");
    assert_eq!(env.dom.attr(node, "data-docs-tbl-banded"), "0");
    let banded = set_design_state(&mut env.dom, node, Some("banded"), None, None);
    assert_eq!(banded.style, "banded");
    assert!(banded.banded && banded.borders);
    assert!(env.dom.attr(node, "class").contains("docs-tbl-banded"));
    assert_eq!(env.dom.attr(node, "data-docs-tbl-banded"), "1");
    let accent = env.dom.create("table", &[("class", "docs-table docs-tbl-style-accent")]);
    let accent_design = resolve_design(&env.dom, accent);
    assert_eq!(accent_design.style, "accent");
    assert!(accent_design.borders);
    let old_banded = env.dom.create("table", &[("class", "docs-table docs-tbl-style-banded")]);
    assert!(resolve_design(&env.dom, old_banded).banded);
}
