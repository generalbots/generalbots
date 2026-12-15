#!/usr/bin/env node
"use strict";

/*
 * #3704 — sheet calculations: prove incremental recalculation, correct
 * dependency invalidation and bounded recalculation.
 *
 * Cargo is intentionally not used by this harness. It has three parts:
 *
 *   1. an executable, independent model of the workbook dependency contract
 *      (`referenced -> dependent` edges, incremental `on_edit`, exact cycle
 *      membership, deterministic topological order and the per-pass cap);
 *   2. a regression model that proves a batch write which refreshes only the
 *      per-sheet graph would miss a later dependent unless the cached workbook
 *      topology is refreshed or invalidated;
 *   3. source invariants that pin the shipped Rust implementation to that
 *      contract: single edits and batch/external writes reuse or refresh the
 *      cached topology, the budget reuses the graph's formula count, and paste
 *      prices with a cached graph instead of rebuilding it.
 *
 * The matching shipped-code assertions live in:
 *   botsheet-core/src/dependency_graph/incremental_tests.rs
 *   botsheet-core/src/dependency_graph/workbook_tests.rs
 * Run: node botui/ui/suite/tests/issue_3704_sheet_incremental_recalc_offline.js
 */

const fs = require("fs");
const path = require("path");
const M = require("./sheet_dep_model_3704");

const ROOT = path.resolve(__dirname, "../../../..");
const INCREMENTAL = "botserver/crates/botsheet-core/src/dependency_graph/incremental.rs";
const WORKBOOK = "botserver/crates/botsheet-core/src/dependency_graph/workbook.rs";
const INCREMENTAL_TESTS = "botserver/crates/botsheet-core/src/dependency_graph/incremental_tests.rs";
const WORKBOOK_TESTS = "botserver/crates/botsheet-core/src/dependency_graph/workbook_tests.rs";
const SESSIONS = "botserver/crates/botsheet-core/src/sessions.rs";
const CELL_OPS = "botserver/crates/botsheet/src/handlers/cell_ops.rs";
const CASCADE = "botserver/crates/botsheet/src/handlers/cascade.rs";
const GRID_OPS = "botserver/crates/botsheet/src/handlers/grid_ops.rs";
const CREATE = "botserver/crates/botsheet/src/handlers/create.rs";
const SOCKET_EDIT = "botserver/crates/botsheet/src/collaboration/socket_edit.rs";

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail ? " — " + detail : ""));
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function contains(rel, needle, message) {
  check(read(rel).indexOf(needle) >= 0, message || (rel + " must contain " + needle));
}

function excludes(rel, needle, message) {
  check(read(rel).indexOf(needle) < 0, message || (rel + " must not contain " + needle));
}

/* ------------------------------------------------------------------- tests */

// 1. Exact cycle membership: a dependent is evaluated, not skipped.
{
  const sheets = [
    M.ws("Sheet1", [
      ["0,0", M.formula("=10")],
      ["0,1", M.formula("=A1+C1")],
      ["0,2", M.formula("=B1+1")],
      ["0,3", M.formula("=A1+2")],
    ]),
  ];
  const graph = M.withSheetKeys(M.buildGraph(sheets), sheets);
  check(graph.cycles.length === 2, "a two-cell cycle reports exactly two members", graph.cycles.join(","));
  check(graph.cycles.indexOf("sheet1!0,3") < 0, "a dependent reading the cycle is not a member");
  const outcome = M.recalc(graph, sheets, 0, [[0, 0]], 1000);
  check(outcome.evaluated === 2, "root plus cycle dependent are evaluated", String(outcome.evaluated));
  check(outcome.skippedCycles.length === 2, "both cycle members are reported", String(outcome.skippedCycles.length));
}

// 2. Cross-sheet cycle and an outside dependent.
{
  const sheets = [
    M.ws("CycleA", [["0,0", M.formula("=Sheet2!A1")]]),
    M.ws("Sheet2", [["0,0", M.formula("=CycleA!A1")]]),
    M.ws("Sheet3", [["0,0", M.formula("=CycleA!A1+1")]]),
  ];
  const graph = M.withSheetKeys(M.buildGraph(sheets), sheets);
  check(graph.cycles.length === 2, "cross-sheet cycle has two members", graph.cycles.join(","));
  const outcome = M.recalc(graph, sheets, 0, [[0, 0]], 100);
  check(outcome.evaluated === 1, "the outside dependent on Sheet3 is evaluated", String(outcome.evaluated));
  check(outcome.skippedCycles.length === 2, "only the cycle members are skipped");
}

