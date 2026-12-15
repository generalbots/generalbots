#!/usr/bin/env node
"use strict";

/*
 * #3704 — sheet calculations: prove incremental recalculation, correct
 * dependency invalidation and bounded recalculation.
 *
 * Cargo is intentionally not used by this harness. It has two halves:
 *
 *   1. an executable, independent model of the workbook dependency contract
 *      (`referenced -> dependent` edges, incremental `on_edit`, exact cycle
 *      membership, deterministic topological order and the per-pass cap);
 *   2. source invariants that pin the shipped Rust implementation to that
 *      contract: the edit path reuses the cached workbook graph, the budget
 *      reuses the graph's formula count, and paste prices with the cached
 *      per-sheet graph instead of rebuilding it.
 *
 * The matching shipped-code assertions live in:
 *   botsheet-core/src/dependency_graph/incremental_tests.rs
 *   botsheet-core/src/dependency_graph/workbook_tests.rs
 * Run: node botui/ui/suite/tests/issue_3704_sheet_incremental_recalc_offline.js
 */

const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const INCREMENTAL = "botserver/crates/botsheet-core/src/dependency_graph/incremental.rs";
const WORKBOOK = "botserver/crates/botsheet-core/src/dependency_graph/workbook.rs";
const INCREMENTAL_TESTS = "botserver/crates/botsheet-core/src/dependency_graph/incremental_tests.rs";
const WORKBOOK_TESTS = "botserver/crates/botsheet-core/src/dependency_graph/workbook_tests.rs";
const SESSIONS = "botserver/crates/botsheet-core/src/sessions.rs";
const CELL_OPS = "botserver/crates/botsheet/src/handlers/cell_ops.rs";
const CASCADE = "botserver/crates/botsheet/src/handlers/cascade.rs";
const GRID_OPS = "botserver/crates/botsheet/src/handlers/grid_ops.rs";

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

/* ------------------------------------------------------------------ model */

function cellId(sheet, row, col) {
  return sheet + "!" + row + "," + col;
}

function splitCell(key) {
  const at = key.indexOf("!");
  const sheet = key.slice(0, at);
  const pair = key.slice(at + 1).split(",");
  return { sheet: sheet, row: Number(pair[0]), col: Number(pair[1]) };
}

function columnIndex(letters) {
  let value = 0;
  for (const letter of letters.toUpperCase()) {
    value = value * 26 + letter.charCodeAt(0) - 64;
  }
  return value - 1;
}

function parseCell(token) {
  const match = /^\$?([A-Za-z]{1,3})\$?([1-9][0-9]*)$/.exec(token);
  if (!match) return null;
  return { row: Number(match[2]) - 1, col: columnIndex(match[1]) };
}

/** Reads the A1 references a formula reads; strings and names are ignored. */
function refsOf(formula, owner) {
  const out = new Set();
  if (typeof formula !== "string" || formula.charAt(0) !== "=") return out;
  const text = formula.replace(/"[^"]*"/g, "");
  const tokens = text.match(/(?:[A-Za-z_][A-Za-z0-9_]*!)?\$?[A-Za-z]{1,3}\$?[1-9][0-9]*(?::\$?[A-Za-z]{1,3}\$?[1-9][0-9]*)?/g) || [];
  for (const token of tokens) {
    const bang = token.indexOf("!");
    const sheet = bang >= 0 ? token.slice(0, bang).toLowerCase() : owner;
    const ref = bang >= 0 ? token.slice(bang + 1) : token;
    const parts = ref.split(":");
    const start = parseCell(parts[0]);
    if (!start) continue;
    const end = parts.length > 1 ? parseCell(parts[1]) : start;
    if (!end) continue;
    const rows = Math.min(start.row, end.row);
    const rowEnd = Math.max(start.row, end.row);
    const cols = Math.min(start.col, end.col);
    const colEnd = Math.max(start.col, end.col);
    // The Rust extractor stops expanding a very wide range at its endpoints.
    if (rowEnd - rows > 1024 || colEnd - cols > 256) {
      out.add(cellId(sheet, start.row, start.col));
      out.add(cellId(sheet, end.row, end.col));
      continue;
    }
    for (let row = rows; row <= rowEnd; row += 1) {
      for (let col = cols; col <= colEnd; col += 1) {
        out.add(cellId(sheet, row, col));
      }
    }
  }
  return out;
}

