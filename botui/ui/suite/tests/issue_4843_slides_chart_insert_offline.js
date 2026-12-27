#!/usr/bin/env node
"use strict";

/* #4843 — offline regression for inserting a column chart as a deck element
 * and keeping its data across the chart model conversion.
 * Run: node botui/ui/suite/tests/issue_4843_slides_chart_insert_offline.js */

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

const catalog = read("10_insert_catalog.js");
check(catalog.indexOf('["column", "slides-insert-chart-column", "Column chart"') >= 0,
  "insert catalog exposes a column chart card");
check(/chartType:\s*s\[0\]/.test(catalog) && /siAdd\("chart-" \+ s\[0\]/.test(catalog),
  "column card carries its chart type through siAdd");
check(read("13_insert_place.js").indexOf('labels: ["A", "B", "C"]') >= 0,
  "insert hub chart payload includes category labels");

const storage = {};
const calls = [];
let refreshed = null;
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
  isFinite: isFinite,
  decodeURIComponent: decodeURIComponent,
  document: {
    cookie: "csrf_token=csrf-4843-token",
    readyState: "complete",
    addEventListener: function () {},
    createElement: function () { return { style: {}, setAttribute: function () {} }; },
    getElementById: function () { return null; },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; }
  },
  localStorage: {
    getItem: function (key) { return Object.prototype.hasOwnProperty.call(storage, key) ? storage[key] : null; },
    setItem: function (key, value) { storage[key] = String(value); }
  },
  fetch: function (url, options) {
    calls.push({ url: url, options: options });
    return Promise.resolve({
      ok: true,
      status: 200,
      json: function () { return Promise.resolve({ success: true }); }
    });
  },
  refreshSlideView: function (index) { refreshed = index; }
};
sandbox.window = sandbox;
sandbox.__SLIDES_PRESENTATION_ID = "deck-4843";
sandbox.getSlidesPresentationId = function () { return "deck-4843"; };
vm.createContext(sandbox);
vm.runInContext(read("75_charts_state.js"), sandbox, { filename: "75_charts_state.js" });
vm.runInContext(read("84_charts_canvas.js"), sandbox, { filename: "84_charts_canvas.js" });

const C = sandbox.GBSlidesCharts;
check(!!C && !!C.canvas && typeof C.canvas.insert === "function", "chart canvas module loaded");
check(C.canvas.modelType("column") === "column" && C.canvas.modelType("bar") === "horizontal" &&
  C.canvas.modelType("donut") === "doughnut",
  "local chart types map to native chart_data families");

const definition = {
  type: "column",
  categories: ["Jan", "Feb", "Mar"],
  series: [
    { name: "Revenue", values: [10, 20, 15], color: "#112233" },
    { name: "Costs", values: [3, 4, 5], color: "#445566" }
  ]
};
const chart = C.canvas.insert(definition, 2);
check(!!chart && !!chart.id, "insert creates a chart definition");

Promise.resolve().then(function () {
  return new Promise(function (resolve) { setTimeout(resolve, 10); });
}).then(function () {
  check(calls.length === 1 && calls[0].url === "/api/slides/element/add",
    "insert persists through /api/slides/element/add");
  const body = JSON.parse(calls[0].options.body);
  check(body.element_type === "chart" && body.chart_type === "column",
    "payload keeps the editable column chart type");
  check(body.presentation_id === "deck-4843" && body.slide_index === 2,
    "payload targets the active deck and slide");
  const data = JSON.parse(body.data);
  check(data.labels.length === 3 && data.labels[0] === "Jan" && data.labels[2] === "Mar",
    "payload keeps chart categories");
  check(data.datasets.length === 2 && data.datasets[0].label === "Revenue" &&
    data.datasets[0].data[1] === 20 && data.datasets[1].label === "Costs",
    "payload keeps both series names and values");
  check(body.element_id && body.element_id.indexOf("el_") === 0,
    "inserted chart gets a model element id");
  return Promise.resolve();
}).then(function () {
  check(C.get(chart.id) === null, "persisted chart is removed from the local-only store");
  check(refreshed === 2, "persisted insert refreshes the slide view");
  if (failures.length) {
    console.error(`\n${failures.length} failure(s), ${passed} passed`);
    process.exit(1);
  }
  console.log(`ok — ${passed} checks passed`);
});
