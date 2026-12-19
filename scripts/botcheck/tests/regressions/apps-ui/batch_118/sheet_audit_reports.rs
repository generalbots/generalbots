use super::audit_graph_core::cell_id;
use super::audit_graph_model::{build_graph, normalize_snapshot};
use super::audit_reports_impl::{
    column_fit_hint, dependency_map, find_cycles, formula_as_text, inspect_errors,
};
use super::support::{require_text, suite};
use serde_json::{json, Map, Value};

fn make_book() -> Value {
    json!({
        "name": "audit-book",
        "calculation": {},
        "worksheets": [
            { "name": "Sheet1", "data": {} },
            { "name": "Sheet2", "data": {} }
        ]
    })
}

fn graph_of(book: &Value) -> super::audit_graph_core::Graph {
    build_graph(&normalize_snapshot(book, 0, None))
}

#[test]
fn find_cycles_reports_empty_acyclic_report() {
    let book = json!({
        "name": "audit-book", "calculation": {},
        "worksheets": [{ "name": "Sheet1", "data": {
            "0,0": { "value": 1, "formula": "" },
            "0,1": { "value": 2, "formula": "=A1+1" }
        } }, { "name": "Sheet2", "data": {} }]
    });
    let found = find_cycles(&graph_of(&book));
    assert!(found.cycles.is_empty(), "no cycles");
    assert!(!found.iterative, "non-iterative");
    assert!(!found.truncated, "not truncated");
}

#[test]
fn find_cycles_reports_exact_three_cell_membership() {
    let book = json!({
        "name": "audit-book", "calculation": {},
        "worksheets": [{ "name": "Sheet1", "data": {
            "0,0": { "value": "", "formula": "=B1+1" },
            "0,1": { "value": "", "formula": "=C1+1" },
            "0,2": { "value": "", "formula": "=A1+1" },
            "0,3": { "value": 9, "formula": "=A1+2" }
        } }, { "name": "Sheet2", "data": {} }]
    });
    let found = find_cycles(&graph_of(&book));
    assert_eq!(found.cycles.len(), 1, "one cycle");
    let cycle = match found.cycles.first() {
        Some(cycle) => cycle,
        None => {
            assert!(false, "missing cycle");
            return;
        }
    };
    assert_eq!(cycle.ids.len(), 3, "three members");
    for col in 0..3 {
        assert!(cycle.ids.contains(&cell_id(0, 0, col)), "A1/B1/C1 member");
    }
    assert!(
        !cycle.ids.contains(&cell_id(0, 0, 3)),
        "D1 depends on cycle but is not a member"
    );
    assert_eq!(cycle.refs.len(), 3, "human-readable refs reported");
}

#[test]
fn find_cycles_detects_self_reference_and_iterative_flag() {
    let book = json!({
        "name": "audit-book", "calculation": {},
        "worksheets": [{ "name": "Sheet1", "data": {
            "0,0": { "value": "", "formula": "=A1+1" }
        } }, { "name": "Sheet2", "data": {} }]
    });
    let found = find_cycles(&graph_of(&book));
    assert_eq!(found.cycles.len(), 1, "self-cycle found");
    assert_eq!(
        found.cycles.first().map(|c| c.ids.clone()),
        Some(vec![cell_id(0, 0, 0)])
    );

    let mut iterative_book = make_book();
    iterative_book["calculation"]["iterate"] = json!(true);
    assert!(
        find_cycles(&graph_of(&iterative_book)).iterative,
        "iterative setting reported"
    );
}

