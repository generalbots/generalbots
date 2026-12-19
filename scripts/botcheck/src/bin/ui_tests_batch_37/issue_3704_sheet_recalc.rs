use super::dep_model::{
    apply, build_graph, chain, collect_dependents, covers, fan_out, find_cycles, formula,
    formula_count, literal, recalc, with_sheet_keys, ws,
};
use super::support::{read, require_absent, require_text};

#[test]
fn recalc_exact_cycle_membership_evaluates_dependent() {
    let sheets = vec![ws(
        "Sheet1",
        vec![
            ("0,0", formula("=10")),
            ("0,1", formula("=A1+C1")),
            ("0,2", formula("=B1+1")),
            ("0,3", formula("=A1+2")),
        ],
    )];
    let graph = with_sheet_keys(build_graph(&sheets), &sheets);
    assert_eq!(graph.cycles.len(), 2, "a two-cell cycle reports exactly two members");
    assert!(
        !graph.cycles.contains(&"sheet1!0,3".to_string()),
        "a dependent reading the cycle is not a member"
    );
    let outcome = recalc(&graph, &sheets, 0, &[(0, 0)], 1000);
    assert_eq!(outcome.evaluated, 2, "root plus cycle dependent are evaluated");
    assert_eq!(outcome.skipped_cycles.len(), 2, "both cycle members are reported");
}

#[test]
fn recalc_cross_sheet_cycle_evaluates_outside_dependent() {
    let sheets = vec![
        ws("CycleA", vec![("0,0", formula("=Sheet2!A1"))]),
        ws("Sheet2", vec![("0,0", formula("=CycleA!A1"))]),
        ws("Sheet3", vec![("0,0", formula("=CycleA!A1+1"))]),
    ];
    let graph = with_sheet_keys(build_graph(&sheets), &sheets);
    assert_eq!(graph.cycles.len(), 2, "cross-sheet cycle has two members");
    let outcome = recalc(&graph, &sheets, 0, &[(0, 0)], 100);
    assert_eq!(outcome.evaluated, 1, "the outside dependent on Sheet3 is evaluated");
    assert_eq!(outcome.skipped_cycles.len(), 2, "only the cycle members are skipped");
}

#[test]
fn recalc_incremental_edit_replaces_only_changed_edges() {
    let mut sheets = vec![ws(
        "Sheet1",
        vec![
            ("0,0", formula("=5")),
            ("0,1", formula("=A1+1")),
            ("0,2", formula("=B1+1")),
        ],
    )];
    let mut graph = with_sheet_keys(build_graph(&sheets), &sheets);
    assert_eq!(formula_count(&graph), 3, "three formulas tracked initially");
    sheets[0].data.insert("0,2".to_string(), literal("9"));
    apply(&mut graph, &sheets, 0, &[(0, 2)]);
    let cycles = find_cycles(&graph.dependents);
    assert_eq!(cycles.len(), 0, "removing the formula clears its cycle edges");
    assert_eq!(formula_count(&graph), 2, "formula count drops without a rescan");
    assert!(
        !graph.dependents.contains_key("sheet1!0,1"),
        "the stale B1 -> C1 edge is removed"
    );
    assert_eq!(
        collect_dependents(&["sheet1!0,0".to_string()], &graph.dependents).len(),
        2,
        "only A1 and B1 remain reachable"
    );
}

#[test]
fn recalc_structural_changes_invalidate_cached_graph() {
    let mut sheets = vec![
        ws("Data", vec![("0,0", literal("1"))]),
        ws("Sheet2", vec![("0,0", formula("=Data!A1"))]),
    ];
    let graph = with_sheet_keys(build_graph(&sheets), &sheets);
    assert!(covers(&graph, &sheets), "the graph covers the workbook it was built from");
    sheets[1].name = "Renamed".to_string();
    assert!(!covers(&graph, &sheets), "a rename invalidates the cache");
    sheets.push(ws("Sheet3", vec![]));
    assert!(!covers(&graph, &sheets), "an inserted worksheet invalidates the cache");
    sheets.pop();
    sheets.reverse();
    assert!(!covers(&graph, &sheets), "a reorder invalidates the cache");
}

