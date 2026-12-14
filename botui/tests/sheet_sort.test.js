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
    rows.push({ sourceRow: r, cells: row });
  }
  const sortIndex = payload.sort_col - payload.start_col;
  rows.sort(function (a, b) {
    const av = Number(a.cells[sortIndex] && a.cells[sortIndex].value);
    const bv = Number(b.cells[sortIndex] && b.cells[sortIndex].value);
    if (!isNaN(av) && !isNaN(bv)) return payload.ascending ? av - bv : bv - av;
    const as = String(a.cells[sortIndex] && a.cells[sortIndex].value || "");
    const bs = String(b.cells[sortIndex] && b.cells[sortIndex].value || "");
    return payload.ascending ? as.localeCompare(bs) : bs.localeCompare(as);
  });
  const out = new Map(cells);
  rows.forEach(function (row, targetOffset) {
    const targetRow = payload.start_row + targetOffset;
    const dr = targetRow - row.sourceRow;
    row.cells.forEach(function (cell, colOffset) {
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
              finalize();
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