// 3. Incremental edit replaces exactly the changed cell's edges.
{
  const sheets = [
    M.ws("Sheet1", [
      ["0,0", M.formula("=5")],
      ["0,1", M.formula("=A1+1")],
      ["0,2", M.formula("=B1+1")],
    ]),
  ];
  const graph = M.withSheetKeys(M.buildGraph(sheets), sheets);
  check(M.formulaCount(graph) === 3, "three formulas tracked initially", String(M.formulaCount(graph)));
  sheets[0].data["0,2"] = M.literal("9");
  M.apply(graph, sheets, 0, [[0, 2]]);
  const cycles = M.findCycles(graph.dependents);
  check(cycles.length === 0, "removing the formula clears its cycle edges");
  check(M.formulaCount(graph) === 2, "formula count drops without a rescan", String(M.formulaCount(graph)));
  check(!graph.dependents.has("sheet1!0,1"), "the stale B1 -> C1 edge is removed");
  check(M.collectDependents(["sheet1!0,0"], graph.dependents).length === 2,
    "only A1 and B1 remain reachable");
}

// 4. Structural changes invalidate a cached graph.
{
  const sheets = [
    M.ws("Data", [["0,0", M.literal("1")]]),
    M.ws("Sheet2", [["0,0", M.formula("=Data!A1")]]),
  ];
  const graph = M.withSheetKeys(M.buildGraph(sheets), sheets);
  check(M.covers(graph, sheets), "the graph covers the workbook it was built from");
  sheets[1].name = "Renamed";
  check(!M.covers(graph, sheets), "a rename invalidates the cache");
  sheets.push(M.ws("Sheet3", []));
  check(!M.covers(graph, sheets), "an inserted worksheet invalidates the cache");
  sheets.pop();
  sheets.reverse();
  check(!M.covers(graph, sheets), "a reorder invalidates the cache");
}

// 5. Bounded pass: deterministic cap, exact skipped set, cycles still reported.
{
  const sheets = M.fanOut([], 9);
  const graph = M.withSheetKeys(M.buildGraph(sheets), sheets);
  const capped = M.recalc(graph, sheets, 0, [[0, 0]], 4);
  check(capped.hitCap === true, "a fan-out above the cap reports the cap");
  check(capped.evaluated === 4, "the cap bounds evaluated formulas", String(capped.evaluated));
  check(capped.skippedByCap.length === 6, "every remaining formula is reported", String(capped.skippedByCap.length));
  const again = M.recalc(graph, sheets, 0, [[0, 0]], 4);
  check(JSON.stringify(again.skippedByCap) === JSON.stringify(capped.skippedByCap),
    "the cap stops at the same cells on every pass");
  const full = M.recalc(graph, sheets, 0, [[0, 0]], 1000);
  check(full.hitCap === false && full.evaluated === 10, "a larger cap evaluates the whole fan-out",
    full.evaluated + " evaluated");
}

// 6. One small edit outside the graph must evaluate nothing.
{
  const sheets = M.fanOut([], 1000);
  const graph = M.withSheetKeys(M.buildGraph(sheets), sheets);
  const outcome = M.recalc(graph, sheets, 0, [[500, 5]], 1000);
  check(outcome.evaluated === 0, "an edit with no dependents evaluates no formula",
    String(outcome.evaluated));
}

// 7. Deep chain, diamond, absolute references and a function argument.
{
  const chain = M.chain(1000);
  const chainGraph = M.withSheetKeys(M.buildGraph(chain), chain);
  const chainPass = M.recalc(chainGraph, chain, 0, [[0, 0]], 1000);
  check(chainPass.evaluated === 1000, "a 1,000-cell chain is evaluated once, in order",
    String(chainPass.evaluated));
  const diamond = [
    M.ws("Sheet1", [
      ["0,0", M.formula("=DATE(2026,1,1)*0+1")],
      ["0,1", M.formula("=$A$1+1")],
      ["0,2", M.formula("=A$1+2")],
      ["0,3", M.formula("=B1+C1")],
    ]),
  ];
  const diamondGraph = M.withSheetKeys(M.buildGraph(diamond), diamond);
  const diamondPass = M.recalc(diamondGraph, diamond, 0, [[0, 0]], 100);
  check(diamondPass.evaluated === 4, "a diamond evaluates each shared dependent once",
    String(diamondPass.evaluated));
}

// 8. A batch write that changes the workbook must refresh the cached topology.
//    This is the regression that a per-sheet-only paste would introduce.
{
  const sheets = [
    M.ws("Data", [["0,0", M.literal("1")]]),
    M.ws("Sheet2", [["0,0", M.formula("=Data!A1*2")]]),
  ];
  const graph = M.withSheetKeys(M.buildGraph(sheets), sheets);
  check(M.recalc(graph, sheets, 0, [[0, 0]], 100).evaluated === 1,
    "the initial workbook graph sees the one cross-sheet dependent");
  // Paste writes Sheet2!B1 = Data!A1+10. A batch path that refreshes only
  // `dep_graphs[1]` leaves the cached workbook graph without this edge.
  sheets[1].data["0,1"] = M.formula("=Data!A1+10");
  const stale = M.recalc(graph, sheets, 0, [[0, 0]], 100);
  check(stale.evaluated === 1, "without a cache refresh the pasted dependent is missed",
    String(stale.evaluated));
  M.apply(graph, sheets, 1, [[0, 1]]);
  graph.cycles = M.findCycles(graph.dependents);
  check(M.recalc(graph, sheets, 0, [[0, 0]], 100).evaluated === 2,
    "refreshing the batch keys restores both dependents");
}

