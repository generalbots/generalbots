#!/usr/bin/env node
"use strict";

/*
 * #4211 / #4214 — Sheets charts offline regression.
 *   - quoted sheet names and non-contiguous ranges resolve against the named
 *     worksheet instead of the active grid;
 *   - series metadata and live values survive edits/refreshes and stale cached
 *     datasets recompute from the source cells;
 *   - the chart form keeps its labels, localized retry/error state and a
 *     series preview, and the handler resolves live sheet ids rather than 404.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4211_4214_sheet_chart_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const DATA = "botui/ui/suite/sheet/js/modules-sheet-advanced/31_charting_data.js";
const CHARTS = "botui/ui/suite/sheet/js/modules-sheet-advanced/03_charts.js";
const TOOLBAR = "botserver/crates/botsheet/src/ui_fragments/toolbar.rs";
const CSS = "botui/ui/suite/sheet/css/10_charting.css";
const HANDLERS = "botserver/crates/botsheet/src/handlers/data_ops/charts.rs";

let passed = 0;
const failures = [];

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + label);
    return;
  }
  failures.push(label + (detail ? " — " + detail : ""));
  console.error("FAIL " + label + (detail ? " — " + detail : ""));
}

function equal(actual, expected, label) {
  check(actual === expected, label,
    "expected " + JSON.stringify(expected) + ", got " + JSON.stringify(actual));
}

function deep(actual, expected, label) {
  check(JSON.stringify(actual) === JSON.stringify(expected), label,
    "expected " + JSON.stringify(expected) + ", got " + JSON.stringify(actual));
}

function makeEnvironment() {
  const activeCells = new Map();
  const otherCells = new Map([
    ["0,0", 900], ["1,0", 800], ["0,1", 5], ["1,1", 6],
  ]);
  const sandbox = {
    console,
    JSON,
    Date,
    Math,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    Promise,
    Map,
    Set,
    parseInt,
    parseFloat,
    isNaN,
    setTimeout: function () { return 0; },
    clearTimeout: function () {},
    sessionStorage: { getItem: function () { return "0"; }, setItem: function () {} },
    document: {
      readyState: "complete",
      addEventListener: function () {},
      getElementById: function () { return null; },
      querySelector: function () { return null; },
      createElement: function () { return { style: {}, setAttribute: function () {}, appendChild: function () {} }; },
    },
    SheetCore: {
      getGrid: function () { return { cells: activeCells }; },
      wsIndex: function () { return 0; },
      currentSheetId: function () { return "sheet-4211"; },
    },
    __SHEET_INITIAL_ID: "sheet-4211",
    __LOADED_SHEET: {
      id: "sheet-4211",
      worksheets: [
        { name: "Active", data: {}, cells: activeCells },
        { name: "Other Sheet", data: {}, cells: otherCells },
      ],
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(DATA), sandbox, { filename: "31_charting_data.js" });
  return { sandbox, activeCells, otherCells };
}

function dataTests() {
  const env = makeEnvironment();
  const data = env.sandbox.SheetChartingData;
  env.activeCells.set("0,0", 10);
  env.activeCells.set("1,0", 20);

  const quoted = data.parseRange("'Other Sheet'!$A$1:$B$2");
  equal(quoted.sheet, "Other Sheet", "quoted sheet name is unquoted");
  deep(quoted.start, { row: 0, col: 0 }, "quoted range start");
  deep(quoted.end, { row: 1, col: 1 }, "quoted range end");

  const other = data.bindRange("'Other Sheet'!A1:B2");
  deep(other.series[0].data, [900, 800], "named sheet series reads Other, not active grid");
  deep(other.series[1].data, [5, 6], "second named sheet series resolves");

  const union = data.bindRange("'Other Sheet'!A1:A2,'Other Sheet'!B1:B2");
  equal(union.series.length, 2, "non-contiguous range yields both series");
  deep(union.series[0].data, [900, 800], "first non-contiguous area");
  deep(union.series[1].data, [5, 6], "second non-contiguous area");

  const def = {
    chart_type: "bar",
    data_range: "A1:A2",
    datasets: [{ label: "Sales", data: [10, 20] }],
    labels: ["Jan", "Feb"],
  };
  env.activeCells.set("0,0", -40);
  const refreshed = data.model(def);
  deep(refreshed.series[0].data, [-40, 20], "cached dataset recomputes from changed source cell");
  equal(refreshed.series[0].label, "Sales", "series name is preserved on refresh");

  const bound = {
    chart_type: "line",
    data_range: "A1:A2",
    datasets: [
      { label: "Sales", color: "#111111", data: [-40] },
      { label: "Cost", color: "#222222", data: [5] },
    ],
    definition: {
      series: [
        { name: "Sales", values_ref: "Active!A1:A2", categories_ref: "Active!B1:B2", values: [-40], categories: ["Jan", "Feb"] },
        { name: "Cost", values_ref: "'Other Sheet'!A1:A2", categories_ref: "Active!B1:B2", values: [5], categories: ["Jan", "Feb"] },
      ],
    },
  };
  const fromDef = data.model(bound);
  deep(fromDef.series[0].data, [-40, 20], "definition series reads live active values");
  deep(fromDef.series[1].data, [900, 800], "definition series keeps its other-sheet binding");
  deep(fromDef.series.map(function (s) { return s.label; }), ["Sales", "Cost"], "definition names preserved");
}

function staticTests() {
  const toolbar = read(TOOLBAR);
  const css = read(CSS);
  const charts = read(CHARTS);
  const handlers = read(HANDLERS);

  check(toolbar.indexOf("gb-chart-form") !== -1 && toolbar.indexOf("gb-chart-field") !== -1,
    "chart form uses theme-aware field classes");
  check(toolbar.indexOf("data-chart-preview") !== -1 && toolbar.indexOf("data-chart-retry") !== -1,
    "chart form ships preview and retry regions");
  check(toolbar.indexOf("form.chart.label_range") !== -1 && toolbar.indexOf("form.chart.error") !== -1,
    "chart form labels and errors are localized");
  check(toolbar.indexOf("hx-on::after-request") !== -1 && toolbar.indexOf("gbSheetChartFormAfterRequest") !== -1,
    "chart form keeps failure state through the request helper");

  check(css.indexOf("#chart-modal .ss-modal-content") !== -1 && css.indexOf("--sheet-fg") !== -1,
    "chart modal overrides the fixed dark shell with theme tokens");
  check(css.indexOf(".gb-chart-field input:focus-visible") !== -1,
    "chart form controls keep a keyboard focus ring");

  check(charts.indexOf("function sheetId()") !== -1 && charts.indexOf("currentSheetId") !== -1,
    "chart JS resolves the live workbook binding");
  check(charts.indexOf("function chartFormAfterRequest") !== -1 && charts.indexOf("formIsStale") !== -1,
    "chart JS handles stale context and failed requests");
  check(charts.indexOf("data-chart-preview") !== -1 && charts.indexOf("bindRange(range)") !== -1,
    "chart form previews series before submit");
  check(charts.indexOf("__SHEET_INITIAL_ID || \"current\"") === -1,
    "chart creation no longer falls back to a stale initial id");

  check(handlers.indexOf("resolve_sheet_id") !== -1 && handlers.indexOf("load_chart_session") !== -1,
    "chart handlers resolve live workbook ids and explicit permissions");
  check(handlers.indexOf("StatusCode::FORBIDDEN") !== -1 && handlers.indexOf("StatusCode::NOT_FOUND") !== -1,
    "chart handlers map permissions and missing workbooks distinctly");
  check(handlers.indexOf("apply_definition_edit") !== -1 && handlers.indexOf("data_changed") !== -1,
    "chart update preserves bindings and skips re-resolution for title-only edits");
}

function run() {
  dataTests();
  staticTests();
  console.log("\n" + passed + " passed, " + failures.length + " failed");
  if (failures.length) {
    failures.forEach(function (failure) { console.error(" - " + failure); });
    process.exitCode = 1;
  }
}

run();
