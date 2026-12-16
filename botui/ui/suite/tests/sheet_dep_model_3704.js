"use strict";

/*
 * Independent, executable model of the sheet dependency contract used by
 * #3704: `referenced -> dependent` edges, incremental `on_edit`, exact cycle
 * membership, deterministic topological order and the per-pass cap.
 *
 * This file contains no fixture assertions; it is imported by
 * issue_3704_sheet_incremental_recalc_offline.js so the model can be used as
 * an expected-value oracle without turning the test into a 500-line script.
 */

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
  const outcome = { evaluated: 0, order: order, skippedByCap: [], skippedCycles: [], hitCap: false };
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

function chain(rows) {
  const cells = [["0,0", formula("=1")]];
  for (let row = 1; row < rows; row += 1) cells.push([row + ",0", formula("=A" + row + "+1")]);
  return [ws("Chain", cells)];
}

module.exports = {
  cellId: cellId,
  splitCell: splitCell,
  columnIndex: columnIndex,
  parseCell: parseCell,
  refsOf: refsOf,
  emptyGraph: emptyGraph,
  apply: apply,
  buildGraph: buildGraph,
  findCycles: findCycles,
  minHeap: minHeap,
  collectDependents: collectDependents,
  formulaCount: formulaCount,
  covers: covers,
  recalc: recalc,
  formula: formula,
  literal: literal,
  ws: ws,
  withSheetKeys: withSheetKeys,
  fanOut: fanOut,
  chain: chain,
};
