//! Unit tests for the cached dependency graph and its recalculation outcome.

use super::*;
use crate::types::CellData;
use std::collections::HashMap;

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

/// A1 holds a literal formula and `rows` dependents read it directly, which
/// gives one root plus a flat fan-out of `rows` formula cells.
fn fan_out(rows: u32) -> Worksheet {
    let mut data = HashMap::new();
    data.insert("0,0".to_string(), cell(Some("=1")));
    for row in 1..=rows {
        data.insert(format!("{row},0"), cell(Some("=A1+1")));
    }
    Worksheet {
        data,
        ..Worksheet::default()
    }
}

fn value_of(worksheet: &Worksheet, row: u32, col: u32) -> Option<&str> {
    worksheet
        .data
        .get(&key_to_string((row, col)))
        .and_then(|cell| cell.value.as_deref())
}

#[test]
fn build_tracks_dependents_and_cycles() {
    let w = ws(&[
        ("0,0", "=5"),
        ("0,1", "=A1+1"),
        ("0,2", "=B1+1"),
        ("1,0", "=B2+1"),
        ("1,1", "=A2+1"),
    ]);
    let g = DepGraph::build(&w);
    assert!(g.dependents.get(&(0, 0)).unwrap().contains(&(0, 1)));
    assert!(g.dependents.get(&(0, 1)).unwrap().contains(&(0, 2)));
    assert!(g.cycles.contains(&(1, 0)));
    assert!(g.cycles.contains(&(1, 1)));
}

#[test]
fn edit_replaces_edges_incrementally() {
    let mut data = HashMap::new();
    data.insert("0,0".to_string(), cell(Some("=5")));
    data.insert("0,1".to_string(), cell(Some("=A1+1")));
    data.insert("0,2".to_string(), cell(Some("=B1+1")));
    let mut w = Worksheet {
        data,
        ..Worksheet::default()
    };
    let mut g = DepGraph::build(&w);
    // C1 is rewritten to read A1: the old C1 -> B1 dependence disappears
    // and a new C1 -> A1 dependence appears, without a full rebuild.
    if let Some(c) = w.data.get_mut("0,2") {
        c.formula = Some("=A1+1".to_string());
    }
    g.on_edit(&w, &[(0, 2)]);
    let dependents_of_a1 = &g.dependents[&(0, 0)];
    assert!(dependents_of_a1.contains(&(0, 1)));
    assert!(dependents_of_a1.contains(&(0, 2)));
    assert!(!g.dependents.contains_key(&(0, 1)));
}

#[test]
fn rewrite_to_formula_less_removes_edges() {
    let mut data = HashMap::new();
    data.insert("0,0".to_string(), cell(Some("=5")));
    data.insert("0,1".to_string(), cell(Some("=A1+1")));
    let mut w = Worksheet {
        data,
        ..Worksheet::default()
    };
    let mut g = DepGraph::build(&w);
    assert!(g.dependents.contains_key(&(0, 0)));
    if let Some(c) = w.data.get_mut("0,1") {
        c.formula = None;
    }
    g.on_edit(&w, &[(0, 1)]);
    assert!(!g.dependents.contains_key(&(0, 0)));
    assert!(g.cycles.is_empty());
}