function emptyGraph() {
  return { dependents: new Map(), refs: new Map(), cycles: [] };
}

function apply(graph, sheets, index, keys) {
  const sheet = sheets[index];
  if (!sheet) return;
  const owner = (sheet.name || "#" + index).toLowerCase();
  for (const [row, col] of keys) {
    const id = cellId(owner, row, col);
    const old = graph.refs.get(id);
    if (old) {
      for (const referenced of old) {
        const set = graph.dependents.get(referenced);
        if (!set) continue;
        set.delete(id);
        if (set.size === 0) graph.dependents.delete(referenced);
      }
      graph.refs.delete(id);
    }
    const cell = sheet.data[row + "," + col];
    if (!cell || !cell.formula) continue;
    const refs = refsOf(cell.formula, owner);
    for (const referenced of refs) {
      if (!graph.dependents.has(referenced)) graph.dependents.set(referenced, new Set());
      graph.dependents.get(referenced).add(id);
    }
    graph.refs.set(id, refs);
  }
}

function buildGraph(sheets) {
  const graph = emptyGraph();
  sheets.forEach((sheet, index) => {
    const keys = Object.keys(sheet.data).map((key) => key.split(",").map(Number));
    apply(graph, sheets, index, keys);
  });
  graph.cycles = findCycles(graph.dependents);
  return graph;
}

/** Exact strongly connected components (Tarjan). A dependent of a cycle is
 *  not a member, which is the bug this issue is about. */
function findCycles(dependents) {
  const nodes = new Set();
  dependents.forEach((set, node) => {
    nodes.add(node);
    set.forEach((next) => nodes.add(next));
  });
  const index = new Map();
  const low = new Map();
  const onStack = new Set();
  const stack = [];
  const cyclic = [];
  let counter = 0;

  function visit(node) {
    index.set(node, counter);
    low.set(node, counter);
    counter += 1;
    stack.push(node);
    onStack.add(node);
    const next = dependents.get(node) || new Set();
    for (const child of next) {
      if (!index.has(child)) {
        visit(child);
        low.set(node, Math.min(low.get(node), low.get(child)));
      } else if (onStack.has(child)) {
        low.set(node, Math.min(low.get(node), index.get(child)));
      }
    }
    if (low.get(node) !== index.get(node)) return;
    const component = [];
    let member;
    do {
      member = stack.pop();
      onStack.delete(member);
      component.push(member);
    } while (member !== node);
    const selfLoop = next.has(node);
    if (component.length > 1) cyclic.push.apply(cyclic, component);
    else if (selfLoop) cyclic.push(node);
  }

  Array.from(nodes).sort().forEach((node) => {
    if (!index.has(node)) visit(node);
  });
  cyclic.sort();
  return cyclic;
}

/** Min-heap keyed by the string cell id, matching the Rust `BinaryHeap`
 *  ordering without O(n) shifts on a 200k fan-out. */
function minHeap() {
  const items = [];
  return {
    size() { return items.length; },
    push(value) {
      items.push(value);
      let at = items.length - 1;
      while (at > 0) {
        const parent = (at - 1) >> 1;
        if (items[parent] <= items[at]) break;
        [items[parent], items[at]] = [items[at], items[parent]];
        at = parent;
      }
    },
    pop() {
      const top = items[0];
      const last = items.pop();
      if (items.length) {
        items[0] = last;
        let at = 0;
        for (;;) {
          const left = at * 2 + 1;
          const right = left + 1;
          let smallest = at;
          if (left < items.length && items[left] < items[smallest]) smallest = left;
          if (right < items.length && items[right] < items[smallest]) smallest = right;
          if (smallest === at) break;
          [items[at], items[smallest]] = [items[smallest], items[at]];
          at = smallest;
        }
      }
      return top;
    },
  };
}

