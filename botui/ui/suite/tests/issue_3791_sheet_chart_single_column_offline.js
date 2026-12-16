#!/usr/bin/env node
"use strict";

/*
 * #3791 — Advanced Chart dropped a single numeric column whose first row was a
 * header, reported “No numeric data”, and still recorded an empty chart.
 *
 * This runs the shipped charting data, SVG and picker modules in the tiny
 * offline DOM:
 *   1. A1:A4 “Revenue, 10, 20, 30” binds one named series [10,20,30]; the
 *      header is not consumed as a category column.
 *   2. A headerless single column still binds every value.
 *   3. A non-origin single column keeps the header label, zero, the negative
 *      value and the decimal.
 *   4. A category column plus two numeric measures still binds as before.
 *   5. A text-only single column disables Apply, announces the validation
 *      error, keeps the dialog and adds no chart.
 *   6. Correcting the range enables Apply without reopening; applying then
 *      creates the chart.
 *   7. An invalid edit never overwrites an existing chart.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3791_sheet_chart_single_column_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = [
  "31_charting_data.js",
  "32_charting_palette.js",
  "33_charting_svg.js",
  "34a_charting_types_cartesian.js",
  "34b_charting_types_hierarchy.js",
  "34c_charting_types_variants.js",
  "35_charting_overlays.js",
  "36_charting_render.js",
  "37_charting_picker.js",
].map((name) => "botui/ui/suite/sheet/js/modules-sheet-advanced/" + name);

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
  check(actual === expected, label, "expected " + JSON.stringify(expected) + ", got " + JSON.stringify(actual));
}

function deep(actual, expected, label) {
  check(JSON.stringify(actual) === JSON.stringify(expected), label,
    "expected " + JSON.stringify(expected) + ", got " + JSON.stringify(actual));
}

function makeEnvironment(rows) {
  const document = createDocument();
  const notifications = [];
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
    document,
    localStorage: { getItem: function () { return null; }, setItem: function () {} },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {} },
    gbT: function (key, fallback) { return fallback == null ? key : fallback; },
    sheetNotify: function (message, error) { notifications.push({ message, error }); },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.__SHEET_INITIAL_ID = "sheet-3791";
  const cells = new Map();
  sandbox.SheetCore = {
    getGrid: function () { return { cells }; },
    wsIndex: function () { return 0; },
    currentSheetId: function () { return "sheet-3791"; },
  };
  vm.createContext(sandbox);
  for (const rel of MODULES) {
    vm.runInContext(read(rel), sandbox, { filename: path.basename(rel) });
  }
  setRows({ sandbox, cells }, rows || {});
  return { sandbox, document, cells, notifications };
}

function setRows(env, rows) {
  const cells = env.cells || env.sandbox.SheetCore.getGrid().cells;
  cells.clear();
  Object.keys(rows).forEach(function (key) {
    cells.set(key, { value: rows[key] });
  });
}

function bind(env, range) {
  return env.sandbox.SheetChartingData.bindRange(range);
}

function hasNumbers(def) {
  return (def.datasets || []).some(function (series) {
    return (series.data || []).some(function (value) { return Number.isFinite(value); });
  });
}

function openPicker(env, source) {
  env.sandbox.SheetChartingPicker.open(source);
  const dialog = env.document.querySelector(".ss-charting-dialog");
  assert(dialog, "the chart picker dialog did not open");
  return {
    dialog,
    range: dialog.querySelector("#ss-charting-range-input"),
    apply: dialog.querySelector(".ss-charting-apply"),
    status: dialog.querySelector(".ss-charting-status"),
    preview: dialog.querySelector(".ss-charting-preview"),
  };
}

function input(ui, value) {
  ui.range.value = value;
  ui.range.dispatchEvent({ type: "input", target: ui.range });
}

function singleColumnHeader() {
  const env = makeEnvironment({ "0,0": "Revenue", "1,0": 10, "2,0": 20, "3,0": 30 });
  const bound = bind(env, "A1:A4");
  equal(bound.series.length, 1, "single column keeps one series");
  equal(bound.series[0].label, "Revenue", "header becomes the series name");
  deep(bound.series[0].data, [10, 20, 30], "header row is excluded from the values");
  deep(bound.labels, ["2", "3", "4"], "remaining rows stay addressable");
}

function headerlessSingleColumn() {
  const env = makeEnvironment({ "0,0": 10, "1,0": 20, "2,0": 30, "3,0": 40 });
  const bound = bind(env, "A1:A4");
  equal(bound.series[0].label, "", "headerless column has no invented label");
  deep(bound.series[0].data, [10, 20, 30, 40], "headerless column binds all values");
}

function nonOriginSingleColumn() {
  const env = makeEnvironment({
    "2,2": "Sales", "3,2": 0, "4,2": -2.5, "5,2": 42,
  });
  const bound = bind(env, "C3:C6");
  equal(bound.series[0].label, "Sales", "non-origin header becomes the series name");
  deep(bound.series[0].data, [0, -2.5, 42], "zero, negative and decimal values survive");
}

function categoryPlusMeasures() {
  const env = makeEnvironment({
    "0,0": "Region", "0,1": "Sales", "0,2": "Cost",
    "1,0": "North", "1,1": 10, "1,2": 5,
    "2,0": "South", "2,1": 20, "2,2": 7,
  });
  const bound = bind(env, "A1:C3");
  deep(bound.labels, ["North", "South"], "category labels stay intact");
  deep(bound.series.map(function (series) { return series.label; }), ["Sales", "Cost"],
    "both measure headers are preserved");
  deep(bound.series[0].data, [10, 20], "first measure values stay bound");
  deep(bound.series[1].data, [5, 7], "second measure values stay bound");
}

function applyDisabledForTextColumn() {
  const env = makeEnvironment({
    "0,0": "Label", "1,0": "Ana", "2,0": "Bob", "3,0": "John",
  });
  const bound = bind(env, "A1:A4");
  check(!hasNumbers({ datasets: bound.series }), "text-only column has no numeric series");
  const ui = openPicker(env, { chart_type: "waterfall", data_range: "A1:A4" });
  equal(ui.apply.disabled, true, "Apply is disabled for a text-only column");
  equal(ui.status.textContent, "No numeric data in the selected range.",
    "the picker states the precise validation error");
  ui.apply.click();
  equal(env.sandbox.SheetCharting.localCharts().length, 0, "Apply adds no chart for text-only data");
  check(ui.dialog.isConnected === true, "a validation failure keeps the dialog");
  check(env.document.activeElement === ui.range, "a validation failure focuses the range control");
  equal(env.notifications.length, 0, "a validation failure announces no success");
}

function correctRangeWithoutReopen() {
  const env = makeEnvironment({
    "0,0": "Label", "1,0": "Ana", "2,0": "Bob", "3,0": "John",
  });
  const ui = openPicker(env, { chart_type: "waterfall", data_range: "A1:A4" });
  equal(ui.apply.disabled, true, "Apply starts disabled");
  setRows(env, { "0,0": "Revenue", "1,0": 10, "2,0": 20, "3,0": 30 });
  input(ui, "A1:A4");
  equal(ui.apply.disabled, false, "correcting the cells enables Apply without reopening");
  equal(ui.preview.innerHTML.indexOf("<svg ") === 0, true, "the preview renders after correction");
  ui.apply.click();
  const charts = env.sandbox.SheetCharting.localCharts();
  equal(charts.length, 1, "Apply adds one local chart");
  equal(charts[0].datasets[0].label, "Revenue", "the added chart keeps the header as its series name");
  deep(charts[0].datasets[0].data, [10, 20, 30], "the added chart keeps the numeric values");
  const svg = env.sandbox.SheetCharting.renderSvg(charts[0], 300, 180);
  check(svg.indexOf(">60<") !== -1, "the waterfall total is 60");
  check(ui.dialog.isConnected === false, "a successful Apply closes the dialog");
  equal(env.notifications.length, 1, "a successful Apply announces the chart");
}

function invalidEditDoesNotOverwrite() {
  const env = makeEnvironment({ "0,0": "Revenue", "1,0": 10, "2,0": 20, "3,0": 30 });
  const existing = env.sandbox.SheetCharting.addLocal({
    id: "local-3791", chart_type: "waterfall", data_range: "A1:A4",
    labels: ["2", "3", "4"],
    datasets: [{ label: "Revenue", data: [10, 20, 30] }],
  });
  const ui = openPicker(env, { id: "local-3791", chart_type: "waterfall", data_range: "A1:A4" });
  equal(ui.apply.disabled, false, "a valid existing chart starts applicable");
  setRows(env, { "0,0": "Label", "1,0": "Ana", "2,0": "Bob", "3,0": "John" });
  input(ui, "A1:A4");
  equal(ui.apply.disabled, true, "the edited text-only range disables Apply");
  ui.apply.click();
  const charts = env.sandbox.SheetCharting.localCharts();
  equal(charts.length, 1, "the existing chart is not duplicated");
  check(charts[0] === existing, "the existing chart object is untouched");
  deep(charts[0].datasets[0].data, [10, 20, 30], "the existing chart data is untouched");
  check(ui.dialog.isConnected === true, "the invalid edit keeps the dialog open");
  equal(env.notifications.length, 0, "the invalid edit announces no success");
}

function run() {
  singleColumnHeader();
  headerlessSingleColumn();
  nonOriginSingleColumn();
  categoryPlusMeasures();
  applyDisabledForTextColumn();
  correctRangeWithoutReopen();
  invalidEditDoesNotOverwrite();
}

try {
  run();
} catch (error) {
  failures.push(error && (error.stack || error.message || String(error)));
  console.error("FAIL harness — " + (error && (error.stack || error.message || String(error))));
}

console.log("\n" + passed + " passed, " + failures.length + " failed");
process.exitCode = failures.length ? 1 : 0;