#[test]
fn recalc_bounded_pass_is_deterministic_and_reports_skipped() {
    let mut sheets = Vec::new();
    fan_out(&mut sheets, 9);
    let graph = with_sheet_keys(build_graph(&sheets), &sheets);
    let capped = recalc(&graph, &sheets, 0, &[(0, 0)], 4);
    assert!(capped.hit_cap, "a fan-out above the cap reports the cap");
    assert_eq!(capped.evaluated, 4, "the cap bounds evaluated formulas");
    assert_eq!(capped.skipped_by_cap.len(), 6, "every remaining formula is reported");
    let again = recalc(&graph, &sheets, 0, &[(0, 0)], 4);
    assert_eq!(
        again.skipped_by_cap, capped.skipped_by_cap,
        "the cap stops at the same cells on every pass"
    );
    let full = recalc(&graph, &sheets, 0, &[(0, 0)], 1000);
    assert!(!full.hit_cap && full.evaluated == 10, "a larger cap evaluates the whole fan-out");
}

#[test]
fn recalc_unrelated_edit_evaluates_nothing() {
    let mut sheets = Vec::new();
    fan_out(&mut sheets, 1000);
    let graph = with_sheet_keys(build_graph(&sheets), &sheets);
    let outcome = recalc(&graph, &sheets, 0, &[(500, 5)], 1000);
    assert_eq!(outcome.evaluated, 0, "an edit with no dependents evaluates no formula");
}

#[test]
fn recalc_deep_chain_diamond_absolute_and_function_args() {
    let chain_sheets = chain(1000);
    let chain_graph = with_sheet_keys(build_graph(&chain_sheets), &chain_sheets);
    let chain_pass = recalc(&chain_graph, &chain_sheets, 0, &[(0, 0)], 1000);
    assert_eq!(
        chain_pass.evaluated, 1000,
        "a 1,000-cell chain is evaluated once, in order"
    );
    let diamond = vec![ws(
        "Sheet1",
        vec![
            ("0,0", formula("=DATE(2026,1,1)*0+1")),
            ("0,1", formula("=$A$1+1")),
            ("0,2", formula("=A$1+2")),
            ("0,3", formula("=B1+C1")),
        ],
    )];
    let diamond_graph = with_sheet_keys(build_graph(&diamond), &diamond);
    let diamond_pass = recalc(&diamond_graph, &diamond, 0, &[(0, 0)], 100);
    assert_eq!(
        diamond_pass.evaluated, 4,
        "a diamond evaluates each shared dependent once"
    );
}

#[test]
fn recalc_batch_write_must_refresh_cached_topology() {
    let mut sheets = vec![
        ws("Data", vec![("0,0", literal("1"))]),
        ws("Sheet2", vec![("0,0", formula("=Data!A1*2"))]),
    ];
    let mut graph = with_sheet_keys(build_graph(&sheets), &sheets);
    assert_eq!(
        recalc(&graph, &sheets, 0, &[(0, 0)], 100).evaluated,
        1,
        "the initial workbook graph sees the one cross-sheet dependent"
    );
    sheets[1]
        .data
        .insert("0,1".to_string(), formula("=Data!A1+10"));
    let stale = recalc(&graph, &sheets, 0, &[(0, 0)], 100);
    assert_eq!(stale.evaluated, 1, "without a cache refresh the pasted dependent is missed");
    apply(&mut graph, &sheets, 1, &[(0, 1)]);
    graph.cycles = find_cycles(&graph.dependents);
    assert_eq!(
        recalc(&graph, &sheets, 0, &[(0, 0)], 100).evaluated,
        2,
        "refreshing the batch keys restores both dependents"
    );
}

#[test]
fn recalc_scale_fixtures_1k_10k_100k_200k() {
    for size in [1000usize, 10000, 100000, 200000] {
        let mut sheets = Vec::new();
        fan_out(&mut sheets, size - 1);
        let graph = with_sheet_keys(build_graph(&sheets), &sheets);
        let root = recalc(&graph, &sheets, 0, &[(0, 0)], size + 1);
        assert_eq!(
            root.evaluated, size,
            "{size} formulas: one root edit evaluates the whole reachable set"
        );
        let cap = std::cmp::max(1, size / 2);
        let bounded = recalc(&graph, &sheets, 0, &[(0, 0)], cap);
        assert!(
            bounded.hit_cap && bounded.evaluated == cap,
            "{size} formulas: the cap refuses after {cap} evaluations"
        );
        let outside = recalc(&graph, &sheets, 0, &[(size + 5, 3)], size + 1);
        assert_eq!(
            outside.evaluated, 0,
            "{size} formulas: an unrelated edit stays incremental"
        );
    }
}