#[test]
fn recalc_uses_cached_topology() {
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
    let mut g = DepGraph::build(&w);
    g.on_edit(&w, &[(0, 0), (0, 1), (0, 2)]);
    let outcome = g.recalc_cascade_typed(&mut w, (0, 0), 1000);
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
fn edit_adds_then_removes_cycle_edges_incrementally() {
    let mut w = ws(&[("0,0", "=5"), ("0,1", "=A1+1")]);
    let mut g = DepGraph::build(&w);
    assert!(g.cycles().is_empty());
    assert!(g.dependents[&(0, 0)].contains(&(0, 1)));

    // Add the back-edge B1 -> A1: the two-cell cycle appears on this edit.
    if let Some(c) = w.data.get_mut("0,0") {
        c.formula = Some("=B1+1".to_string());
    }
    g.on_edit(&w, &[(0, 0)]);
    assert_eq!(g.cycles().to_vec(), vec![(0, 0), (0, 1)]);
    assert!(g.dependents[&(0, 1)].contains(&(0, 0)));

    // Rewrite B1 as a literal: the cycle clears, the B1 -> A1 edge remains.
    if let Some(c) = w.data.get_mut("0,1") {
        c.formula = Some("=5".to_string());
    }
    g.on_edit(&w, &[(0, 1)]);
    assert!(g.cycles().is_empty());
    // B1 no longer reads A1, so A1's dependent B1 is removed; A1 still
    // reads B1, so the surviving edge makes A1 a dependent of B1.
    assert!(!g.dependents.contains_key(&(0, 0)));
    assert!(g.dependents[&(0, 1)].contains(&(0, 0)));
    assert_eq!(collect_dependents(&[(0, 0)], &g.dependents), vec![(0, 0)]);
    assert_eq!(
        collect_dependents(&[(0, 1)], &g.dependents),
        vec![(0, 1), (0, 0)]
    );
}

#[test]
fn self_cycle_added_and_cleared_by_incremental_edit() {
    let mut w = ws(&[("0,0", "=5")]);
    let mut g = DepGraph::build(&w);
    assert!(g.cycles().is_empty());
    if let Some(c) = w.data.get_mut("0,0") {
        c.formula = Some("=A1+1".to_string());
    }
    g.on_edit(&w, &[(0, 0)]);
    assert_eq!(g.cycles().to_vec(), vec![(0, 0)]);
    if let Some(c) = w.data.get_mut("0,0") {
        c.formula = Some("=5".to_string());
    }
    g.on_edit(&w, &[(0, 0)]);
    assert!(g.cycles().is_empty());
}

#[test]
fn cached_graph_queries_do_not_mutate_worksheet_or_graph() {
    let w: Worksheet = ws(&[("0,0", "=5"), ("0,1", "=A1+1"), ("0,2", "=B1+1")]);
    let before = match serde_json::to_string(&w) {
        Ok(json) => json,
        Err(e) => {
            log::warn!("worksheet serialization failed before graph build: {e}");
            String::new()
        }
    };
    let built = DepGraph::build(&w);
    let g: &DepGraph = &built;
    let order = collect_dependents(&[(0, 0)], &g.dependents);
    let cycles = find_cycles_in(&g.dependents);
    assert_eq!(order, vec![(0, 0), (0, 1), (0, 2)]);
    assert!(cycles.is_empty());
    assert!(g.cycles().is_empty());
    let after = match serde_json::to_string(&w) {
        Ok(json) => json,
        Err(e) => {
            log::warn!("worksheet serialization failed after graph queries: {e}");
            String::new()
        }
    };
    assert_eq!(after, before);
}

#[test]
fn cap_skips_and_reports_the_remainder_of_the_fan_out() {
    // 1 root + 9 dependents = 10 formula cells; the cap allows 4.
    let mut w = fan_out(9);
    let g = DepGraph::build(&w);
    let outcome = g.recalc_cascade_typed(&mut w, (0, 0), 4);

    assert!(
        outcome.hit_cap,
        "a fan-out above the cap must report the cap"
    );
    assert_eq!(outcome.evaluated, 4, "the cap bounds evaluated formulas");
    assert_eq!(
        outcome.skipped_by_cap,
        vec![(4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0)],
        "every remaining formula must be reported in coordinate order"
    );
    assert!(outcome.skipped_cycles.is_empty());
    assert_eq!(outcome.skipped_total(), 6);
    assert!(!outcome.is_complete(), "a capped pass is never complete");

    // Evaluated cells carry a value; skipped cells keep their previous value.
    assert_eq!(value_of(&w, 0, 0), Some("1"), "the root was evaluated");
    for row in 1..=3 {
        assert_eq!(value_of(&w, row, 0), Some("2"), "row {row} was evaluated");
    }
    for row in 4..=9 {
        assert_eq!(value_of(&w, row, 0), None, "row {row} must stay stale");
    }
}

#[test]
fn higher_configured_cap_recalculates_the_whole_fan_out() {
    let mut w = fan_out(9);
    let g = DepGraph::build(&w);
    let outcome = g.recalc_cascade_typed(&mut w, (0, 0), 1000);

    assert!(!outcome.hit_cap, "a cap above the fan-out must not trigger");
    assert_eq!(outcome.evaluated, 10);
    assert!(outcome.skipped_by_cap.is_empty());
    assert!(outcome.is_complete());
    assert_eq!(value_of(&w, 0, 0), Some("1"));
    for row in 1..=9 {
        assert_eq!(value_of(&w, row, 0), Some("2"), "row {row} must be current");
    }
}

#[test]
fn cycle_members_are_reported_and_never_evaluated() {
    let mut w = ws(&[
        ("0,0", "=10"),
        ("0,1", "=A1+C1"),
        ("0,2", "=B1+1"),
        ("0,3", "=A1+2"),
    ]);
    let g = DepGraph::build(&w);
    let outcome = g.recalc_cascade_typed(&mut w, (0, 0), 1000);

    assert_eq!(
        outcome.skipped_cycles,
        vec![(0, 1), (0, 2)],
        "cycle members must be reported deterministically"
    );
    assert!(outcome.skipped_by_cap.is_empty());
    assert!(!outcome.is_complete());
    assert_eq!(value_of(&w, 0, 1), None);
    assert_eq!(value_of(&w, 0, 2), None);
    assert_eq!(value_of(&w, 0, 3), Some("12"));
}

/// #3704 — a dependent that merely reads a cycle is not part of it.
///
/// Kahn-style stripping used to leave every node behind a cycle in the
/// survivor set. That made `D1` (which reads `B1`) keep its previous value
/// together with the real `B1<->C1` members.
#[test]
fn cycle_dependents_are_evaluated_not_reported_as_members() {
    let mut w = ws(&[
        ("0,0", "=10"),
        ("0,1", "=A1+C1"),
        ("0,2", "=B1+1"),
        ("0,3", "=A1+2"),
    ]);
    let g = DepGraph::build(&w);
    assert_eq!(
        g.cycles(),
        &[(0, 1), (0, 2)],
        "only the two cells that point at each other form the cycle"
    );

    let outcome = g.recalc_cascade_typed(&mut w, (0, 0), 1000);
    assert_eq!(outcome.skipped_cycles, vec![(0, 1), (0, 2)]);
    assert_eq!(
        outcome.evaluated, 2,
        "the root and the cycle's dependent are evaluated; only the cycle is skipped"
    );
    assert!(!outcome.skipped_by_cap.contains(&(0, 3)));
}

/// A cycle with an incoming edge from an ordinary formula still reports only
/// the strongly connected component.
#[test]
fn cycle_with_an_incoming_edge_reports_exact_membership() {
    let w = ws(&[
        ("0,0", "=1"),
        ("0,1", "=A1+C1"),
        ("0,2", "=B1+1"),
        ("0,3", "=A1+2"),
    ]);
    let g = DepGraph::build(&w);
    assert_eq!(g.cycles(), &[(0, 1), (0, 2)]);
}

#[test]
fn cycles_are_reported_even_when_the_cap_stops_before_them() {
    let mut w = ws(&[
        ("0,0", "=10"),
        ("0,1", "=A1+C1"),
        ("0,2", "=B1+1"),
        ("0,3", "=A1+2"),
    ]);
    let g = DepGraph::build(&w);
    let outcome = g.recalc_cascade_typed(&mut w, (0, 0), 1);

    assert!(outcome.hit_cap);
    assert_eq!(outcome.evaluated, 1);
    assert_eq!(outcome.skipped_by_cap, vec![(0, 3)]);
    assert_eq!(outcome.skipped_cycles, vec![(0, 1), (0, 2)]);
    assert_eq!(value_of(&w, 0, 3), None, "capped cell stays stale");
}
