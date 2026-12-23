#!/usr/bin/env node
"use strict";

/*
 * #4214 — offline regression for Sheets chart range binding and the chart
 * data pane controls. No server/browser/cargo.
 * Run: node botui/ui/suite/tests/issue_4214_chart_data_pane_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const DATA = path.join(SUITE, "sheet", "js", "modules-sheet-advanced", "31_charting_data.js");
const PICKER = path.join(SUITE, "sheet", "js", "modules-sheet-advanced", "37_charting_picker.js");
const RENDER = path.join(SUITE, "sheet", "js", "modules-sheet-advanced", "36_charting_render.js");

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) {
    passed += 1;
    return;
  }
  failures.push(label);
  console.error("FAIL " + label);
}

const dataSource = fs.readFileSync(DATA, "utf8");
const picker = fs.readFileSync(PICKER, "utf8");
const render = fs.readFileSync(RENDER, "utf8");

// --- UI controls for the chart data pane ----------------------------------
[
  ["sheet picker", "ss-charting-sheet-select"],
  ["category/X range", "ss-charting-category-range"],
  ["header toggle", "ss-charting-header-toggle"],
  ["label-column toggle", "ss-charting-label-col-toggle"],
  ["switch rows/columns", "ss-charting-transpose"],
  ["series list", "ss-charting-series-list"],
  ["add series", "ss-charting-add-series"],
  ["series label input", "ss-charting-series-label-"],
  ["series values range", "ss-charting-series-values-"],
  ["series reorder", "data-direction"],
  ["series remove", "data-remove"],
  ["names/values preview", "ss-charting-data-preview"],
  ["range highlight", "ss-charting-range-badge"],
  ["legend control", "ss-charting-legend-select"],
  ["data labels", "ss-charting-data-labels"],
  ["X axis title", "ss-charting-x-title"],
  ["Y axis title", "ss-charting-y-title"],
  ["number format", "ss-charting-number-format"],
  ["missing values", "ss-charting-missing-select"],
  ["local-only warning", "sheet-charting-backing-local"],
  ["workbook-backed warning", "sheet-charting-backing-workbook"]
].forEach(function (pair) {
  check(picker.indexOf(pair[1]) !== -1, "picker has " + pair[0] + " (" + pair[1] + ")");
});
check(picker.indexOf("transposeBound") !== -1 &&
  picker.indexOf("seriesRangeValues") !== -1 &&
  picker.indexOf("seriesDirty") !== -1,
  "picker resolves live series/category ranges and transposes rows/columns");
check(render.indexOf("sheet-charting-local-only") !== -1 &&
  render.indexOf("ss-charting-table-toggle") !== -1,
  "rendered local chart exposes local-only badge and data table toggle");

// --- runtime range binding: header/label toggles, quoted and non-contiguous
const cells = {};
function put(ws, r, c, value) { cells[ws + ":" + r + "," + c] = String(value); }
[["Month", "Sales", "Cost"], ["Jan", -40, 5], ["Feb", 80, 12]].forEach(function (row, r) {
  row.forEach(function (value, c) { put("Sheet1", r, c, value); });
});
[["Cat", "OtherVal"], ["A", 900], ["B", 800]].forEach(function (row, r) {
  row.forEach(function (value, c) { put("Other Sheet", r, c, value); });
});
function readCell(r, c, sheet) {
  return cells[(sheet || "Sheet1") + ":" + r + "," + c] || "";
}

const sandbox = {
  console: console,
  sessionStorage: { getItem: function () { return "0"; } },
  window: {
    __LOADED_SHEET: {
      id: "test-sheet",
      worksheets: [
        { name: "Sheet1", data: {} },
        { name: "Other Sheet", data: {} }
      ]
    },
    SheetCore: { wsIndex: function () { return 0; } }
  }
};
sandbox.window.window = sandbox.window;
vm.createContext(sandbox);
vm.runInContext(dataSource, sandbox, { filename: "31_charting_data.js" });
const SD = sandbox.window.SheetChartingData;

let bound = SD.bindRange("A1:C3", { header: true, labelColumn: true, readCell: readCell });
check(bound.labels.join(",") === "Jan,Feb", "A1:C3 labels resolve to Jan,Feb");
check(bound.series.length === 2 && bound.series[0].label === "Sales" && bound.series[0].data.join(",") === "-40,80",
  "A1:C3 binds named Sales series");
check(bound.series[1].label === "Cost" && bound.series[1].data.join(",") === "5,12",
  "A1:C3 binds named Cost series");

bound = SD.bindRange("A1:C3", { header: false, labelColumn: true, readCell: readCell });
check(bound.labels.length === 3 && bound.labels[0] === "Month", "header off treats the first row as data/labels");

bound = SD.bindRange("A1:C3", { header: true, labelColumn: false, readCell: readCell });
check(bound.series.length === 3 && bound.series[0].label === "Month",
  "label column off binds the first column as a series");

bound = SD.bindRange("A1:B3,C1:C3", { header: true, labelColumn: true, readCell: readCell });
check(bound.series.length === 2 && bound.series[0].data.join(",") === "-40,80" && bound.series[1].data.join(",") === "5,12",
  "non-contiguous columns bind both series");

bound = SD.bindRange("'Other Sheet'!A1:B3", { header: true, labelColumn: true, readCell: readCell });
check(bound.series.length === 1 && bound.series[0].label === "OtherVal" && bound.series[0].data.join(",") === "900,800",
  "quoted sheet name resolves Other Sheet values");
check(bound.labels.join(",") === "A,B", "quoted sheet name resolves Other Sheet labels");

if (failures.length) {
  console.error("#4214 offline checks failed: " + failures.length + " (passed " + passed + ")");
  process.exit(1);
}
console.log("#4214 offline checks passed: " + passed);
