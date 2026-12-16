#!/usr/bin/env node
"use strict";

/*
 * #4139 — a formula typed into a cell must leave the browser as a formula, be
 * stored and returned as a formula, and paint its computed value while the
 * formula bar keeps the source. A leading apostrophe is Excel's text escape.
 *
 * Offline only: the real sheet constants, grid, editing and SheetAPI modules
 * run in the tiny DOM. The server half is asserted against the handler source;
 * no server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_4139_sheet_formula_persistence_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = [
  "botui/ui/suite/sheet/js/constants/01_constants.js",
  "botui/ui/suite/sheet/js/constants/02_grid_geometry.js",
  "botui/ui/suite/sheet/js/constants/03_grid_render.js",
  "botui/ui/suite/sheet/js/constants/04_grid_editing.js",
  "botui/ui/suite/sheet/js/constants/05_sheet_api.js",
];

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

async function settle(rounds) {
  for (let i = 0; i < (rounds || 20); i += 1) await Promise.resolve();
}

function makeEnvironment() {
  const document = createDocument();
  const store = Object.create(null);
  const storage = {
    getItem(key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
    setItem(key, value) { store[key] = String(value); },
    removeItem(key) { delete store[key]; },
  };
  const body = document.createElement("div");
  body.id = "window-body-sheet-1";
  document.body.appendChild(body);

  const address = document.createElement("input");
  address.id = "cellAddress";
  body.appendChild(address);
  const formulaInput = document.createElement("input");
  formulaInput.id = "formulaInput";
  body.appendChild(formulaInput);

  const sandbox = {
    console: console,
    document: document,
    localStorage: storage,
    sessionStorage: storage,
    navigator: { language: "en" },
    Promise: Promise,
    JSON: JSON,
    Map: Map,
    Set: Set,
    Date: Date,
    Math: Math,
    gbT: function (_key, fallback) { return fallback; },
    gbLogError: function () {},
    setTimeout: function (fn) { Promise.resolve().then(fn); return 0; },
    clearTimeout: function () {},
    addEventListener: function () {},
    dispatchEvent: function () { return true; },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;

  const calls = [];
  sandbox.fetch = function (url, options) {
    let parsed = null;
    try { parsed = options && options.body ? JSON.parse(options.body) : null; } catch (_) { parsed = null; }
    calls.push({ url: String(url), body: parsed });
    return Promise.resolve({
      ok: true,
      json: function () { return Promise.resolve({ id: "wb1", success: true, seq: calls.length }); },
    });
  };

  vm.createContext(sandbox);
  MODULES.forEach(function (rel) {
    vm.runInContext(read(rel), sandbox, { filename: rel });
  });

  const D = sandbox.SheetDefaults;
  const grid = D.createVirtualGrid();
  grid.windowBody = body;
  grid.bodyInner = document.createElement("div");
  body.appendChild(grid.bodyInner);
  grid.selectionOverlay = document.createElement("div");
  grid.totalRows = 50;
  grid.totalCols = 26;
  grid.viewportHeight = 600;
  grid.viewportWidth = 1000;
  grid.scrollTop = 0;
  grid.scrollLeft = 0;
  grid.scrollArea = { scrollTop: 0, scrollLeft: 0 };
  grid.cells = new Map();
  grid.pool = [];
  grid.usedCount = 0;
  grid.ensureVisible = function () {};
  const rangeRequests = [];
  grid.requestRange = function (after) { rangeRequests.push(after || null); };
  grid.onCellValueChanged = function () {};

  const instance = {
    windowId: "sheet-1",
    body: body,
    sheetId: "wb1",
    loadedSheet: { id: "wb1", worksheets: [{ name: "Sheet1", data: {} }] },
    worksheetIndex: 0,
    grid: grid,
  };
  grid.instance = instance;
  sandbox.__SHEET_INSTANCES__ = { "sheet-1": instance };
  sandbox.__SHEET_ACTIVE_WINDOW_ID__ = "sheet-1";

  return { sandbox, D, grid, instance, calls, rangeRequests, formulaInput, address };
}

function cellNode(grid, row, col) {
  return grid.bodyInner.querySelector('[data-row="' + row + '"][data-col="' + col + '"]');
}

function typeIntoGrid(env, row, col, text) {
  env.grid.usedCount = 0;
  env.grid.renderRow(row);
  const cell = cellNode(env.grid, row, col);
  if (!cell) throw new Error("grid did not create the target cell");
  cell.dataset.origVal = "";
  cell.textContent = text;
  env.grid.editingCell = cell;
  env.grid.onCellBlur({ target: cell });
}

async function main() {
  const handler = read("botserver/crates/botsheet/src/handlers/cell_ops.rs");
  const request = read("botserver/crates/botsheet-core/src/types/requests/cells.rs");

  check(request.indexOf("pub formula: Option<String>") !== -1,
    "the cell request carries the explicit formula field");
  check(request.indexOf("pub text: Option<bool>") !== -1,
    "the cell request carries the forced-text field");
  check(handler.indexOf("normalize_cell_input") !== -1,
    "the handler normalizes input kind before writing");
  check(handler.indexOf("evaluate_typed_in") !== -1 && handler.indexOf("cell.formula = formula") !== -1,
    "the handler evaluates the formula and stores it in cell.formula");
  check(handler.indexOf("CellValue::Text") !== -1,
    "quote-escaped input is stored as text, never evaluated");

  const formulaEnv = makeEnvironment();
  typeIntoGrid(formulaEnv, 0, 2, "=A1+B1");
  await settle();
  check(formulaEnv.calls.length === 1, "typing a formula posts one cell write",
    JSON.stringify(formulaEnv.calls));
  const formulaBody = formulaEnv.calls[0] && formulaEnv.calls[0].body;
  check(formulaBody && formulaBody.value === "=A1+B1",
    "the outgoing value is the formula source, not a display string",
    JSON.stringify(formulaBody));
  check(formulaBody && formulaBody.formula === "=A1+B1",
    "the outgoing payload marks the input as a formula",
    JSON.stringify(formulaBody));
  check(formulaBody && formulaBody.text !== true,
    "a formula is not sent as forced text", JSON.stringify(formulaBody));

  // The server returns/renders the computed value while keeping the formula.
  formulaEnv.grid.cells.set("0,0", { value: "2", typed: { t: "number", v: 2 } });
  formulaEnv.grid.cells.set("0,1", { value: "3", typed: { t: "number", v: 3 } });
  formulaEnv.grid.cells.set("0,2", {
    value: "5",
    typed: { t: "number", v: 5 },
    formula: "=A1+B1",
  });
  formulaEnv.grid.usedCount = 0;
  formulaEnv.grid.renderRow(0);
  const computed = cellNode(formulaEnv.grid, 0, 2);
  check(computed && computed.textContent === "5",
    "the formula cell paints the computed value",
    computed ? computed.textContent : "missing cell");
  check(computed && computed.dataset.formula === "=A1+B1",
    "the computed cell still carries its formula for editing",
    computed ? computed.dataset.formula : "missing cell");
  formulaEnv.grid.selectCell(0, 2);
  check(formulaEnv.address.value === "C1",
    "selecting the formula cell updates the address line", formulaEnv.address.value);
  check(formulaEnv.formulaInput.value === "=A1+B1",
    "the input line shows the formula, not the computed value",
    formulaEnv.formulaInput.value);

  const quoteEnv = makeEnvironment();
  typeIntoGrid(quoteEnv, 0, 3, "'=A1+B1");
  await settle();
  check(quoteEnv.calls.length === 1, "typing quote-prefixed text posts one cell write",
    JSON.stringify(quoteEnv.calls));
  const quoteBody = quoteEnv.calls[0] && quoteEnv.calls[0].body;
  check(quoteBody && quoteBody.value === "=A1+B1",
    "the text escape strips the apostrophe but keeps the literal",
    JSON.stringify(quoteBody));
  check(quoteBody && quoteBody.text === true,
    "the outgoing payload forces literal text", JSON.stringify(quoteBody));
  check(quoteBody && !Object.prototype.hasOwnProperty.call(quoteBody, "formula"),
    "quote-prefixed text is never marked as a formula", JSON.stringify(quoteBody));

  quoteEnv.grid.cells.set("0,3", { value: "=A1+B1", typed: { t: "text", v: "=A1+B1" } });
  quoteEnv.grid.usedCount = 0;
  quoteEnv.grid.renderRow(0);
  const literal = cellNode(quoteEnv.grid, 0, 3);
  check(literal && literal.textContent === "=A1+B1",
    "the escaped text cell shows the literal text", literal ? literal.textContent : "missing cell");
  check(literal && !literal.dataset.formula,
    "the escaped text cell has no formula attached",
    literal ? literal.dataset.formula : "missing cell");

  console.log("\n#4139 formula persistence: " + passed + " passed, " + failed + " failed");
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch(function (error) {
  console.error("FAIL unexpected error — " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
