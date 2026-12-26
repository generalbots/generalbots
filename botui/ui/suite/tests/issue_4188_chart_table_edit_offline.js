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

// Multi-series / combo model bridge preserves every series, color, type and axis.
const comboWorking = C.editor.fromModel({
  chart_type: "combo", labels: ["Jan", "Feb"],
  datasets: [
    { label: "Sales", data: [3, 8], color: "#112233", series_type: "column", axis: "primary" },
    { label: "Target", data: [4, 6], color: "#445566", series_type: "line", axis: "secondary" }
  ]
}, 0);
check(comboWorking.type === "combo", "combo chart type loads into the model chart editor");
check(comboWorking.series.length === 2 && comboWorking.series[0].type === "column" &&
  comboWorking.series[1].type === "line",
  "combo series keep per-series chart types");
check(comboWorking.series[1].axis === "secondary",
  "combo series keep their secondary axis assignment");
check(comboWorking.series[0].values[1] === 8 && comboWorking.series[1].values[0] === 4,
  "all combo series values load into the editor");
const comboAgain = C.editor.toModel(comboWorking);
check(comboAgain.chart_type === "combo" && comboAgain.datasets.length === 2 &&
  comboAgain.datasets[0].label === "Sales" && comboAgain.datasets[1].label === "Target",
  "combo series names and count serialize back to chart_data");
check(comboAgain.datasets[0].series_type === "column" &&
  comboAgain.datasets[1].series_type === "line" &&
  comboAgain.datasets[1].axis === "secondary" &&
  comboAgain.datasets[1].data[1] === 6,
  "combo type/axis/values survive a model round-trip");

// Uncoloured imported series keep distinct palette colors when saved.
const uncoloured = C.editor.fromModel({
  chart_type: "bar", labels: ["Jan"],
  datasets: [
    { label: "Sales", data: [1], color: "" },
    { label: "Costs", data: [2], color: "" }
  ]
}, 0);
const savedColors = C.editor.toModel(uncoloured).datasets.map(function (dataset) {
  return dataset.color;
});
check(!!savedColors[0] && !!savedColors[1] && savedColors[0] !== savedColors[1],
  "series without an authored color serialize to distinct palette colors");

// Combination renderer draws every bar and line series with its own colour.
const comboRenderSandbox = {
  console: console, Math: Math, Number: Number, String: String, Array: Array, Object: Object,
  JSON: JSON, isFinite: isFinite
};
comboRenderSandbox.window = comboRenderSandbox;
vm.createContext(comboRenderSandbox);
["75_charts_state.js", "76_charts_style.js", "77_charts_render_basic.js",
  "79_charts_render_cartesian.js"].forEach(function (name) {
  vm.runInContext(read(name), comboRenderSandbox, { filename: name });
});
const GB = comboRenderSandbox.GBSlidesCharts;
const comboShapes = GB.geom.combo({
  chart: {
    categories: ["Jan", "Feb"],
    series: [
      { name: "Sales", values: [3, 8], color: "#112233", type: "column", axis: "primary" },
      { name: "Target", values: [4, 6], color: "#445566", type: "line", axis: "primary" }
    ],
    options: { comboSecondary: true }, axisTitles: { x: "", y: "", y2: "" },
    dataLabels: false, numberFormat: "0"
  },
  plot: { x: 58, y: 46, w: 440, h: 214 },
  values: [[3, 8], [4, 6]], min: 0, max: 8,
  colors: ["#112233", "#445566"], format: function (v) { return String(v); }
});
const comboBars = comboShapes.filter(function (shape) {
  return shape.attrs["class"] === "gbch-combo-bar" && shape.attrs["data-series"] === 0;
});
const comboLines = comboShapes.filter(function (shape) {
  return shape.attrs["class"] === "gbch-combo-line" && shape.attrs["data-series"] === 1;
});
check(comboBars.length === 2 && comboBars.every(function (shape) { return shape.attrs.fill === "#112233"; }),
  "combo renders all bar series points with their colour");
check(comboLines.length === 1 && comboLines[0].attrs.stroke === "#445566",
  "combo renders the line series even on the primary axis");
const fallbackA = GB.style.seriesColor({ series: [{ color: "" }, { color: "" }] }, 0, null);
const fallbackB = GB.style.seriesColor({ series: [{ color: "" }, { color: "" }] }, 1, null);
check(!!fallbackA && !!fallbackB && fallbackA !== fallbackB,
  "uncoloured series receive distinct fallback palette colours");

if (failures.length) {
  console.error(`\n${failures.length} failure(s), ${passed} passed`);
  process.exit(1);
}
console.log(`ok — ${passed} checks passed`);
