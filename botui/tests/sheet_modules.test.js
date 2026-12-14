"use strict";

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
    select: function () {},
    value: "",
  };
  const sandbox = {
    window: {},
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
    fetch: function () { return Promise.resolve({ ok: true, json: function () { return Promise.resolve({}); }, text: function () { return Promise.resolve(""); }, blob: function () { return Promise.resolve({}); } }); },
    gbCopyText: function (text) {
      sandbox.__gbClipboard = text;
      return Promise.resolve();
    },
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
    parseInt: parseInt,
    parseFloat: parseFloat,
  };
  sandbox.window = sandbox;
  sandbox.dispatchEvent = function () {};
  sandbox.addEventListener = function () {};
  sandbox.globalThis = sandbox;
  const ctx = vm.createContext(sandbox);
  ["00_registry.js", "01_core_a.js", "01_core_b.js", "02_conditional.js", "03_charts.js", "04_undo.js", "05_clipboard.js", "07_conditional_render.js", "10_i18n.js", "14_widths_a.js", "14_widths_b.js", "15_freeze.js", "17_filter.js", "18_charts.js", "19_notes.js", "20_select.js"].forEach(function (f) {
    const code = fs.readFileSync(path.join(MODULES, f), "utf8");
    vm.runInContext(code, ctx, { filename: f });
  });
  return sandbox;
}


const env = loadModules();

assertEqual(env.window.SheetCore.colName(0), "A", "colName(0)=A");
assertEqual(env.window.SheetCore.colName(25), "Z", "colName(25)=Z");
assertEqual(env.window.SheetCore.colName(26), "AA", "colName(26)=AA");

env.window.SheetAdvanced.setRange(0, 0, 0, 0);
const g = {
  cells: makeCellMap({
    "0,0": { value: "1", formula: null },
    "0,1": { value: "2", formula: null },
  }),
  totalRows: 1000,
  totalCols: 26,
  lastRenderedRange: null,
  requestRange: function () {},
  selectCell: function () {},
};
env.window.SheetVirtualGrid = g;
env.window.SheetCore.setGrid(g);
env.window.SheetAPI = { updateCell: function (ref, v) { return Promise.resolve({ success: true }); }, load: function () { return Promise.resolve(null); } };

g.cells.set("1,0", { value: "2" });
g.cells.set("2,0", { value: "", style: { font_weight: "bold" }, format: "0.00", note: "keep" });
env.window.SheetAdvanced.setRange(0, 0, 1, 0);  
env.window.SheetCore.applyFill(4, 0).then(function () {  
  const a3 = g.cells.get("2,0");
  const a4 = g.cells.get("3,0");
  const a5 = g.cells.get("4,0");
  assertEqual(a3 && a3.value, "3", "fill A3 = 3 (series)");
  assertEqual(a4 && a4.value, "4", "fill A4 = 4 (series)");
  assertEqual(a5 && a5.value, "5", "fill A5 = 5 (series)");
  assertEqual(a3 && a3.style, { font_weight: "bold" }, "fill keeps A3 style");
  assertEqual(a3 && a3.format, "0.00", "fill keeps A3 number format");
  assertEqual(a3 && a3.note, "keep", "fill keeps A3 note");
  const view = env.window.SheetClipboard.previewFill(4, 0, "series");
  assertEqual(view.sample.map(function (cell) { return cell.value; }), ["3", "4", "5"], "fill preview carries series values");
  assertTrue(env.window.SheetClipboard.describeFillPreview("series", view).indexOf("3, 4, 5") !== -1, "fill preview names the values it will write");
  runClipboard();
});

function runClipboard() {
  g.cells = makeCellMap({
    "0,0": { value: "a", formula: null },
    "0,1": { value: "b", formula: null },
    "1,0": { value: "c", formula: null },
    "1,1": { value: "d", formula: null },
  });
  env.window.SheetAdvanced.setRange(0, 0, 1, 1);
  env.window.__gbClipboard = null;
  env.window.navigator.clipboard = { writeText: function (t) { env.window.__gbClipboard = t; return Promise.resolve(); } };
  env.window.SheetClipboard.copy().then(function () {
    assertEqual(env.window.__gbClipboard, "a\tb\nc\td", "clipboard TSV for A1:B2");
    runValidation();
  });
}