function collectDependents(roots, dependents) {
  const reachable = new Set();
  const queue = [];
  let head = 0;
  for (const root of roots) {
    if (!reachable.has(root)) {
      reachable.add(root);
      queue.push(root);
    }
  }
  while (head < queue.length) {
    const node = queue[head];
    head += 1;
    for (const next of dependents.get(node) || []) {
      if (!reachable.has(next)) {
        reachable.add(next);
        queue.push(next);
      }
    }
  }
  const indegree = new Map();
  reachable.forEach((node) => indegree.set(node, 0));
  reachable.forEach((node) => {
    for (const next of dependents.get(node) || []) {
      if (indegree.has(next)) indegree.set(next, indegree.get(next) + 1);
    }
  });
  const ready = minHeap();
  reachable.forEach((node) => {
    if (indegree.get(node) === 0) ready.push(node);
  });
  const ordered = [];
  while (ready.size()) {
    const node = ready.pop();
    ordered.push(node);
    for (const next of dependents.get(node) || []) {
      if (!indegree.has(next)) continue;
      indegree.set(next, indegree.get(next) - 1);
      if (indegree.get(next) === 0) ready.push(next);
    }
  }
  if (ordered.length < reachable.size) {
    const emitted = new Set(ordered);
    const cyclic = Array.from(reachable).filter((node) => !emitted.has(node)).sort();
    ordered.push.apply(ordered, cyclic);
  }
  return ordered;
}

function formulaCount(graph) {
  return graph.refs.size;
}

function covers(graph, sheets) {
  const keys = sheets.map((sheet, index) => (sheet.name || "#" + index).toLowerCase());
  return graph.sheetKeys.length === keys.length && graph.sheetKeys.every((key, i) => key === keys[i]);
}

function recalc(graph, sheets, index, roots, cap) {
  const sheet = sheets[index];
  const owner = (sheet.name || "#" + index).toLowerCase();
  const scoped = roots.map(([row, col]) => cellId(owner, row, col));
  const order = collectDependents(scoped, graph.dependents);
  const cyclic = new Set(graph.cycles);
  const outcome = { evaluated: 0, skippedByCap: [], skippedCycles: [], hitCap: false };
  for (const id of order) {
    if (cyclic.has(id)) {
      outcome.skippedCycles.push(id);
      continue;
    }
    const at = splitCell(id);
    const target = sheets.find((ws, i) => (ws.name || "#" + i).toLowerCase() === at.sheet);
    const cell = target && target.data[at.row + "," + at.col];
    if (!cell || !cell.formula) continue;
    if (outcome.evaluated >= cap) {
      outcome.hitCap = true;
      outcome.skippedByCap.push(id);
      continue;
    }
    outcome.evaluated += 1;
  }
  return outcome;
}

/* ---------------------------------------------------------------- fixtures */

function formula(text) {
  return { value: "stale", formula: text };
}

function literal(text) {
  return { value: text, formula: null };
}

function ws(name, cells) {
  const data = Object.create(null);
  cells.forEach((entry) => { data[entry[0]] = entry[1]; });
  return { name: name, data: data };
}

function withSheetKeys(graph, sheets) {
  graph.sheetKeys = sheets.map((sheet, index) => (sheet.name || "#" + index).toLowerCase());
  return graph;
}

function fanOut(sheets, rows) {
  const cells = [["0,0", formula("=1")]];
  for (let row = 1; row <= rows; row += 1) cells.push([row + ",0", formula("=A1+1")]);
  sheets.push(ws("Sheet1", cells));
  return sheets;
}

/* ------------------------------------------------------------------- tests */

// 1. Exact cycle membership: a dependent is evaluated, not skipped.
{
  const sheets = [
    ws("Sheet1", [
      ["0,0", formula("=10")],
      ["0,1", formula("=A1+C1")],
      ["0,2", formula("=B1+1")],
      ["0,3", formula("=A1+2")],
    ]),
  ];
  const graph = withSheetKeys(buildGraph(sheets), sheets);
  check(graph.cycles.length === 2, "a two-cell cycle reports exactly two members", graph.cycles.join(","));
  check(graph.cycles.indexOf("sheet1!0,3") < 0, "a dependent reading the cycle is not a member");
  const outcome = recalc(graph, sheets, 0, [[0, 0]], 1000);
  check(outcome.evaluated === 2, "root plus cycle dependent are evaluated", String(outcome.evaluated));
  check(outcome.skippedCycles.length === 2, "both cycle members are reported", String(outcome.skippedCycles.length));
}

