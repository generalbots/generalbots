#!/usr/bin/env node
"use strict";

/*
 * #3743 — sorting an invoice amount detached it from its row or pulled
 * unrelated cells into the request. This regression drives the shipped sort
 * modules in a Node vm (no browser, no server, no cargo) and asserts, from the
 * captured /api/sheet/sort request, that:
 *   1. one active cell (B2) sorts the whole record body A2:C4;
 *   2. a partial column (B2:B4) still defaults to A2:C4 and the selection-only
 *      sort is an explicit, warned opt-in that sends exactly B2:B4;
 *   3. a full-table selection (A1:C4) excludes the header and sorts A2:C4;
 *   4. a cell just below the AutoFilter sorts its own row, never the filter;
 *   5. an unrelated multi-column selection (a stray note row, another table or
 *      the F9 sentinel) cannot move the anchor away from the sort column;
 *   6. Cancel sends no request, and the ascending menu item sends exactly one;
 *   7. the sorted rows keep invoice, amount, VAT and the relative formula
 *      together, while the header and F9 are untouched;
 *   8. the server handler moves the requested inclusive rectangle only.
 *
 * Run: node botui/ui/suite/tests/issue_3743_sheet_sort_scope_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = path.join(ROOT, "botui/ui/suite/sheet/js/modules-sheet-advanced");
const SERVER_SORT = path.join(ROOT, "botserver/crates/botsheet/src/handlers/data_ops/sort_filter.rs");

let passed = 0;
let failed = 0;

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + label);
    return;
  }
  failed += 1;
  console.error("FAIL " + label + (detail ? " — " + detail : ""));
}

function loadModules() {
  const document = createDocument();
  const timers = [];
  const sandbox = {
    document: document,
    navigator: { language: "en" },
    localStorage: { getItem: function () { return null; }, setItem: function () {} },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {} },
    console: console,
    setTimeout: function (fn) { timers.push(fn); },
    clearTimeout: function () {},
    CustomEvent: function (type, init) {
      this.type = type;
      this.detail = init && init.detail;
      this.bubbles = !!(init && init.bubbles);
    },
    Promise: Promise,
    Map: Map,
    Set: Set,
    Number: Number,
    String: String,
    Object: Object,
    Array: Array,
    JSON: JSON,
    Math: Math,
    isNaN: isNaN,
    isFinite: isFinite,
    parseInt: parseInt,
    parseFloat: parseFloat,
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.addEventListener = function () {};
  sandbox.removeEventListener = function () {};
  sandbox.dispatchEvent = function () {};
  const ctx = vm.createContext(sandbox);
  ["00_registry.js", "01_core_a.js", "01_core_b.js", "11a_sort_range.js", "11_sort.js"].forEach(function (file) {
    vm.runInContext(fs.readFileSync(path.join(MODULES, file), "utf8"), ctx, { filename: file });
  });
  return { sandbox: sandbox, document: document, timers: timers };
}

const env = loadModules();

// The issue fixture: AutoFilter A1:C4 (Invoice, Amount, VAT), ascending by
// amount must yield B/100/20, A/200/40, C/300/60 with the formula following
// its row. A8/B8 is an unrelated note row between the table and F9.
function invoiceCells() {
  return new Map(Object.entries({
    "0,0": { value: "Invoice" },
    "0,1": { value: "Amount" },
    "0,2": { value: "VAT" },
    "1,0": { value: "A" },
    "1,1": { value: 200 },
    "1,2": { value: 40, formula: "=B2*0.2" },
    "2,0": { value: "B" },
    "2,1": { value: 100 },
    "2,2": { value: 20, formula: "=B3*0.2" },
    "3,0": { value: "C" },
    "3,1": { value: 300 },
    "3,2": { value: 60, formula: "=B4*0.2" },
    "6,3": { value: "Other" },
    "6,4": { value: "Value" },
    "7,0": { value: "note" },
    "7,1": { value: 999 },
    "7,3": { value: "X" },
    "7,4": { value: 1 },
    "8,5": { value: "KEEP" },
  }));
}

function installGrid(opts) {
  const options = opts || {};
  const doc = env.document;
  const host = doc.createElement("div");
  doc.body.appendChild(host);
  const headerRow = doc.createElement("div");
  const bodyInner = doc.createElement("div");
  host.appendChild(headerRow);
  host.appendChild(bodyInner);
  const g = {
    cells: invoiceCells(),
    totalRows: 100,
    totalCols: 26,
    lastRenderedRange: null,
    headerRow: headerRow,
    bodyInner: bodyInner,
    visibleColRange: function () { return { start: 0, end: 5 }; },
    requestRange: function () {},
    selectCell: function () {},
  };
  env.sandbox.window.__LOADED_SHEET = {
    id: "invoice-sheet",
    worksheets: [{
      name: "Invoices",
      tables: options.tables || [],
      autofilter: options.autofilter === undefined ? "A1:C4" : options.autofilter,
    }],
  };
  env.sandbox.window.SheetVirtualGrid = g;
  env.sandbox.window.SheetCore.setGrid(g);
  return { host: host, grid: g };
}

function capture(selection, sortCol, ascending, sortOptions) {
  const calls = [];
  env.sandbox.window.fetch = function (url, options) {
    calls.push({ url: url, options: options || {} });
    return Promise.resolve({ ok: true, json: function () { return Promise.resolve({ success: true }); } });
  };
  env.sandbox.window.SheetAPI = { load: function () { return Promise.resolve(null); } };
  env.sandbox.window.SheetCore.rehydrateGrid = function () {};
  if (selection) {
    env.sandbox.window.SheetAdvanced.setRange(selection[0], selection[1], selection[2], selection[3]);
  } else {
    env.sandbox.window.SheetAdvanced.clearSelection();
  }
  return env.sandbox.window.SheetSort
    .sortRange(sortCol, ascending === undefined ? true : ascending, sortOptions)
    .then(function () { return calls; });
}

function bodyOf(call) {
  return JSON.parse(call.options.body || "{}");
}

function rangeOf(payload) {
  return [payload.start_row, payload.start_col, payload.end_row, payload.end_col];
}

function sameRange(actual, expected) {
  return String(actual) === String(expected);
}

function settle() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

function findMenuButton(menu, prefix) {
  if (!menu) return null;
  const buttons = menu.querySelectorAll("button");
  for (let i = 0; i < buttons.length; i += 1) {
    if (String(buttons[i].textContent).indexOf(prefix) === 0) return buttons[i];
  }
  return null;
}

function relocateFormula(formula, dr) {
  return formula.replace(/(\$?)([A-Z]+)(\$?)(\d+)/g, function (match, c1, letters, c2, digits) {
    if (c1 === "$") return match;
    const row = Math.max(1, parseInt(digits, 10) + dr);
    return (c1 === "$" ? "$" : "") + letters + (c2 === "$" ? "$" : "") + row;
  });
}

// Client-side mirror of the server relocation, used only to prove the record
// tuple (invoice, amount, VAT, formula) survives the sort as one unit.
function sortRecords(cells, payload) {
  const rows = [];
  for (let r = payload.start_row; r <= payload.end_row; r += 1) {
    const row = [];
    for (let c = payload.start_col; c <= payload.end_col; c += 1) {
      row.push(cells.get(r + "," + c) || null);
    }
    row.sourceRow = r;
    rows.push(row);
  }
  const sorted = env.sandbox.window.SheetSort.sortRows(rows, payload.sort_col - payload.start_col, payload.ascending);
  const out = new Map(cells);
  sorted.forEach(function (row, offset) {
    const targetRow = payload.start_row + offset;
    const dr = targetRow - row.sourceRow;
    row.forEach(function (cell, colOffset) {
      const key = targetRow + "," + (payload.start_col + colOffset);
      if (!cell) {
        out.delete(key);
        return;
      }
      const moved = Object.assign({}, cell);
      if (moved.formula) moved.formula = relocateFormula(moved.formula, dr);
      out.set(key, moved);
    });
  });
  return out;
}

function recordAt(cells, row) {
  const vat = cells.get(row + ",2") || {};
  return [cells.get(row + ",0").value, Number(cells.get(row + ",1").value), Number(vat.value), vat.formula];
}

async function runScope() {
  installGrid({});
  let calls = await capture([1, 1, 1, 1], 1, true);
  check(calls.length === 1, "one active cell sends exactly one sort request");
  check(calls.length === 1 && calls[0].url === "/api/sheet/sort", "the request targets /api/sheet/sort");
  if (calls.length) {
    const payload = bodyOf(calls[0]);
    check(sameRange(rangeOf(payload), [1, 0, 3, 2]), "active B2 sorts the whole record body A2:C4",
      JSON.stringify(rangeOf(payload)));
    check(payload.sort_col === 1, "the request sorts column B");
    check(payload.ascending === true, "the request is ascending");
    check(payload.sheet_id === "invoice-sheet", "the request names the open sheet");
    check(payload.worksheet_index === 0, "the request names the active worksheet");
  }

  installGrid({});
  calls = await capture([1, 1, 3, 1], 1, true);
  check(calls.length === 1 && sameRange(rangeOf(bodyOf(calls[0])), [1, 0, 3, 2]),
    "partial amount selection B2:B4 still defaults to the full record body A2:C4");
  const resolved = env.sandbox.window.SheetSortRange.resolve(1);
  check(!!resolved && resolved.expanded === true && sameRange(rangeOf(resolved.range), [1, 0, 3, 2]),
    "the resolver reports B2:B4 as an expanded partial selection");
  check(!!resolved && resolved.source === "filter", "the resolver names the AutoFilter as the source");

  installGrid({});
  calls = await capture([1, 1, 3, 1], 1, true, { scope: "selection", allowPartial: true });
  check(calls.length === 1 && sameRange(rangeOf(bodyOf(calls[0])), [1, 1, 3, 1]),
    "the selection-only sort is explicit and sends exactly B2:B4");

  installGrid({ tables: [{ id: "Invoices", name: "Invoices", start_row: 0, start_col: 0, end_row: 3, end_col: 2, has_header_row: true }] });
  calls = await capture([0, 0, 3, 2], 1, false);
  check(calls.length === 1 && sameRange(rangeOf(bodyOf(calls[0])), [1, 0, 3, 2]),
    "a full A1:C4 selection excludes the header and sorts A2:C4");
  check(calls.length === 1 && bodyOf(calls[0]).ascending === false, "descending is carried in the request");
}

async function runBelowFilter() {
  const installed = installGrid({});
  installed.grid.cells.set("4,0", { value: "D" });
  installed.grid.cells.set("4,1", { value: 150 });
  installed.grid.cells.set("4,2", { value: 30, formula: "=B5*0.2" });
  const calls = await capture([4, 1, 4, 1], 1, true);
  check(calls.length === 1, "a cell just below the AutoFilter sorts its own record");
  if (calls.length) {
    const range = rangeOf(bodyOf(calls[0]));
    check(range[0] === 4 && range[2] === 4, "the sort stays on row 5 and never pulls the filter rows",
      JSON.stringify(range));
    check(range[1] === 0 && range[3] === 2, "the block keeps all three record columns", JSON.stringify(range));
  }
}

async function runUnrelatedSelections() {
  const cases = [
    { name: "a full-width row of a stray note below the filter", selection: [7, 0, 7, 25] },
    { name: "a selection in another table", selection: [6, 3, 7, 4] },
    { name: "the F9 sentinel cell", selection: [8, 5, 8, 5] },
    { name: "no selection at all", selection: null },
  ];
  for (const entry of cases) {
    installGrid({});
    const calls = await capture(entry.selection, 1, true);
    check(calls.length === 1, entry.name + " still sorts the invoice table");
    check(calls.length === 1 && sameRange(rangeOf(bodyOf(calls[0])), [1, 0, 3, 2]),
      entry.name + " cannot move the sort anchor or add unrelated cells",
      calls.length ? JSON.stringify(rangeOf(bodyOf(calls[0]))) : "no request");
  }
}

async function runMenu() {
  installGrid({});
  env.sandbox.window.SheetAdvanced.setRange(1, 1, 1, 1);
  const anchor = env.document.createElement("button");
  env.document.body.appendChild(anchor);
  env.sandbox.window.SheetSort.openMenu(1, anchor);
  let menu = env.document.querySelector(".ss-sort-menu");
  check(!!menu && menu.textContent.indexOf("Sort range: A2:C4") >= 0,
    "the menu shows the resolved record range", menu && menu.textContent);
  let calls = [];
  env.sandbox.window.fetch = function (url, options) {
    calls.push({ url: url, options: options || {} });
    return Promise.resolve({ ok: true, json: function () { return Promise.resolve({ success: true }); } });
  };
  const cancel = findMenuButton(menu, "Cancel");
  check(!!cancel, "the menu offers Cancel");
  if (cancel) cancel.click();
  await settle();
  check(calls.length === 0, "Cancel sends no sort request");
  check(!env.document.querySelector(".ss-sort-menu"), "Cancel closes the menu");

  env.sandbox.window.SheetAdvanced.setRange(1, 1, 1, 1);
  env.sandbox.window.SheetSort.openMenu(1, anchor);
  menu = env.document.querySelector(".ss-sort-menu");
  const ascending = findMenuButton(menu, "Sort A");
  check(!!ascending, "the menu offers an ascending sort");
  if (ascending) ascending.click();
  await settle();
  check(calls.length === 1, "one menu choice sends exactly one request");
  check(calls.length === 1 && sameRange(rangeOf(bodyOf(calls[0])), [1, 0, 3, 2]),
    "the menu sorts A2:C4, not the viewport or the sentinel");

  env.sandbox.window.SheetAdvanced.setRange(1, 1, 3, 1);
  env.sandbox.window.SheetSort.openMenu(1, anchor);
  menu = env.document.querySelector(".ss-sort-menu");
  const partial = findMenuButton(menu, "Sort selected rows only, A");
  check(!!menu && menu.textContent.indexOf("Only the selected rows will move") >= 0,
    "a partial selection warns before the selection-only sort");
  check(!!partial, "a partial selection offers the selection-only sort");
  calls.length = 0;
  if (partial) partial.click();
  await settle();
  check(calls.length === 1 && sameRange(rangeOf(bodyOf(calls[0])), [1, 1, 3, 1]),
    "the warned selection-only choice sends exactly B2:B4");
  env.sandbox.window.SheetSort.closeMenu();
  anchor.remove();
}

async function runWholeRows() {
  installGrid({});
  const calls = await capture([1, 1, 1, 1], 1, true);
  const payload = bodyOf(calls[0]);
  const sorted = sortRecords(invoiceCells(), payload);
  check(sameRange([sorted.get("1,0").value, Number(sorted.get("1,1").value)], ["B", 100]) &&
    recordAt(sorted, 1).join("|") === "B|100|20|=B2*0.2",
    "ascending row 1 keeps B / 100 / 20 / =B2*0.2 together", recordAt(sorted, 1).join("|"));
  check(recordAt(sorted, 2).join("|") === "A|200|40|=B3*0.2",
    "ascending row 2 keeps A / 200 / 40 / =B3*0.2 together", recordAt(sorted, 2).join("|"));
  check(recordAt(sorted, 3).join("|") === "C|300|60|=B4*0.2",
    "ascending row 3 keeps C / 300 / 60 / =B4*0.2 together", recordAt(sorted, 3).join("|"));
  check(sorted.get("0,1").value === "Amount", "the header row is unchanged");
  check(sorted.get("8,5").value === "KEEP", "the far-away F9 sentinel is unchanged");
  check(payload.end_row < 8 && payload.end_col < 5, "the request rectangle excludes F9 by construction",
    JSON.stringify(rangeOf(payload)));
}

function runServerContract() {
  const rust = fs.readFileSync(SERVER_SORT, "utf8");
  const start = rust.indexOf("pub async fn handle_sort_range");
  const end = rust.indexOf("pub async fn handle_filter_data");
  const handler = start >= 0 && end > start ? rust.slice(start, end) : "";
  check(handler.length > 0, "the shipped server sort handler is present");
  check(handler.indexOf("for row in req.start_row..=req.end_row") >= 0,
    "the server moves the requested row rectangle only");
  check(handler.indexOf("for col in req.start_col..=req.end_col") >= 0,
    "the server moves the requested column rectangle only");
  check(!/used_range|viewport|max_row|last_row/i.test(handler),
    "the server never widens the sort to the viewport or the used extent");
  check(handler.indexOf("translate_formula(formula, dr)") >= 0,
    "the server rebases each moved row's relative formulas");
}

async function main() {
  await runScope();
  await runBelowFilter();
  await runUnrelatedSelections();
  await runMenu();
  await runWholeRows();
  runServerContract();
  if (failed) {
    console.error("\n" + failed + " of " + (passed + failed) + " checks failed");
    process.exitCode = 1;
    return;
  }
  console.log("\nAll " + passed + " checks passed");
}

main().catch(function (error) {
  console.error("FAIL unexpected error — " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
