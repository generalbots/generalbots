"use strict";

// #3743 — a selection in another table (or another column) must never move the
// sort anchor away from the column whose handle was used. Before this guard the
// sort sent no request at all and the table stayed unsorted.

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
    CustomEvent: function (type) { return { type: type }; },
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

function installTwoTableGrid() {
  const cells = makeCellMap({
    "0,0": { value: "Invoice" },
    "0,1": { value: "Amount" },
    "1,0": { value: "A" },
    "1,1": { value: 200 },
    "2,0": { value: "B" },
    "2,1": { value: 100 },
    "3,0": { value: "C" },
    "3,1": { value: 300 },
    "6,4": { value: "Other" },
    "6,5": { value: "Value" },
    "7,4": { value: "X" },
    "7,5": { value: 1 },
    "8,4": { value: "Y" },
    "8,5": { value: 2 },
  });
  const g = {
    cells: cells,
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
    id: "two-tables",
    worksheets: [{
      name: "Two",
      tables: [
        { id: "T1", name: "T1", start_row: 0, start_col: 0, end_row: 3, end_col: 1, has_header_row: true },
        { id: "T2", name: "T2", start_row: 6, start_col: 4, end_row: 8, end_col: 5, has_header_row: true },
      ],
      autofilter: null,
    }],
  };
  return g;
}

function captureSort(selection, sortCol) {
  installTwoTableGrid();
  const calls = [];
  env.window.fetch = function (url, options) {
    calls.push({ url: url, options: options || {} });
    return Promise.resolve({ ok: true, json: function () { return Promise.resolve({ success: true }); } });
  };
  env.window.SheetAPI = { load: function () { return Promise.resolve(null); } };
  env.window.SheetCore.rehydrateGrid = function () {};
  env.window.SheetAdvanced.setRange(selection[0], selection[1], selection[2], selection[3]);
  return env.window.SheetSort.sortRange(sortCol, true).then(function () {
    return calls;
  });
}

function bodyOf(call) {
  return JSON.parse(call.options.body || "{}");
}

function rangeOf(payload) {
  return [payload.start_row, payload.start_col, payload.end_row, payload.end_col];
}

function run() {
  captureSort([6, 4, 7, 5], 1).then(function (calls) {
    assertEqual(calls.length, 1, "selection in another table still sends the sort request");
    if (calls.length) {
      assertEqual(rangeOf(bodyOf(calls[0])), [1, 0, 3, 1],
        "selection in another table cannot move the anchor: table 1 body A2:B4 is sorted");
      assertEqual(bodyOf(calls[0]).sort_col, 1, "the sorted column stays the one whose handle was used");
    }

    // A selection on the sort column but outside the table must keep sorting
    // its own block (the guard must not fall back to the table above it).
    const cells = makeCellMap({
      "0,0": { value: "Invoice" },
      "0,1": { value: "Amount" },
      "1,0": { value: "A" },
      "1,1": { value: 200 },
      "2,0": { value: "B" },
      "2,1": { value: 100 },
      "3,0": { value: "C" },
      "3,1": { value: 300 },
      "4,1": { value: 150 },
      "4,2": { value: 30 },
    });
    installTwoTableGrid();
    env.window.SheetVirtualGrid.cells = cells;
    env.window.SheetCore.setGrid(env.window.SheetVirtualGrid);
    env.window.__LOADED_SHEET.worksheets[0].tables = [
      { id: "T1", name: "T1", start_row: 0, start_col: 0, end_row: 3, end_col: 1, has_header_row: true },
    ];
    const belowCalls = [];
    env.window.fetch = function (url, options) {
      belowCalls.push({ url: url, options: options || {} });
      return Promise.resolve({ ok: true, json: function () { return Promise.resolve({ success: true }); } });
    };
    env.window.SheetAdvanced.setRange(4, 1, 4, 1);
    env.window.SheetSort.sortRange(1, true).then(function () {
      assertEqual(rangeOf(bodyOf(belowCalls[0])), [4, 1, 4, 2],
        "a selection in the sort column below the table still sorts its own block");
      finalize();
    });
  });
}

function finalize() {
  console.log("\nSheet sort selection scope: " + passed + " passed, " + failed + " failed");
  process.exit(failed ? 1 : 0);
}

run();