// 2. Cross-sheet cycle and an outside dependent.
{
  const sheets = [
    ws("CycleA", [["0,0", formula("=Sheet2!A1")]]),
    ws("Sheet2", [["0,0", formula("=CycleA!A1")]]),
    ws("Sheet3", [["0,0", formula("=CycleA!A1+1")]]),
  ];
  const graph = withSheetKeys(buildGraph(sheets), sheets);
  check(graph.cycles.length === 2, "cross-sheet cycle has two members", graph.cycles.join(","));
  const outcome = recalc(graph, sheets, 0, [[0, 0]], 100);
  check(outcome.evaluated === 1, "the outside dependent on Sheet3 is evaluated", String(outcome.evaluated));
  check(outcome.skippedCycles.length === 2, "only the cycle members are skipped");
}

// 3. Incremental edit replaces exactly the changed cell's edges.
{
  const sheets = [
    ws("Sheet1", [
      ["0,0", formula("=5")],
      ["0,1", formula("=A1+1")],
      ["0,2", formula("=B1+1")],
    ]),
  ];
  const graph = withSheetKeys(buildGraph(sheets), sheets);
  check(formulaCount(graph) === 3, "three formulas tracked initially", String(formulaCount(graph)));
  sheets[0].data["0,2"] = literal("9");
  apply(graph, sheets, 0, [[0, 2]]);
  const cycles = findCycles(graph.dependents);
  check(cycles.length === 0, "removing the formula clears its cycle edges");
  check(formulaCount(graph) === 2, "formula count drops without a rescan", String(formulaCount(graph)));
  check(!graph.dependents.has("sheet1!0,1"), "the stale B1 -> C1 edge is removed");
  check(collectDependents(["sheet1!0,0"], graph.dependents).length === 2,
    "only A1 and B1 remain reachable");
}

// 4. Structural changes invalidate a cached graph.
{
  const sheets = [
    ws("Data", [["0,0", literal("1")]]),
    ws("Sheet2", [["0,0", formula("=Data!A1")]]),
  ];
  const graph = withSheetKeys(buildGraph(sheets), sheets);
  check(covers(graph, sheets), "the graph covers the workbook it was built from");
  sheets[1].name = "Renamed";
  check(!covers(graph, sheets), "a rename invalidates the cache");
  sheets.push(ws("Sheet3", []));
  check(!covers(graph, sheets), "an inserted worksheet invalidates the cache");
  sheets.pop();
  sheets.reverse();
  check(!covers(graph, sheets), "a reorder invalidates the cache");
}

// 5. Bounded pass: deterministic cap, exact skipped set, cycles still reported.
{
  const sheets = fanOut([], 9);
  const graph = withSheetKeys(buildGraph(sheets), sheets);
  const capped = recalc(graph, sheets, 0, [[0, 0]], 4);
  check(capped.hitCap === true, "a fan-out above the cap reports the cap");
  check(capped.evaluated === 4, "the cap bounds evaluated formulas", String(capped.evaluated));
  check(capped.skippedByCap.length === 6, "every remaining formula is reported", String(capped.skippedByCap.length));
  const full = recalc(graph, sheets, 0, [[0, 0]], 1000);
  check(full.hitCap === false && full.evaluated === 10, "a larger cap evaluates the whole fan-out",
    full.evaluated + " evaluated");
}

// 6. One small edit outside the graph must evaluate nothing.
{
  const sheets = fanOut([], 1000);
  const graph = withSheetKeys(buildGraph(sheets), sheets);
  const outcome = recalc(graph, sheets, 0, [[500, 5]], 1000);
  check(outcome.evaluated === 0, "an edit with no dependents evaluates no formula",
    String(outcome.evaluated));
}

// 7. Scale fixtures: 1k, 10k, 100k and 200k formulas.
for (const size of [1000, 10000, 100000, 200000]) {
  const sheets = fanOut([], size - 1);
  const graph = withSheetKeys(buildGraph(sheets), sheets);
  const root = recalc(graph, sheets, 0, [[0, 0]], size + 1);
  check(root.evaluated === size, size + " formulas: one root edit evaluates the whole reachable set",
    String(root.evaluated));
  const cap = Math.max(1, Math.floor(size / 2));
  const bounded = recalc(graph, sheets, 0, [[0, 0]], cap);
  check(bounded.hitCap && bounded.evaluated === cap,
    size + " formulas: the cap refuses after " + cap + " evaluations", String(bounded.evaluated));
  const outside = recalc(graph, sheets, 0, [[size + 5, 3]], size + 1);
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