#[test]
fn inspect_errors_classifies_every_documented_error_type() {
    let codes = ["#DIV/0!", "#REF!", "#VALUE!", "#N/A", "#NUM!", "#NULL!", "#CYCLE!"];
    let mut data = Map::new();
    for (row, code) in codes.iter().enumerate() {
        data.insert(
            format!("{row},0"),
            json!({ "value": code, "formula": "=1" }),
        );
    }
    let book = json!({
        "name": "audit-book", "calculation": {},
        "worksheets": [
            { "name": "Sheet1", "data": Value::Object(data) },
            { "name": "Sheet2", "data": {} }
        ]
    });
    let errors = inspect_errors(&graph_of(&book), &json!({}));
    assert_eq!(errors.len(), codes.len(), "one row per cached error");
    for error in &errors {
        assert!(
            error.cause_key.starts_with("sheet-audit-cause-"),
            "{} has cause key",
            error.error_type
        );
        assert!(
            error.fix_key.starts_with("sheet-audit-fix-"),
            "{} has fix key",
            error.error_type
        );
        assert!(!error.cause_fallback.is_empty());
        assert!(!error.fix_fallback.is_empty());
        assert!(!error.ref_str.is_empty());
        assert!(!error.id.is_empty());
    }
    let div0 = errors.iter().find(|e| e.error_type == "#DIV/0!");
    assert_eq!(
        div0.map(|e| e.cause_key.as_str()),
        Some("sheet-audit-cause-div0")
    );
    let cycle = errors.iter().find(|e| e.error_type == "#CYCLE!");
    assert_eq!(
        cycle.map(|e| e.fix_key.as_str()),
        Some("sheet-audit-fix-cycle")
    );
}

#[test]
fn inspect_errors_dedups_formula_ref_and_consumes_eval_issues() {
    let ref_book = json!({
        "name": "audit-book", "calculation": {},
        "worksheets": [{ "name": "Sheet1", "data": {
            "0,0": { "value": "#REF!", "formula": "=#REF!+1" }
        } }, { "name": "Sheet2", "data": {} }]
    });
    let errors = inspect_errors(&graph_of(&ref_book), &json!({}));
    assert_eq!(errors.len(), 1, "cached value and formula produce one row");
    assert_eq!(errors.first().map(|e| e.error_type.as_str()), Some("#REF!"));

    let book = json!({
        "name": "audit-book", "calculation": {},
        "worksheets": [{ "name": "Sheet1", "data": {
            "0,0": { "value": 5, "formula": "=A2/0" },
            "1,0": { "value": "#WEIRD!", "formula": "=2" }
        } }, { "name": "Sheet2", "data": {} }]
    });
    let mut issues = Map::new();
    issues.insert(cell_id(0, 0, 0), json!("#DIV/0!"));
    let errors = inspect_errors(&graph_of(&book), &Value::Object(issues));
    assert_eq!(errors.len(), 2, "evaluator issue plus cached error");
    let div0 = errors.iter().find(|e| e.error_type == "#DIV/0!");
    assert_eq!(
        div0.map(|e| e.cause_key.as_str()),
        Some("sheet-audit-cause-div0")
    );
    let weird = errors.iter().find(|e| e.error_type == "#WEIRD!");
    assert_eq!(
        weird.map(|e| e.cause_key.as_str()),
        Some("sheet-audit-cause-other")
    );
}

#[test]
fn known_bug_cached_name_error_is_not_classified() {
    let book = json!({
        "name": "audit-book", "calculation": {},
        "worksheets": [{ "name": "Sheet1", "data": {
            "0,0": { "value": "#NAME?", "formula": "=1" }
        } }, { "name": "Sheet2", "data": {} }]
    });
    let errors = inspect_errors(&graph_of(&book), &json!({}));
    assert_eq!(errors.len(), 0, "characterize miss: trailing-! regex excludes #NAME?");
    let source = suite("sheet/js/modules-sheet-advanced/25a_audit_reports.js");
    require_text(&source, "value === \"#N/A\"", "only #N/A is special-cased");
}

#[test]
fn formula_as_text_returns_only_formulas_inside_requested_range() {
    let book = json!({
        "name": "audit-book", "calculation": {},
        "worksheets": [{ "name": "Sheet1", "data": {
            "0,0": { "value": 2, "formula": "=1+1" },
            "0,1": { "value": 8, "formula": "" },
            "1,0": { "value": 3, "formula": "=1+2" },
            "9,9": { "value": 4, "formula": "=2+2" }
        } }, { "name": "Sheet2", "data": {} }]
    });
    let snapshot = normalize_snapshot(&book, 0, None);
    let result = formula_as_text(
        &snapshot,
        0,
        &json!({ "startRow": 0, "endRow": 1, "startCol": 0, "endCol": 0 }),
    );
    assert_eq!(result.rows.len(), 2, "two formulas in A1:A2");
    assert!(!result.truncated, "not truncated");
    assert!(result.rows.iter().all(|row| !row.formula.is_empty()));
    assert!(result.rows.iter().any(|row| row.ref_str.contains("A2")));
    assert!(!result.rows.iter().any(|row| row.ref_str.contains("J10")));
}