function runValidation() {
  function validationValue(rule, v) {
    const sheet = { worksheets: [{ validations: { "0,0": rule } }] };
    env.window.__LOADED_SHEET = sheet;
    const res = env.window.SheetCore.validateEdit(0, 0, v);
    return res.valid;
  }
  assertTrue(validationValue({ validation_type: "number", allowed_values: null }, "12.5"), "number validation accepts 12.5");
  assertTrue(!validationValue({ validation_type: "number", allowed_values: null }, "abc"), "number validation rejects abc");
  assertTrue(validationValue({ validation_type: "list", allowed_values: ["Red", "Green"] }, "Red"), "list validation accepts Red");
  assertTrue(!validationValue({ validation_type: "list", allowed_values: ["Red", "Green"] }, "Blue"), "list validation rejects Blue");
  assertTrue(!validationValue({ validation_type: "integer", allowed_values: null }, "1.5"), "integer validation rejects 1.5");
  runWidths();
}

function runWidths() {
  const sheet = { worksheets: [{ column_widths: { "0": 120, "1": 80 }, row_heights: { "0": 30 }, validations: {} }] };
  env.window.__LOADED_SHEET = sheet;
  env.window.SheetCore.rehydrateGrid = function () {};
  const widthGrid = {
    totalCols: 26,
    totalRows: 100,
    cells: new Map(),
    bodyInner: { style: {}, appendChild: function () {}, lastChild: { style: {} }, querySelector: function () { return null; }, getBoundingClientRect: function () { return { left: 0, top: 0 }; } },
    headerRow: { appendChild: function () {}, querySelectorAll: function () { return []; }, style: {} },
    headerColPool: [],
    getOrCreateNode: function () { return { style: {} }; },
    cellsMap: {},
    render: function () {},
    renderHeaders: function () {},
    renderRow: function () {},
    applyCellStyle: function () {},
    editingCell: null,
    requestRange: function () {},
    lastRenderedRange: null,
  };
  env.window.SheetVirtualGrid = widthGrid;
  env.window.SheetCore.setGrid(widthGrid);
  env.window.SheetCore.refreshWidths();
  assertEqual(env.window.SheetCore.colWidth(0), 845, "colWidth(0): 120 OOXML chars -> 845px");
  assertEqual(env.window.SheetCore.colWidth(1), 565, "colWidth(1): 80 OOXML chars -> 565px");
  assertEqual(env.window.SheetCore.colWidth(2), 96, "colWidth(2) = 96 (default)");
  assertEqual(env.window.SheetCore.rowHeight(0), 40, "rowHeight(0): 30 OOXML points -> 40px");
  assertEqual(env.window.SheetCore.rowHeight(1), 24, "rowHeight(1) = 24 (default)");
  assertEqual(env.window.SheetCore.colX(2), 48 + 845 + 565, "colX(2) sums converted widths (1458)");
  assertEqual(env.window.SheetWidths.colPxToChars(845), 120, "colPxToChars(845) persists 120 chars");
  assertEqual(env.window.SheetWidths.rowPxToPoints(40), 30, "rowPxToPoints(40) persists 30 points");
  runFreeze();
}

function runFreeze() {
  env.window.__LOADED_SHEET = { worksheets: [{ frozen_rows: 1, frozen_cols: 0, validations: {} }] };
  const f = env.window.SheetFreeze.getFrozen();
  assertEqual(f.rows, 1, "frozen.rows = 1");
  assertEqual(f.cols, 0, "frozen.cols = 0");
  runFilters();
}

function runFilters() {
  const mf = env.window.SheetFilter.matchesFilter;
  assertTrue(mf("", null), "matchesFilter noop is safe");
  assertTrue(mf("Red", { values: ["Red", "Green"] }), "list filter accepts Red");
  assertTrue(!mf("Blue", { values: ["Red", "Green"] }), "list filter rejects Blue");
  assertTrue(mf("5", { condition: ">3" }), "numeric >3 accepts 5");
  assertTrue(!mf("2", { condition: ">3" }), "numeric >3 rejects 2");
  assertTrue(mf("10", { condition: ">=5", value2: "20" }), ">=5 accepts 10");
  assertTrue(mf("Shipping", { condition: "contains:Ship" }), "contains matches Shipping");
  assertTrue(!mf("Billing", { condition: "contains:Ship" }), "contains rejects Billing");
  assertTrue(!mf("1.5", { condition: ">=5" }), ">=5 rejects 1.5");
  assertTrue(mf("7", { value1: "5", value2: "10" }), "range value1/value2 accepts 7");
  assertTrue(!mf("12", { value1: "5", value2: "10" }), "range value1/value2 rejects 12");
  assertTrue(mf("banana", { condition: "=banana" }), "text equality =banana accepts");
  assertTrue(!mf("apple", { condition: "=banana" }), "text equality =banana rejects apple");
  runFormulaFill();
}

