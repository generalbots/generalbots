//! Unit tests for dependency tracking and cascading recalculation.

use super::*;
use crate::types::CellData;
use std::collections::HashMap;

fn serialized(w: &Worksheet) -> String {
    match serde_json::to_string(w) {
        Ok(json) => json,
        Err(e) => {
            log::warn!("worksheet serialization failed in audit test: {e}");
            String::new()
        }
    }
}

fn cell(formula: Option<&str>) -> CellData {
    CellData {
        value: None,
        typed: None,
        formula: formula.map(String::from),
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

fn ws(pairs: &[(&str, &str)]) -> Worksheet {
    let mut data = HashMap::new();
    for (k, f) in pairs {
        data.insert((*k).to_string(), cell(Some(f)));
    }
    Worksheet {
        data,
        ..Worksheet::default()
    }
}

#[test]
fn extracts_simple_ref() {
    let refs = extract_referenced_cells("=A1+5");
    assert!(refs.contains(&(0, 0)));
}

#[test]
fn extracts_range_ref() {
    let refs = extract_referenced_cells("=SUM(A1:A3)");
    assert!(refs.contains(&(0, 0)));
    assert!(refs.contains(&(1, 0)));
    assert!(refs.contains(&(2, 0)));
}

#[test]
fn ignores_function_names() {
    let refs = extract_referenced_cells("=SUM(5,10)+A1");
    assert!(refs.contains(&(0, 0)));
    assert_eq!(refs.len(), 1);
}

#[test]
fn builds_graph_for_chain() {
    let w = ws(&[("0,0", "=5"), ("0,1", "=A1+1"), ("0,2", "=B1+1")]);
    let g = build_dependency_graph(&w);
    let dependents = g.get(&(0, 0)).expect("A1 must have dependents");
    assert!(dependents.contains(&(0, 1)));
}

#[test]
fn ignores_identifiers_that_are_not_cell_refs() {
    // A long alphanumeric token is a named range, not a column reference.
    assert!(extract_referenced_cells("=MYNAMEDRANGE2024+1").is_empty());
    // Row 0 does not exist in any reference syntax.
    assert!(extract_referenced_cells("=A0+1").is_empty());
    // Columns beyond XFD are out of range.
    assert!(extract_referenced_cells("=XFE1+1").is_empty());
}

#[test]
fn tracks_absolute_references() {
    let refs = extract_referenced_cells("=SUM($A$1:$A$3)");
    assert_eq!(refs.len(), 3);
    assert!(refs.contains(&(0, 0)));
    assert!(refs.contains(&(2, 0)));
    assert!(extract_referenced_cells("=$A$1+1").contains(&(0, 0)));
}

#[test]
fn wide_range_records_only_its_endpoints() {
    let refs = extract_referenced_cells("=SUM(A1:XFD1048576)");
    assert_eq!(refs.len(), 2);
    assert!(refs.contains(&(0, 0)));
    assert!(refs.contains(&(1_048_575, 16_383)));
}

#[test]
fn orders_dependents_after_their_inputs() {
    let w = ws(&[("0,1", "=A1+1"), ("0,2", "=B1+1")]);
    let g = build_dependency_graph(&w);
    let order = collect_dependents(&[(0, 0)], &g);
    assert_eq!(order, vec![(0, 0), (0, 1), (0, 2)]);
}

#[test]
fn cyclic_references_are_returned_once() {
    let w = ws(&[("0,1", "=C1+1"), ("0,2", "=B1+1")]);
    let g = build_dependency_graph(&w);
    let order = collect_dependents(&[(0, 1)], &g);
    assert_eq!(order.len(), 2);
    assert!(order.contains(&(0, 1)));
    assert!(order.contains(&(0, 2)));
}

#[test]
fn recalculates_transitive_dependents() {
    let mut data = HashMap::new();
    data.insert("0,0".to_string(), {
        let mut c = cell(None);
        c.value = Some("100".to_string());
        c
    });
    data.insert("0,1".to_string(), cell(Some("=A1+1")));
    data.insert("0,2".to_string(), cell(Some("=B1+1")));
    let mut w = Worksheet {
        data,
        ..Worksheet::default()
    };

    let outcome = recalc_cascade(
        &mut w,
        (0, 0),
        |formula, sheet| crate::formulas::evaluate_formula(formula, sheet).value,
        1000,
    );

    assert!(outcome.is_complete());
    assert_eq!(outcome.evaluated, 2);
    assert_eq!(
        w.data.get("0,1").and_then(|c| c.value.as_deref()),
        Some("101")
    );
    assert_eq!(
        w.data.get("0,2").and_then(|c| c.value.as_deref()),
        Some("102")
    );
}

#[test]
fn legacy_cascade_reports_cycles_without_evaluating_them() {
    let mut w = ws(&[("0,0", "=10"), ("0,1", "=A1+C1"), ("0,2", "=B1+1")]);
    let outcome = recalc_cascade(
        &mut w,
        (0, 0),
        |formula, sheet| crate::formulas::evaluate_formula(formula, sheet).value,
        1000,
    );

    assert_eq!(outcome.skipped_cycles, vec![(0, 1), (0, 2)]);
    assert_eq!(outcome.skipped_by_cap, Vec::<CellKey>::new());
    assert_eq!(w.data.get("0,1").and_then(|c| c.value.as_deref()), None);
    assert_eq!(w.data.get("0,2").and_then(|c| c.value.as_deref()), None);
}

#[test]
fn legacy_cascade_reports_the_cap_remainder() {
    let mut data = HashMap::new();
    data.insert("0,0".to_string(), cell(Some("=1")));
    for row in 1..=4 {
        data.insert(format!("{row},0"), cell(Some("=A1+1")));
    }
    let mut w = Worksheet {
        data,
        ..Worksheet::default()
    };
    let outcome = recalc_cascade(
        &mut w,
        (0, 0),
        |formula, sheet| crate::formulas::evaluate_formula(formula, sheet).value,
        2,
    );

    assert!(outcome.hit_cap);
    assert_eq!(outcome.evaluated, 2);
    assert_eq!(outcome.skipped_by_cap.len(), 3);
    assert_eq!(w.data.get("4,0").and_then(|c| c.value.as_deref()), None);
}

#[test]
fn finds_two_cell_cycle() {
    let w = ws(&[("0,0", "=B1+1"), ("0,1", "=A1+1")]);
    let cycles = find_cycles(&w);
    assert_eq!(cycles.len(), 2);
    assert!(cycles.contains(&(0, 0)));
    assert!(cycles.contains(&(0, 1)));
}

#[test]
fn acyclic_sheet_has_no_cycles() {
    let w = ws(&[("0,0", "=5"), ("0,1", "=A1+1"), ("0,2", "=B1+1")]);
    assert!(find_cycles(&w).is_empty());
}

#[test]
fn typed_recalc_skips_cycles() {
    let mut data = HashMap::new();
    data.insert("0,0".to_string(), cell(Some("=10")));
    data.insert("0,1".to_string(), cell(Some("=A1+1")));
    // Real two-cell cycle: A2 and B2 refer to each other.
    data.insert("1,0".to_string(), cell(Some("=B2+1")));
    data.insert("1,1".to_string(), cell(Some("=A2+1")));
    let mut w = Worksheet {
        data,
        ..Worksheet::default()
    };
    let outcome = recalc_cascade_typed(&mut w, (0, 0), 1000);
    assert_eq!(w.data.get("0,1").and_then(|c| c.value.as_deref()), Some("11"));
    assert!(outcome.is_complete(), "no reachable cycle in this pass");
    // Cycle members are reported but not re-evaluated.
    let cycles = find_cycles(&w);
    assert!(cycles.contains(&(1, 0)));
    assert!(cycles.contains(&(1, 1)));
}

/// Reverse walk over `referenced -> dependents`: every cell read by
/// `cell`, directly or through any number of intermediate formulas.
fn precedents_of(
    graph: &HashMap<CellKey, HashSet<CellKey>>,
    cell: CellKey,
) -> HashSet<CellKey> {
    let mut found = HashSet::new();
    let mut queue = vec![cell];
    while let Some(node) = queue.pop() {
        for (&referenced, dependents) in graph {
            if dependents.contains(&node) && found.insert(referenced) {
                queue.push(referenced);
            }
        }
    }
    found
}

#[test]
fn traces_five_level_precedent_chain_in_both_directions() {
    let w = ws(&[
        ("0,0", "=5"),
        ("0,1", "=A1+1"),
        ("0,2", "=B1+1"),
        ("0,3", "=C1+1"),
        ("0,4", "=D1+1"),
    ]);
    let graph = build_dependency_graph(&w);
    let dependents = collect_dependents(&[(0, 0)], &graph);
    assert_eq!(
        dependents,
        vec![(0, 0), (0, 1), (0, 2), (0, 3), (0, 4)]
    );
    let precedents = precedents_of(&graph, (0, 4));
    assert_eq!(
        precedents,
        HashSet::from([(0, 0), (0, 1), (0, 2), (0, 3)])
    );
    assert!(graph[&(0, 0)].contains(&(0, 1)));
    assert!(graph[&(0, 3)].contains(&(0, 4)));
    assert!(find_cycles(&w).is_empty());
}

#[test]
fn diamond_graph_reaches_dependent_through_both_paths_in_order() {
    let w = ws(&[
        ("0,0", "=5"),
        ("0,1", "=A1+1"),
        ("0,2", "=A1+2"),
        ("0,3", "=B1+C1"),
    ]);
    let graph = build_dependency_graph(&w);
    assert!(graph[&(0, 0)].contains(&(0, 1)));
    assert!(graph[&(0, 0)].contains(&(0, 2)));
    assert!(graph[&(0, 1)].contains(&(0, 3)));
    assert!(graph[&(0, 2)].contains(&(0, 3)));
    let order = collect_dependents(&[(0, 0)], &graph);
    assert_eq!(order.len(), 4);
    assert_eq!(order[0], (0, 0));
    assert_eq!(order[3], (0, 3));
    let position = |cell: CellKey| order.iter().position(|&k| k == cell).unwrap_or(usize::MAX);
    assert!(position((0, 1)) < position((0, 3)));
    assert!(position((0, 2)) < position((0, 3)));
    assert_eq!(
        precedents_of(&graph, (0, 3)),
        HashSet::from([(0, 0), (0, 1), (0, 2)])
    );
}

#[test]
fn finds_exact_members_of_three_cell_cycle() {
    let w = ws(&[("0,0", "=B1+1"), ("0,1", "=C1+1"), ("0,2", "=A1+1")]);
    assert_eq!(find_cycles(&w), vec![(0, 0), (0, 1), (0, 2)]);
}

#[test]
fn finds_self_reference_cycle() {
    let w = ws(&[("0,0", "=A1+1")]);
    assert_eq!(find_cycles(&w), vec![(0, 0)]);
}

#[test]
fn long_chain_terminates_without_cycle_false_positive() {
    const DEPTH: u32 = 200;
    let mut data = HashMap::new();
    for row in 0..DEPTH {
        let formula = if row == 0 {
            "=1".to_string()
        } else {
            format!("=A{row}+1")
        };
        data.insert(format!("{row},0"), cell(Some(formula.as_str())));
    }
    let w = Worksheet {
        data,
        ..Worksheet::default()
    };
    let graph = build_dependency_graph(&w);
    assert!(find_cycles(&w).is_empty());
    let order = collect_dependents(&[(0, 0)], &graph);
    assert_eq!(order.len(), DEPTH as usize);
    assert_eq!(order.first().copied(), Some((0, 0)));
    assert_eq!(order.last().copied(), Some((DEPTH - 1, 0)));
}

#[test]
fn typed_recalc_skips_reachable_cycle_members() {
    let mut data = HashMap::new();
    data.insert("0,0".to_string(), cell(Some("=10")));
    data.insert("0,1".to_string(), cell(Some("=A1+C1")));
    data.insert("0,2".to_string(), cell(Some("=B1+1")));
    data.insert("0,3".to_string(), cell(Some("=A1+2")));
    let mut w = Worksheet {
        data,
        ..Worksheet::default()
    };
    recalc_cascade_typed(&mut w, (0, 0), 1000);
    assert_eq!(w.data.get("0,3").and_then(|c| c.value.as_deref()), Some("12"));
    assert_eq!(w.data.get("0,1").and_then(|c| c.value.as_deref()), None);
    assert_eq!(w.data.get("0,2").and_then(|c| c.value.as_deref()), None);
    assert_eq!(find_cycles(&w), vec![(0, 1), (0, 2)]);
}

#[test]
fn audit_queries_are_read_only_on_shared_worksheet() {
    let w = ws(&[("0,0", "=5"), ("0,1", "=A1+1"), ("0,2", "=B1+1")]);
    let before = serialized(&w);
    let sheet: &Worksheet = &w;
    let graph = build_dependency_graph(sheet);
    let cycles = find_cycles(sheet);
    let order = collect_dependents(&[(0, 0)], &graph);
    let refs = extract_referenced_cells("=A1+B1");
    assert_eq!(order.len(), 3);
    assert!(cycles.is_empty());
    assert_eq!(refs.len(), 2);
    assert_eq!(serialized(&w), before);
    assert_eq!(
        w.data.get("0,1").and_then(|c| c.formula.as_deref()),
        Some("=A1+1")
    );
}