#[test]
fn formula_as_text_handles_empty_range_and_missing_sheet() {
    let book = make_book();
    let snapshot = normalize_snapshot(&book, 0, None);
    let empty = formula_as_text(
        &snapshot,
        0,
        &json!({ "startRow": 5, "endRow": 5, "startCol": 0, "endCol": 0 }),
    );
    assert!(empty.rows.is_empty(), "empty range");
    let missing = formula_as_text(&snapshot, 99, &json!({}));
    assert!(missing.rows.is_empty(), "missing sheet");
}

#[test]
fn known_bug_formula_as_text_sorts_keys_lexicographically() {
    let book = json!({
        "name": "audit-book", "calculation": {},
        "worksheets": [{ "name": "Sheet1", "data": {
            "2,0": { "value": 2, "formula": "=1+1" },
            "10,0": { "value": 4, "formula": "=2+2" }
        } }, { "name": "Sheet2", "data": {} }]
    });
    let snapshot = normalize_snapshot(&book, 0, None);
    let result = formula_as_text(
        &snapshot,
        0,
        &json!({ "startRow": 0, "endRow": 20, "startCol": 0, "endCol": 0 }),
    );
    assert_eq!(result.rows.len(), 2, "both formulas returned");
    let first_is_a11 = result
        .rows
        .first()
        .map(|row| row.ref_str.contains("A11"))
        .unwrap_or(false);
    let second_is_a3 = result
        .rows
        .get(1)
        .map(|row| row.ref_str.contains("A3"))
        .unwrap_or(false);
    assert!(first_is_a11 && second_is_a3, "row 10 sorts before row 2");
}

#[test]
fn dependency_map_counts_edges_and_orders_formulas() {
    let book = json!({
        "name": "audit-book", "calculation": {},
        "worksheets": [{ "name": "Sheet1", "data": {
            "0,0": { "value": 1, "formula": "" },
            "0,1": { "value": 2, "formula": "=A1+1" },
            "0,2": { "value": 3, "formula": "=A1+A2" },
            "0,3": { "value": 4, "formula": "=A2" }
        } }, { "name": "Sheet2", "data": {} }]
    });
    let graph = graph_of(&book);
    let map = dependency_map(&graph, 0);
    assert_eq!(map.formulas, 3, "three formulas on sheet 0");
    assert_eq!(map.links, 4, "four precedent edges");
    assert_eq!(map.rows.len(), 3, "three rows");
    assert!(map.rows.iter().all(|row| row.precedents <= 4));
    let first_dep = map.rows.first().map(|row| row.dependents).unwrap_or(0);
    let second_dep = map.rows.get(1).map(|row| row.dependents).unwrap_or(0);
    assert!(first_dep >= second_dep, "sorted by dependents descending");
    assert!(dependency_map(&graph, 1).rows.is_empty(), "second sheet empty");
}

#[test]
fn column_fit_hint_is_bounded_and_grows_for_formula_view() {
    let book = json!({
        "name": "audit-book", "calculation": {},
        "worksheets": [{ "name": "Sheet1", "data": {
            "0,0": { "value": 12, "formula": "=1+1" },
            "1,2": { "value": "abc", "formula": "=SUM(A1:A9)" }
        } }, { "name": "Sheet2", "data": {} }]
    });
    let snapshot = normalize_snapshot(&book, 0, None);
    let values = column_fit_hint(&snapshot, 0, false);
    let formulas = column_fit_hint(&snapshot, 0, true);
    assert_eq!(values.len(), 2, "two occupied columns");
    assert_eq!(values.first().map(|hint| hint.col), Some(0));
    assert!(
        values
            .iter()
            .all(|hint| hint.width >= 64 && hint.width <= 260),
        "widths clamped"
    );
    let value_c_width = values.get(1).map(|hint| hint.width).unwrap_or(0);
    let formula_c_width = formulas.get(1).map(|hint| hint.width).unwrap_or(0);
    assert!(
        formula_c_width >= value_c_width,
        "formula view never narrower for formula cell"
    );
    assert_eq!(
        formulas.get(1).map(|hint| hint.letter.as_str()),
        Some("C")
    );
}
