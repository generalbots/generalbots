"use strict";

// #3743 — sorting an invoice amount must move the whole record and must never
// pull unrelated cells (viewport, used extent, sentinel) into the request.

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const MODULES = path.join(__dirname, "..", "ui", "suite", "sheet", "js", "modules-sheet-advanced");

let passed = 0;
let failed = 0;

function assertEqual(actual, expected, label) {
  const a = JSON.stringify(actual);
  const e = JSON.stringify(expected);
  if (a === e) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label + "\n  expected: " + e + "\n  actual:   " + a);
  }
}

function assertTrue(cond, label) {
  if (cond) passed++;
  else {
    failed++;
    console.error("FAIL " + label);
  }
}

function makeCellMap(obj) {
  return new Map(Object.entries(obj));
}

function loadModules() {
  const noopEl = {
    style: {},
    dataset: {},
    classList: { contains: function () { return false; } },
    addEventListener: function () {},
    appendChild: function () {},
    setAttribute: function () {},
    remove: function () {},
    contains: function () { return false; },
  };
  const sandbox = {
    document: {
      dispatchEvent: function () {},
      body: { appendChild: function () {}, removeChild: function () {}, addEventListener: function () {} },
      createElement: function () { return noopEl; },
      getElementById: function () { return null; },
      querySelector: function () { return null; },
      querySelectorAll: function () { return []; },
      addEventListener: function () {},
    },
    navigator: { language: "en" },
    localStorage: { getItem: function () { return null; }, setItem: function () {} },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {} },
    console: console,
    setTimeout: function () {},
    clearTimeout: function () {},
    CustomEvent: function (t) { return { type: t }; },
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
  sandbox.dispatchEvent = function () {};
  sandbox.addEventListener = function () {};
  sandbox.globalThis = sandbox;
  const ctx = vm.createContext(sandbox);
  ["00_registry.js", "01_core_a.js", "01_core_b.js", "11a_sort_range.js", "11_sort.js"].forEach(function (f) {
    vm.runInContext(fs.readFileSync(path.join(MODULES, f), "utf8"), ctx, { filename: f });
  });
  return sandbox;
}

const env = loadModules();

function invoiceCells() {
  return makeCellMap({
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
    "8,5": { value: "KEEP" },
  });
}

function installInvoiceGrid() {
  const g = {
    cells: invoiceCells(),
    totalRows: 100,
    totalCols: 26,
    lastRenderedRange: null,
    bodyInner: { style: {}, appendChild: function () {}, addEventListener: function () {} },
    headerRow: { style: {}, appendChild: function () {}, addEventListener: function () {} },
    requestRange: function () {},
    selectCell: function () {},
  };
  env.window.SheetVirtualGrid = g;
  env.window.SheetCore.setGrid(g);
  env.window.__LOADED_SHEET = {
    id: "invoice-sheet",
    worksheets: [{
      name: "Invoices",
      tables: [{ id: "Invoices", name: "Invoices", start_row: 0, start_col: 0, end_row: 3, end_col: 2, has_header_row: true }],
      autofilter: "A1:C4",
    }],
  };
  return g;
}

function captureSort(r1, c1, r2, c2, sortCol, ascending) {
  const calls = [];
  env.window.fetch = function (url, options) {
    calls.push({ url: url, options: options || {} });
    return Promise.resolve({ ok: true, json: function () { return Promise.resolve({ success: true }); } });
  };
  env.window.SheetAPI = { load: function () { return Promise.resolve(null); } };
  env.window.SheetCore.rehydrateGrid = function () {};
  env.window.SheetAdvanced.setRange(r1, c1, r2, c2);
  return env.window.SheetSort.sortRange(sortCol, ascending).then(function () {
    return calls;
  });
}

function bodyOf(call) {
  return JSON.parse(call.options.body || "{}");
}

function relocateFormula(formula, dr) {
  return formula.replace(/(\$?)([A-Z]+)(\$?)(\d+)/g, function (m, c1, letters, c2, digits) {
    if (c1 === "$") return m;
    const row = Math.max(1, parseInt(digits, 10) + dr);
    return (c1 === "$" ? "$" : "") + letters + (c2 === "$" ? "$" : "") + row;
  });
}