#[test]
fn recalc_sheet_source_invariants() {
    const SESSIONS: &str = "botserver/crates/botsheet-core/src/sessions.rs";
    const INCREMENTAL: &str = "botserver/crates/botsheet-core/src/dependency_graph/incremental.rs";
    const WORKBOOK: &str = "botserver/crates/botsheet-core/src/dependency_graph/workbook.rs";
    const INCREMENTAL_TESTS: &str =
        "botserver/crates/botsheet-core/src/dependency_graph/incremental_tests.rs";
    const WORKBOOK_TESTS: &str =
        "botserver/crates/botsheet-core/src/dependency_graph/workbook_tests.rs";
    const CELL_OPS: &str = "botserver/crates/botsheet/src/handlers/cell_ops.rs";
    const CASCADE: &str = "botserver/crates/botsheet/src/handlers/cascade.rs";
    const GRID_OPS: &str = "botserver/crates/botsheet/src/handlers/grid_ops.rs";
    const CREATE: &str = "botserver/crates/botsheet/src/handlers/create.rs";
    const SOCKET_EDIT: &str = "botserver/crates/botsheet/src/collaboration/socket_edit.rs";

    let sessions = read(SESSIONS);
    require_text(&sessions, "pub fn lock_workbook_graph", "the session caches a workbook graph");
    require_text(
        &sessions,
        "graph.covers(worksheets)",
        "the cache refreshes only when the worksheet set changed",
    );

    let cell_ops = read(CELL_OPS);
    require_text(
        &cell_ops,
        "session.lock_workbook_graph(&sheet.worksheets)",
        "a single edit reuses the cached workbook graph",
    );
    require_absent(
        &cell_ops,
        "WorkbookDepGraph::build",
        "the single-edit handler no longer rebuilds every formula's edges",
    );

    let cascade = read(CASCADE);
    require_text(&cascade, "graph.formula_count()", "the budget reuses the graph's formula count");

    let grid_ops = read(GRID_OPS);
    require_text(
        &grid_ops,
        "preflight_recalc_with_graph",
        "paste prices with the cached per-sheet graph",
    );
    require_absent(
        &grid_ops,
        r"build_dependency_graph\(",
        "paste no longer rebuilds the graph",
    );
    require_text(
        &grid_ops,
        "lock_workbook_graph(&sheet.worksheets)",
        "paste refreshes the cached workbook topology after a batch write",
    );
    require_text(
        &grid_ops,
        "graph.on_edit(&sheet.worksheets",
        "paste applies its written cells to the workbook graph",
    );

    let create = read(CREATE);
    require_text(
        &create,
        "lock_workbook_graph(&sheet.worksheets)",
        "a block write refreshes the cached workbook topology",
    );
    require_text(
        &create,
        "graph.on_edit(&sheet.worksheets",
        "a block write applies its written cells to the workbook graph",
    );

    let socket_edit = read(SOCKET_EDIT);
    require_text(
        &socket_edit,
        "lock_workbook_graph(&sheet.worksheets)",
        "collaboration/undo/offline replay refresh the cached workbook topology",
    );
    require_text(
        &socket_edit,
        "workbook.as_mut()",
        "external writes recalculate through the workbook graph",
    );

    let incremental = read(INCREMENTAL);
    require_text(&incremental, "pub fn formula_count", "the per-sheet graph tracks its formula count");
    require_text(
        &incremental,
        "pub fn reachable_dependent_count",
        "the per-sheet graph prices cached dependents",
    );
    require_text(
        &incremental,
        "component.len() > 1",
        "cycle detection reports exact components",
    );
    require_absent(
        &incremental,
        "removed.contains",
        "the false-positive Kahn survivor set is gone",
    );

    let workbook = read(WORKBOOK);
    require_text(&workbook, "pub fn covers", "the workbook graph exposes structural coverage");
    require_text(&workbook, "pub fn formula_count", "the workbook graph tracks its formula count");

    require_text(
        &read(INCREMENTAL_TESTS),
        "cycle_dependents_are_evaluated_not_reported_as_members",
        "the Rust suite pins exact cycle membership",
    );
    let workbook_tests = read(WORKBOOK_TESTS);
    require_text(
        &workbook_tests,
        "cross_sheet_cycle_dependent_outside_the_cycle_is_evaluated",
        "the Rust suite pins the cross-sheet cycle case",
    );
    require_text(
        &workbook_tests,
        "formula_count_is_maintained_without_rescanning_cells",
        "the Rust suite pins formula-count reuse",
    );
    require_text(
        &workbook_tests,
        "cached_graph_reports_when_the_worksheet_set_changed",
        "the Rust suite pins structural invalidation",
    );
}