function runFormulaFill() {
  env.window.SheetAPI = { updateCell: function (ref, v) { return Promise.resolve({ success: true }); }, load: function () { return Promise.resolve(null); } };
  const g2 = {
    cells: makeCellMap({ "0,0": { value: "10", formula: null }, "0,1": { value: "5", formula: null } }),
    totalRows: 1000,
    totalCols: 26,
    lastRenderedRange: null,
    requestRange: function () {},
    selectCell: function () {},
  };
  env.window.SheetVirtualGrid = g2;
  env.window.SheetCore.setGrid(g2);
  g2.cells.set("0,0", { value: "", formula: "=A2+B2" });
  g2.cells.set("1,0", { value: "1" });
  g2.cells.set("1,1", { value: "2" });
  env.window.SheetAdvanced.setRange(0, 0, 0, 0);
  env.window.SheetCore.applyFill(0, 1).then(function () {  
    const b1 = g2.cells.get("0,1");
    assertEqual(b1 && b1.formula, "=B2+C2", "fill right shifts relative refs A2->B2, B2->C2");
    g2.cells.set("0,0", { value: "", formula: "=$A$2+B2" });
    g2.cells.set("1,0", { value: "1" });
    g2.cells.set("1,1", { value: "2" });
    env.window.SheetAdvanced.setRange(0, 0, 0, 0);
    env.window.SheetCore.applyFill(2, 0).then(function () {
      const a2 = g2.cells.get("1,0");
      const a3 = g2.cells.get("2,0");
      assertEqual(a2 && a2.formula, "=$A$2+B3", "fill down keeps $A$2 anchor, shifts B2->B3");
      assertEqual(a3 && a3.formula, "=$A$2+B4", "fill down second row shifts B3->B4");
      runPasteI18n();
    });
  });
}

function runPasteI18n() {
  env.window.SheetAPI = { updateCell: function () { return Promise.resolve({ success: true }); }, load: function () { return Promise.resolve(null); } };
  const g3 = {
    cells: new Map(),
    totalRows: 1000,
    totalCols: 26,
    lastRenderedRange: null,
    requestRange: function () {},
    selectCell: function () {},
  };
  env.window.SheetVirtualGrid = g3;
  env.window.SheetCore.setGrid(g3);
  env.window.SheetAdvanced.setRange(0, 0, 0, 0);
  env.window.navigator.clipboard = { readText: function () { return Promise.resolve("p\tq\nr\ts"); } };
  env.window.SheetCore.pasteToSelection().then(function () {
    assertEqual(g3.cells.get("0,0").value, "p", "paste A1=p");
    assertEqual(g3.cells.get("0,1").value, "q", "paste B1=q");
    assertEqual(g3.cells.get("1,0").value, "r", "paste A2=r");
    assertEqual(g3.cells.get("1,1").value, "s", "paste B2=s");
    const I = env.window.SheetI18n;
    assertTrue(!!I && typeof I.t === "function", "SheetI18n.t exposed");
    assertEqual(I.t("missing.key.xyz"), "missing.key.xyz", "i18n falls back to key when unloaded");
    runUndo();
  });
}

function runUndo() {
  const g4 = {
    cells: new Map([["0,0", { value: "old" }]]),
    totalRows: 1000,
    totalCols: 26,
    lastRenderedRange: null,
    requestRange: function () {},
    selectCell: function () {},
  };
  env.window.SheetVirtualGrid = g4;
  env.window.SheetCore.setGrid(g4);
  const U = env.window.SheetUndo;
  U.beforeBulk("Edit", ["0,0"]);
  g4.cells.set("0,0", { value: "new" });
  U.recordBulk();
  assertTrue(U.canUndo(), "canUndo true after edit");
  U.undo();
  assertEqual(g4.cells.get("0,0").value, "old", "undo restores old value");
  assertTrue(U.canRedo(), "canRedo true after undo");
  U.redo();
  assertEqual(g4.cells.get("0,0").value, "new", "redo re-applies new value");
  runNotes();
}

function runNotes() {
  assertTrue(!!env.window.SheetNotes && typeof env.window.SheetNotes.addNote === "function", "SheetNotes.addNote exposed");
  assertTrue(typeof env.window.SheetNotes.clearNote === "function", "SheetNotes.clearNote exposed");
  runSelect();
}