// 9. Scale fixtures: 1k, 10k, 100k and 200k formulas.
for (const size of [1000, 10000, 100000, 200000]) {
  const sheets = M.fanOut([], size - 1);
  const graph = M.withSheetKeys(M.buildGraph(sheets), sheets);
  const root = M.recalc(graph, sheets, 0, [[0, 0]], size + 1);
  check(root.evaluated === size, size + " formulas: one root edit evaluates the whole reachable set",
    String(root.evaluated));
  const cap = Math.max(1, Math.floor(size / 2));
  const bounded = M.recalc(graph, sheets, 0, [[0, 0]], cap);
  check(bounded.hitCap && bounded.evaluated === cap,
    size + " formulas: the cap refuses after " + cap + " evaluations", String(bounded.evaluated));
  const outside = M.recalc(graph, sheets, 0, [[size + 5, 3]], size + 1);
  check(outside.evaluated === 0, size + " formulas: an unrelated edit stays incremental",
    String(outside.evaluated));
  console.log("METRIC formulas=" + size + " full=" + root.evaluated +
    " capped=" + bounded.evaluated + " skipped=" + bounded.skippedByCap.length +
    " outside=" + outside.evaluated);
}

/* --------------------------------------------------------- shipped source */

contains(SESSIONS, "pub fn lock_workbook_graph", "the session caches a workbook graph");
contains(SESSIONS, "graph.covers(worksheets)", "the cache refreshes only when the worksheet set changed");
contains(CELL_OPS, "session.lock_workbook_graph(&sheet.worksheets)",
  "a single edit reuses the cached workbook graph");
excludes(CELL_OPS, "WorkbookDepGraph::build",
  "the single-edit handler no longer rebuilds every formula's edges");
contains(CASCADE, "graph.formula_count()", "the budget reuses the graph's formula count");
contains(GRID_OPS, "preflight_recalc_with_graph", "paste prices with the cached per-sheet graph");
excludes(GRID_OPS, "build_dependency_graph(", "paste no longer rebuilds the graph");
contains(GRID_OPS, "lock_workbook_graph(&sheet.worksheets)",
  "paste refreshes the cached workbook topology after a batch write");
contains(GRID_OPS, "graph.on_edit(&sheet.worksheets",
  "paste applies its written cells to the workbook graph");
contains(CREATE, "lock_workbook_graph(&sheet.worksheets)",
  "a block write refreshes the cached workbook topology");
contains(CREATE, "graph.on_edit(&sheet.worksheets",
  "a block write applies its written cells to the workbook graph");
contains(SOCKET_EDIT, "lock_workbook_graph(&sheet.worksheets)",
  "collaboration/undo/offline replay refresh the cached workbook topology");
contains(SOCKET_EDIT, "workbook.as_mut()",
  "external writes recalculate through the workbook graph");
contains(INCREMENTAL, "pub fn formula_count", "the per-sheet graph tracks its formula count");
contains(INCREMENTAL, "pub fn reachable_dependent_count", "the per-sheet graph prices cached dependents");
contains(INCREMENTAL, "component.len() > 1", "cycle detection reports exact components");
excludes(INCREMENTAL, "removed.contains", "the false-positive Kahn survivor set is gone");
contains(WORKBOOK, "pub fn covers", "the workbook graph exposes structural coverage");
contains(WORKBOOK, "pub fn formula_count", "the workbook graph tracks its formula count");

contains(INCREMENTAL_TESTS, "cycle_dependents_are_evaluated_not_reported_as_members",
  "the Rust suite pins exact cycle membership");
contains(WORKBOOK_TESTS, "cross_sheet_cycle_dependent_outside_the_cycle_is_evaluated",
  "the Rust suite pins the cross-sheet cycle case");
contains(WORKBOOK_TESTS, "formula_count_is_maintained_without_rescanning_cells",
  "the Rust suite pins formula-count reuse");
contains(WORKBOOK_TESTS, "cached_graph_reports_when_the_worksheet_set_changed",
  "the Rust suite pins structural invalidation");

console.log("TOTAL: " + (passed + failed) + " | PASS: " + passed + " | FAIL: " + failed);
process.exitCode = failed > 0 ? 1 : 0;
