#!/usr/bin/env node
"use strict";

/*
 * #4214 — offline regression for named series / source-sheet model bindings:
 * range binding exposes header-excluded series refs, sparse live refresh keeps
 * row alignment, transposed options render consistently, and stale stored
 * seriesConfig labels cannot override a re-pointed definition series.
 * Run: node botui/ui/suite/tests/issue_4214_chart_refresh_bindings_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const DATA = path.join(SUITE, "sheet", "js", "modules-sheet-advanced", "31_charting_data.js");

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
function refs(value) {
  return String(value || "").replace(/\$/g, "");
}

const cells = {
  "Sheet1:0,0": "Month", "Sheet1:0,1": "Sales", "Sheet1:0,2": "Cost",
  "Sheet1:1,0": "Jan", "Sheet1:1,1": "-40", "Sheet1:1,2": "5",
  "Sheet1:2,0": "Feb", "Sheet1:2,1": "80", "Sheet1:2,2": "12",
  "Sheet1:3,0": "",
  "Sheet1:4,0": "C", "Sheet1:4,1": "30",
  "Other Sheet:0,0": "Label", "Other Sheet:0,1": "OtherData",
  "Other Sheet:1,0": "x", "Other Sheet:1,1": "900",
  "Other Sheet:2,0": "y", "Other Sheet:2,1": "800"
};
const sheetData = [{}, {}];
Object.keys(cells).forEach(function (key) {
  const split = key.indexOf(":");
  const name = key.slice(0, split), coord = key.slice(split + 1);
  const index = name === "Sheet1" ? 0 : 1;
  sheetData[index][coord] = { value: cells[key] };
});
function readCell(row, col, sheet) {
  const key = (sheet || "Sheet1") + ":" + row + "," + col;
  return Object.prototype.hasOwnProperty.call(cells, key) ? cells[key] : "";
}

const sandbox = {
  console: console,
  sessionStorage: { getItem: function () { return "0"; } },
  window: {
    __LOADED_SHEET: {
      id: "sheet-4214-model",
      worksheets: [
        { name: "Sheet1", data: sheetData[0] },
        { name: "Other Sheet", data: sheetData[1] }
      ]
    },
    SheetCore: { wsIndex: function () { return 0; } }
  }
};
sandbox.window.window = sandbox.window;
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(DATA, "utf8"), sandbox, { filename: "31_charting_data.js" });
const SD = sandbox.window.SheetChartingData;

// bindRange exposes header-excluded, source-sheet-scoped series references.
let bound = SD.bindRange("A1:C3", { header: true, labelColumn: true, readCell: readCell });
check(bound.series.length === 2 && refs(bound.series[0].values_ref) === "B2:B3",
  "contiguous range exposes header-excluded Sales values_ref");
check(refs(bound.series[1].values_ref) === "C2:C3",
  "contiguous range exposes header-excluded Cost values_ref");
check(refs(bound.series[0].name_ref) === "B1" &&
  refs(bound.series[0].categories_ref) === "A2:A3",
  "contiguous range exposes name_ref and categories_ref");

bound = SD.bindRange("'Other Sheet'!A1:B3", { header: true, labelColumn: true, readCell: readCell });
check(bound.series.length === 1 &&
  refs(bound.series[0].values_ref) === "'Other Sheet'!B2:B3",
  "quoted-sheet range preserves source sheet in values_ref");

bound = SD.bindRange("A1:B3,C1:C3", { header: true, labelColumn: true, readCell: readCell });
check(bound.series.length === 2 &&
  refs(bound.series[0].values_ref) === "B2:B3" &&
  refs(bound.series[1].values_ref) === "C2:C3",
  "non-contiguous range exposes both series refs");

// Live refresh reads sparse definitions without collapsing rows.
const sparse = SD.seriesRangeValues("Sheet1!$B$2:$B$5", readCell);
check(JSON.stringify(sparse) === "[-40,80,null,30]",
  "seriesRangeValues preserves blank rows as null (got " + JSON.stringify(sparse) + ")");
const sparseLabels = SD.rangeLabels("'Sheet1'!$A$2:$A$5");
check(JSON.stringify(sparseLabels) === JSON.stringify(["Jan", "Feb", "", "C"]),
  "rangeLabels keeps blank category rows aligned (got " + JSON.stringify(sparseLabels) + ")");

const sparseChart = {
  chart_type: "clustered-column",
  data_range: "Sheet1!$B$2:$B$5",
  label_range: "Sheet1!$A$2:$A$5",
  datasets: [{ label: "Sales", data: [10, 20, 30], color: "" }],
  labels: ["Jan", "Feb", "C"],
  options: {},
  definition: {
    series: [{
      name: "Sales",
      name_ref: "Sheet1!$B$1",
      categories_ref: "Sheet1!$A$2:$A$5",
      values_ref: "Sheet1!$B$2:$B$5",
      values: [10, 20, 30]
    }]
  }
};
const refreshed = SD.model(sparseChart, readCell);
check(JSON.stringify(refreshed.series[0].data) === "[-40,80,null,30]",
  "refreshed definition-backed series keeps null rows (got " + JSON.stringify(refreshed.series[0].data) + ")");
check(refreshed.labels.length === 4 && refreshed.labels[2] === "" && refreshed.labels[3] === "C",
  "refreshed labels stay aligned with sparse values");

// Transposed option survives reload and refresh.
const transposedChart = {
  chart_type: "clustered-column",
  data_range: "Sheet1!A1:C3",
  label_range: "Sheet1!A2:A3",
  datasets: [{ label: "Sales", data: [-40, 80] }, { label: "Cost", data: [5, 12] }],
  labels: ["Jan", "Feb"],
  options: { transposed: true },
  definition: {
    series: [
      { name: "Sales", name_ref: "Sheet1!$B$1", categories_ref: "Sheet1!$A$2:$A$3", values_ref: "Sheet1!$B$2:$B$3", values: [-40, 80] },
      { name: "Cost", name_ref: "Sheet1!$C$1", categories_ref: "Sheet1!$A$2:$A$3", values_ref: "Sheet1!$C$2:$C$3", values: [5, 12] }
    ]
  }
};
const transposed = SD.model(transposedChart, readCell);
check(JSON.stringify(transposed.labels) === '["Sales","Cost"]',
  "transposed definition model uses series names as categories (got " + JSON.stringify(transposed.labels) + ")");
check(transposed.series.length === 2 &&
  JSON.stringify(transposed.series[0].data) === "[-40,5]" &&
  JSON.stringify(transposed.series[1].data) === "[80,12]",
  "transposed definition model swaps rows and columns");

// Stale options.seriesConfig labels do not override a re-pointed definition.
const staleConfig = {
  options: { seriesConfig: [{ label: "Old label", values: "Sheet1!$C$2:$C$3" }] },
  definition: {
    series: [{ name: "Sales", name_ref: "Sheet1!$B$1", categories_ref: "Sheet1!$A$2:$A$3", values_ref: "Sheet1!$B$2:$B$3", values: [-40, 80] }]
  }
};
check(SD.model(staleConfig, readCell).series[0].label === "Sales",
  "stale seriesConfig label is ignored after the series range changes");
const matchingConfig = {
  options: { seriesConfig: [{ label: "Net Sales", values: "Sheet1!$B$2:$B$3" }] },
  definition: staleConfig.definition
};
check(SD.model(matchingConfig, readCell).series[0].label === "Net Sales",
  "matching seriesConfig label still overrides the live header");
const labelOnlyConfig = {
  options: { seriesConfig: [{ label: "Persisted label" }] },
  definition: staleConfig.definition
};
check(SD.model(labelOnlyConfig, readCell).series[0].label === "Persisted label",
  "seriesConfig label without values still persists");

if (failures.length) {
  console.error("#4214 chart refresh binding checks failed: " + failures.length + " (passed " + passed + ")");
  process.exit(1);
}
console.log("#4214 chart refresh binding checks passed: " + passed);
