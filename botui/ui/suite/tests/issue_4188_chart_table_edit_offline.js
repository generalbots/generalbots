#!/usr/bin/env node
"use strict";

/* #4188 — offline regression for imported chart/table editing and persistence.
 * Run: node botui/ui/suite/tests/issue_4188_chart_table_edit_offline.js */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const MODULES = path.join(SUITE, "slides", "modules");
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function read(name) { return fs.readFileSync(path.join(MODULES, name), "utf8"); }

const state = read("40_stm_state.js");
const tableModel = read("41_stm_table_model.js");
const tableEditor = read("42_stm_table_editor.js");
const undo = read("09_undo.js");
const chartEditor = read("82_charts_editor.js");
const chartInit = read("85_charts_init.js");

const sandbox = {
  console: console,
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  JSON: JSON,
  Object: Object,
  Array: Array,
  String: String,
  Number: Number,
  Math: Math,
  Promise: Promise,
  Date: Date,
  document: {
    cookie: "csrf_token=csrf-4188-token",
    readyState: "complete",
    addEventListener: function () {},
    getElementById: function () { return null; },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; }
  },
  localStorage: { getItem: function () { return null; }, setItem: function () {} }
};
sandbox.window = sandbox;
vm.createContext(sandbox);
vm.runInContext(state, sandbox, { filename: "40_stm_state.js" });
vm.runInContext(tableModel, sandbox, { filename: "41_stm_table_model.js" });
vm.runInContext(tableEditor, sandbox, { filename: "42_stm_table_editor.js" });

const STM = sandbox.SlidesTableMedia;
check(!!STM, "SlidesTableMedia loaded");
const headers = STM.authHeaders(true);
check(headers["X-CSRF-Token"] === "csrf-4188-token",
  "table/media requests include the csrf_token cookie fallback");
const payload = STM.modelTablePayload({
  cols: 2,
  grid: [
    [{ text: "Sales", colspan: 1, rowspan: 1 }, { text: "", colspan: 1, rowspan: 1 }],
    [{ text: "9", colspan: 1, rowspan: 1 }, { text: "", colspan: 1, rowspan: 1 }]
  ]
}, { content: { table_data: { col_widths: [108, 108], row_heights: [72, 72] } } });
check(payload.rows === 2 && payload.cols === 2, "table payload keeps the 2x2 grid dimensions");
check(payload.cells[0][0].content === "Sales" && payload.cells[1][0].content === "9",
  "changed table cell value 9 is carried in table_data.cells");
check(payload.col_widths.length === 2 && payload.row_heights.length === 2,
  "authored column/row sizes are preserved on table update");
check(/element\/update/.test(tableEditor) && /table_data/.test(tableEditor) &&
  /element:\s*updated/.test(tableEditor),
  "table edits persist the full element through /api/slides/element/update");
check(/tableRender\(table,\s*state\.model,\s*state\.options\)/.test(tableEditor) &&
  /data-stm-r/.test(tableEditor),
  "imported plain tables are rendered into editable stm-table cells");
check(/recordElementChange/.test(tableEditor) && /recordElementChange/.test(undo) &&
  /action\.type === "element"/.test(undo),
  "table/chart model edits enter Slides undo/redo as element snapshots");

// Chart model conversion (82_charts_editor.js) with the small chart core.
const chartSandbox = {
  console: console,
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  JSON: JSON,
  Object: Object,
  Array: Array,
  String: String,
  Number: Number,
  Math: Math,
  Promise: Promise,
  Date: Date,
  document: { cookie: "", readyState: "complete", addEventListener: function () {} },
  GBSlidesCharts: {
    TYPES: ["column", "bar", "column-stacked", "line", "area", "pie", "donut", "scatter", "bubble", "combo", "waterfall"],
    clone: function (value) { return JSON.parse(JSON.stringify(value)); },
    num: function (value, fallback) { const n = Number(value); return isFinite(n) ? n : fallback; },
    normalize: function (raw) {
      return {
        slideIndex: raw.slideIndex || 0,
        type: raw.type || "column",
        categories: raw.categories || [],
        series: raw.series || []
      };
    }
  }
};
chartSandbox.GBSlidesCharts.editor = {};
chartSandbox.GBSlidesCharts.ui = {};
chartSandbox.GBSlidesCharts.style = {};
chartSandbox.window = chartSandbox;
vm.createContext(chartSandbox);
vm.runInContext(chartEditor, chartSandbox, { filename: "82_charts_editor.js" });
const C = chartSandbox.GBSlidesCharts;
const working = C.editor.fromModel({
  chart_type: "bar", labels: ["Jan", "Feb"],
  datasets: [{ label: "Sales", data: [1, 4], color: "#FFA65B" }]
}, 0);
check(working.categories.length === 2 && working.categories[0] === "Jan" && working.categories[1] === "Feb",
  "imported chart labels Jan/Feb load into the chart editor");
check(working.series[0].name === "Sales" && working.series[0].values[1] === 4,
  "imported chart series Sales with Feb=4 loads into the chart editor");
working.series[0].values[1] = 7;
const modelAgain = C.editor.toModel(working);
check(modelAgain.labels[1] === "Feb" && modelAgain.datasets[0].data[1] === 7,
  "editing Feb to 7 serializes back to chart_data");
check(/openModel/.test(chartEditor) && /chart_data/.test(chartEditor) &&
  /element\/update/.test(chartEditor),
  "chart editor saves imported chart_data through element/update");
check(/openModel/.test(chartInit) && /data-type="chart"/.test(chartInit),
  "chart toolbar edits the selected/imported model chart instead of a new sample");

if (failures.length) {
  console.error(`\n${failures.length} failure(s), ${passed} passed`);
  process.exit(1);
}
console.log(`ok — ${passed} checks passed`);