function applySortToCells(cells, payload) {
  const rows = [];
  for (let r = payload.start_row; r <= payload.end_row; r++) {
    const row = [];
    for (let c = payload.start_col; c <= payload.end_col; c++) {
      row.push(cells.get(r + "," + c) || null);
    }
    row.sourceRow = r;
    rows.push(row);
  }
  const sortIndex = payload.sort_col - payload.start_col;
  // Use the same client prediction comparator the sheet exposes; the server
  // (#3767) mirrors this exact order.
  const sorted = env.window.SheetSort.sortRows(rows, sortIndex, payload.ascending);
  const out = new Map(cells);
  sorted.forEach(function (row, targetOffset) {
    const targetRow = payload.start_row + targetOffset;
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

function invoiceRow(cells, row) {
  const vat = cells.get(row + ",2") || {};
  return [cells.get(row + ",0").value, Number(cells.get(row + ",1").value), Number(vat.value), vat.formula];
}

// Mixed fixture for #3767: typed numbers, numeric-looking text with value ties
// (including leading zeros), non-numeric text and an empty cell in one column.
function mixedCells() {
  const num = function (n) { return { t: "number", v: n }; };
  const txt = function (s) { return { t: "text", v: s }; };
  return makeCellMap({
    "0,0": { value: "Item" },
    "0,1": { value: "Value" },
    "1,0": { value: "n10" },
    "1,1": { value: "10", typed: num(10) },
    "2,0": { value: "t2b" },
    "2,1": { value: "2", typed: txt("2") },
    "3,0": { value: "n2" },
    "3,1": { value: "2", typed: num(2) },
    "4,0": { value: "t10" },
    "4,1": { value: "10", typed: txt("10") },
    "5,0": { value: "t007" },
    "5,1": { value: "007", typed: txt("007") },
    "6,0": { value: "apple" },
    "6,1": { value: "apple", typed: txt("apple") },
    "7,0": { value: "ca" },
    "7,1": { value: "1", typed: num(1) },
    "8,0": { value: "t2a" },
    "8,1": { value: "2", typed: txt("2") },
    "9,0": { value: "banana" },
    "9,1": { value: "banana", typed: txt("banana") },
    "11,0": { value: "n10b" },
    "11,1": { value: "10", typed: num(10) },
    "12,0": { value: "t010" },
    "12,1": { value: "010", typed: txt("010") },
    "13,0": { value: "n2b" },
    "13,1": { value: "2", typed: num(2) },
  });
}

function installMixedGrid() {
  const g = {
    cells: mixedCells(),
    totalRows: 100,
    totalCols: 26,
    lastRenderedRange: null,
    bodyInner: { style: {}, appendChild: function () {}, addEventListener: function () {} },
    headerRow: { style: {}, appendChild: function () {}, addEventListener: function () {} },
    requestRange: function () {},
    selectCell: function () {},
  };
  env.window.SheetVirtualGrid = g;
  env.window.SheetCore.setGrid(g);
  env.window.__LOADED_SHEET = {
    id: "mixed-sheet",
    worksheets: [{
      name: "Mixed",
      tables: [{ id: "Mix", name: "Mix", start_row: 0, start_col: 0, end_row: 13, end_col: 1, has_header_row: true }],
      autofilter: null,
    }],
  };
  return g;
}

function mixedOrder(ascending, sourceCells) {
  installMixedGrid();
  return captureSort(1, 1, 1, 1, 1, ascending).then(function (calls) {
    const payload = bodyOf(calls[0]);
    return applySortToCells(sourceCells || mixedCells(), payload);
  });
}

function mixedLabels(cells) {
  const labels = [];
  for (let row = 1; row <= 13; row++) {
    const cell = cells.get(row + ",0");
    labels.push(cell ? String(cell.value) : "");
  }
  return labels;
}

// Exact #3767 sample: numeric 2 and 10 plus the cell explicitly typed as text
// "15". Each row carries its ID so a detached amount is visible immediately.
function issueSample() {
  const num = function (n) { return { value: String(n), typed: { t: "number", v: n } }; };
  const text = function (s) { return { value: s, typed: { t: "text", v: s } }; };
  return [
    { id: "A", cell: num(2) },
    { id: "B", cell: num(10) },
    { id: "C", cell: text("15") },
  ];
}

function permutations(items) {
  if (items.length <= 1) return [items];
  const out = [];
  items.forEach(function (item, i) {
    permutations(items.slice(0, i).concat(items.slice(i + 1))).forEach(function (rest) {
      out.push([item].concat(rest));
    });
  });
  return out;
}

function issueOrder(sample, ascending) {
  const rows = sample.map(function (entry) { return [entry.cell, entry.id]; });
  return env.window.SheetSort.sortRows(rows, 0, ascending).map(function (row) { return row[1]; });
}

function runIssueSample() {
  const sample = issueSample();
  const ascending = permutations(sample).map(function (perm) { return issueOrder(perm, true).join(""); });
  assertEqual(ascending, ["ABC", "ABC", "ABC", "ABC", "ABC", "ABC"],
    "#3767 all six input permutations give one ascending order: numbers 2, 10, then numeric text 15");
  const desc = issueOrder(sample, false);
  assertEqual(desc, ["C", "B", "A"], "#3767 descending inverts the mixed-type key order");
  assertEqual(issueOrder(sample, true), ["A", "B", "C"],
    "#3767 ascending keeps every ID attached to its amount");
}

// #3767 acceptance: the policy must be a real total order across numbers,
// numeric-looking text, text, boolean, error and blank values.
function runTotalOrder() {
  const num = function (n) { return { value: String(n), typed: { t: "number", v: n } }; };
  const text = function (s) { return { value: s, typed: { t: "text", v: s } }; };
  const values = [
    num(2), num(10), text("15"), text("007"), text("apple"),
    { value: "TRUE", typed: { t: "bool", v: true } },
    { value: "#DIV/0!", typed: { t: "error", v: "#DIV/0!" } },
    null,
  ];
  let antisymmetric = true;
  let transitive = true;
  for (let i = 0; i < values.length; i++) {
    for (let j = 0; j < values.length; j++) {
      const forward = env.window.SheetSort.compareCells(values[i], values[j]);
      const backward = env.window.SheetSort.compareCells(values[j], values[i]);
      if (Math.sign(forward) !== -Math.sign(backward)) antisymmetric = false;
      for (let k = 0; k < values.length; k++) {
        const next = env.window.SheetSort.compareCells(values[j], values[k]);
        const span = env.window.SheetSort.compareCells(values[i], values[k]);
        if (forward < 0 && next < 0 && !(span < 0)) transitive = false;
      }
    }
  }
  assertTrue(antisymmetric, "#3767 comparator is antisymmetric across every value class");
  assertTrue(transitive, "#3767 comparator is transitive across every value class");
}

function runMixedSort() {
  runIssueSample();
  runTotalOrder();
  const expectedAsc = ["ca", "n2", "n2b", "n10", "n10b", "t2b", "t2a", "t007",
    "t010", "t10", "apple", "banana", ""];
  const original = mixedLabels(mixedCells());
  return mixedOrder(true).then(function (ascCells) {
    const asc = mixedLabels(ascCells);
    assertEqual(asc, expectedAsc,
      "mixed numbers and numeric text sort in one total order: numbers, numeric text by value, text, empty");
    assertEqual(asc.slice().sort(), original.slice().sort(),
      "mixed ascending sort is a permutation (no row lost or duplicated)");
    return mixedOrder(true, ascCells).then(function (againCells) {
      assertEqual(mixedLabels(againCells), asc, "repeated ascending sort is stable and idempotent");
      return mixedOrder(false).then(function (descCells) {
        const desc = mixedLabels(descCells);
        const expectedDesc = ["", "banana", "apple", "t10", "t010", "t007", "t2b", "t2a",
          "n10", "n10b", "n2", "n2b", "ca"];
        assertEqual(desc, expectedDesc,
          "descending inverts the key order and keeps tied rows in their original order");
      });
    });
  });
}

function assertRange(actual, expected, label) {
  assertEqual([actual.start_row, actual.start_col, actual.end_row, actual.end_col], expected, label);
}

function runSort() {
  installInvoiceGrid();
  captureSort(1, 1, 1, 1, 1, true).then(function (calls) {
    assertEqual(calls.length, 1, "single-cell sort sends one request");
    assertEqual(calls[0].url, "/api/sheet/sort", "single-cell sort URL");
    const single = bodyOf(calls[0]);
    assertRange(single, [1, 0, 3, 2], "single cell in a table sorts the full record body A2:C4");
    const asc = applySortToCells(invoiceCells(), single);
    assertEqual(invoiceRow(asc, 1), ["B", 100, 20, "=B2*0.2"], "ascending row 1 keeps invoice, amount, VAT and formula together");
    assertEqual(invoiceRow(asc, 2), ["A", 200, 40, "=B3*0.2"], "ascending row 2 keeps invoice, amount, VAT and formula together");
    assertEqual(invoiceRow(asc, 3), ["C", 300, 60, "=B4*0.2"], "ascending row 3 keeps invoice, amount, VAT and formula together");
    assertEqual(asc.get("8,5").value, "KEEP", "out-of-range sentinel F9 is untouched by ascending sort");
    assertEqual(asc.get("0,1").value, "Amount", "table header is untouched by ascending sort");

    installInvoiceGrid();
    captureSort(1, 1, 3, 1, 1, true).then(function (partialCalls) {
      assertRange(bodyOf(partialCalls[0]), [1, 0, 3, 2],
        "partial amount selection expands to the full record body A2:C4");

      installInvoiceGrid();
      captureSort(0, 0, 3, 2, 1, false).then(function (fullCalls) {
        const full = bodyOf(fullCalls[0]);
        assertRange(full, [1, 0, 3, 2], "full table selection excludes the header and sorts A2:C4");
        const desc = applySortToCells(invoiceCells(), full);
        assertEqual(invoiceRow(desc, 1), ["C", 300, 60, "=B2*0.2"], "descending row 1 keeps invoice, amount, VAT and formula together");
        assertEqual(invoiceRow(desc, 2), ["A", 200, 40, "=B3*0.2"], "descending row 2 keeps invoice, amount, VAT and formula together");
        assertEqual(invoiceRow(desc, 3), ["B", 100, 20, "=B4*0.2"], "descending row 3 keeps invoice, amount, VAT and formula together");
        assertEqual(desc.get("8,5").value, "KEEP", "out-of-range sentinel F9 is untouched by descending sort");
        assertEqual(desc.get("0,1").value, "Amount", "table header is untouched by descending sort");
        assertTrue(invoiceRow(desc, 1)[0] !== "A" && invoiceRow(desc, 2)[0] !== "B",
          "descending sort does not leave the original invoice order in place");

        const below = installInvoiceGrid();
        below.cells.set("4,1", { value: 150 });
        below.cells.set("4,2", { value: 30 });
        captureSort(4, 1, 4, 1, 1, true).then(function (belowCalls) {
          assertEqual(belowCalls.length, 1, "cell just below the filter sorts its own block");
          const block = bodyOf(belowCalls[0]);
          assertTrue(block.start_row >= 4, "cell below the filter does not pull the filter header/data into the sort");
          assertTrue(block.end_row <= 4, "cell below the filter does not pull unrelated rows above it into the sort");
          assertTrue(block.end_col <= 2, "cell below the filter stays inside its record columns");

          installInvoiceGrid();
          env.window.__LOADED_SHEET.worksheets[0].tables = [];
          captureSort(1, 1, 1, 1, 1, true).then(function (filterCalls) {
            assertRange(bodyOf(filterCalls[0]), [1, 0, 3, 2],
              "AutoFilter without a table still sorts the full record body A2:C4");

            installInvoiceGrid();
            env.window.__LOADED_SHEET.worksheets[0].tables = [];
            env.window.__LOADED_SHEET.worksheets[0].autofilter = null;
            captureSort(1, 1, 1, 1, 1, true).then(function (recordCalls) {
              assertRange(bodyOf(recordCalls[0]), [1, 0, 3, 2],
                "contiguous records fallback sorts A2:C4 and leaves the far-away F9 sentinel outside the request");
              runMixedSort().then(finalize);
            });
          });
        });
      });
    });
  });
}

function finalize() {
  console.log("\nSheet sort: " + passed + " passed, " + failed + " failed");
  process.exit(failed ? 1 : 0);
}

runSort();