function runSelect() {
  const g5 = {
    cells: new Map(),
    totalRows: 100,
    totalCols: 26,
    lastRenderedRange: null,
    requestRange: function () {},
    selectCell: function () {},
  };
  env.window.SheetVirtualGrid = g5;
  env.window.SheetCore.setGrid(g5);
  let captured = null;
  const orig = env.window.SheetAdvanced.setRange;
  env.window.SheetAdvanced.setRange = function (r1, c1, r2, c2) { captured = { r1: r1, c1: c1, r2: r2, c2: c2 }; };
  env.window.SheetCore.selectColumn(3);
  assertEqual(captured.c1, 3, "selectColumn starts at col 3");
  assertEqual(captured.c2, 3, "selectColumn spans to same col (full column)");
  assertEqual(captured.r1, 0, "selectColumn starts at row 0");
  assertEqual(captured.r2, 99, "selectColumn spans to last row");
  env.window.SheetCore.selectRow(5);
  assertEqual(captured.r1, 5, "selectRow starts at row 5");
  assertEqual(captured.r2, 5, "selectRow ends at row 5");
  env.window.SheetAdvanced.setRange = orig;
  runCharts();
}

function runCharts() {
  env.window.__LOADED_SHEET = { worksheets: [{ charts: [{ id: "c1", chart_type: "bar", title: "Sales", labels: ["A", "B"], datasets: [{ label: "S1", data: [1, 3], color: "#3b82f6" }] }], validations: {} }] };
  const C = env.window.SheetChartsRender;
  assertTrue(typeof C === "object" && C !== null, "SheetChartsRender exposed");
  assertTrue(C.renderAll !== undefined, "renderAll exposed");
  runMultiRange();
}

function runMultiRange() {
  const SA = env.window.SheetAdvanced;
  assertTrue(typeof SA === "object" && SA !== null, "SheetAdvanced exposed");
  assertTrue(SA.getRanges !== undefined, "getRanges exposed");
  assertTrue(SA.addRange !== undefined, "addRange exposed");
  SA.addRange(1, 1, 3, 3);
  SA.addRange(5, 0, 5, 2);
  assertEqual(SA.getRanges().length, 2, "two ranges accumulate");
  assertEqual(SA.getRanges()[0].startRow, 1, "first range startRow");
  assertEqual(SA.getRanges()[1].endCol, 2, "second range endCol");
  SA.addRange(1, 1, 3, 3);
  assertEqual(SA.getRanges().length, 1, "adding same range toggles it off");
  SA.addRange(9, 9, 10, 10);
  assertEqual(SA.getRanges().length, 2, "re-added range accumulates again");
  SA.clearSelection();
  assertEqual(SA.getRanges().length, 0, "clearSelection clears multi-ranges");
  runWidthsResize();
}

function runWidthsResize() {
  const W = env.window.SheetWidths;
  assertTrue(typeof W === "object" && W !== null, "SheetWidths exposed");
  assertTrue(W.resizeColumn !== undefined, "resizeColumn exposed");
  assertTrue(W.resizeRow !== undefined, "resizeRow exposed");
  const g6 = {
    totalRows: 100,
    totalCols: 26,
    cells: makeCellMap({}),
    bodyInner: { style: {}, appendChild: function () {}, addEventListener: function () {} },
    headerRow: { style: {}, appendChild: function () {}, addEventListener: function () {}, children: [] },
    root: null,
    render: function () {},
    lastRenderedRange: null,
  };
  env.window.SheetVirtualGrid = g6;
  env.window.SheetCore.setGrid(g6);
  W.resizeColumn(2, 200);
  assertEqual(W.colWidth(2), 200, "resizeColumn updates local width");
  W.resizeRow(3, 45);
  assertEqual(W.rowHeight(3), 45, "resizeRow updates local height");
  runVirtualCols();
}

function runVirtualCols() {
  const compute = env.window.SheetCore && env.window.SheetCore.computeVisibleColRange;
  assertTrue(typeof compute === "function", "computeVisibleColRange exposed");

  const spec = function (scrollLeft, viewportWidth) {
    return {
      scrollLeft: scrollLeft,
      viewportWidth: viewportWidth,
      totalCols: 16384,
      colXOf: function (c) { return 48 + c * 96; },
      colWidthOf: function () { return 96; },
    };
  };

  let range = compute(spec(0, 1000));
  assertEqual(range.start, 0, "virtual start 0 at scrollLeft 0");
  assertEqual(range.end - range.start <= 14, true, "virtual window fits viewport (1000px/96px)");

  range = compute(spec(48 + 10000 * 96, 1000));
  assertEqual(range.start > 9900, true, "virtual start follows scrollLeft");
  assertEqual(range.end > range.start, true, "virtual end after start");
  assertEqual(range.start < range.end && range.end <= 16384, true, "virtual window within 16384 cols");
  finalize();
}

function finalize() {
  console.log("\nSheet modules: " + passed + " passed, " + failed + " failed");
  process.exit(failed ? 1 : 0);
}
