#!/usr/bin/env node
"use strict";

/*
 * #4252 — live charts must re-read edited/recalculated cells without waiting
 * for a cold reopen or export. The refresh module listens for gb-sheet-tab on
 * document while the shared worksheet-index updater listens on window, so the
 * tab listener runs first. Scheduling must resolve the active worksheet when
 * the debounce fires instead of capturing the previous tab.
 * Run: node botui/ui/suite/tests/issue_4252_live_chart_refresh_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const DATA = path.join(SUITE, "sheet", "js", "modules-sheet-advanced", "31_charting_data.js");
const REFRESH = path.join(SUITE, "sheet", "js", "modules-sheet-advanced", "37b_charting_refresh.js");

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function sleep(ms) { return new Promise(function (resolve) { setTimeout(resolve, ms); }); }

// --- Fake sheet state: Summary pulls from Data after recalculation ---------
const sheetState = [
  { name: "Data", cells: {} },
  { name: "Summary", cells: {} }
];
function setCell(sheetIndex, row, col, value) {
  sheetState[sheetIndex].cells[row + "," + col] = value;
}
function seedBaseline() {
  sheetState[0].cells = {};
  sheetState[1].cells = {};
  setCell(0, 1, 1, 1);          // Data!B2
  setCell(0, 4, 1, 3);          // Data!B5 = SUMIF(...)
  setCell(0, 5, 1, 2);          // Data!B6 = B5 - 1
  setCell(1, 0, 0, "Rev Total");
  setCell(1, 0, 1, "Value");
  setCell(1, 1, 0, "Net");
  setCell(1, 1, 1, 3);          // Summary!B2 = 3
  setCell(1, 2, 1, 2);          // Summary!B3 = 2
}
seedBaseline();

const session = { sheet_active_index: "1" };
const sessionStorage = {
  getItem: function (key) { return Object.prototype.hasOwnProperty.call(session, key) ? session[key] : null; },
  setItem: function (key, value) { session[key] = String(value); }
};

const redraws = [];
let chart = null;
let layer = null;
const bodyInner = {
  querySelectorAll: function (selector) {
    if (selector !== ".ss-chart-float") return [];
    // The chart is mounted only on Summary (worksheet index 1).
    return session.sheet_active_index === "1" ? [layer] : [];
  }
};

const grid = { bodyInner: bodyInner };

const docListeners = {};
const winListeners = {};
const document = {
  addEventListener: function (type, handler) {
    docListeners[type] = docListeners[type] || [];
    docListeners[type].push(handler);
  },
  querySelectorAll: function () { return []; }
};
function dispatchTab(index) {
  const event = { type: "gb-sheet-tab", detail: { index: index } };
  // DOM order: listeners on document run before the event bubbles to window.
  (docListeners["gb-sheet-tab"] || []).forEach(function (handler) { handler(event); });
  (winListeners["gb-sheet-tab"] || []).forEach(function (handler) { handler(event); });
}
// Mirror 05_sheet_api.js: the shared index updater is a window listener.
winListeners["gb-sheet-tab"] = [function (event) {
  sessionStorage.setItem("sheet_active_index", String(event.detail.index));
  if (sandbox.window.SheetDefaults) sandbox.window.SheetDefaults.WORKSHEET_INDEX = event.detail.index;
}];

const sandbox = {
  console: console,
  Promise: Promise,
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  JSON: JSON,
  Object: Object,
  Array: Array,
  String: String,
  Number: Number,
  Math: Math,
  Map: Map,
  WeakMap: WeakMap,
  document: document,
  sessionStorage: sessionStorage
};
sandbox.window = sandbox;
sandbox.window.SheetCore = {
  wsIndex: function () { return parseInt(sessionStorage.getItem("sheet_active_index") || "0", 10); },
  getGrid: function () { return grid; }
};
sandbox.window.__LOADED_SHEET = {
  id: "sheet-4252",
  worksheets: [
    { name: "Data", data: {} },
    { name: "Summary", data: {} }
  ]
};
sandbox.window.SheetDefaults = {
  WORKSHEET_INDEX: 0,
  pendingWrites: new Map(),
  getActiveSheetInstance: function () { return null; },
  currentSheetId: function () { return "sheet-4252"; },
  SheetAPI: {
    getRange: function (startRow, startCol, endRow, endCol, ctx) {
      const ws = sheetState[ctx.worksheetIndex];
      const cells = {};
      if (!ws) return Promise.resolve({ cells: cells });
      for (let row = startRow; row <= endRow; row += 1) {
        for (let col = startCol; col <= endCol; col += 1) {
          const key = row + "," + col;
          if (!Object.prototype.hasOwnProperty.call(ws.cells, key)) continue;
          const raw = ws.cells[key];
          const numeric = typeof raw === "number";
          cells[key] = {
            value: String(raw),
            typed: numeric ? { t: "number", v: raw } : { t: "text", v: String(raw) }
          };
        }
      }
      return Promise.resolve({ cells: cells });
    }
  }
};

chart = {
  id: "chart-4252",
  chart_type: "bar",
  title: "Synthetic dependent totals",
  data_range: "Summary!$B$2:$B$3",
  label_range: "Summary!$A$2:$A$3",
  labels: ["Rev Total", "Net"],
  datasets: [{ label: "Value", data: [3, 2], color: "" }],
  definition: {
    series: [{
      name: "Value",
      name_ref: "Summary!$B$1",
      categories_ref: "Summary!$A$2:$A$3",
      values_ref: "Summary!$B$2:$B$3",
      categories: ["Rev Total", "Net"],
      values: [3, 2]
    }]
  }
};
layer = {
  __sheetChart: chart,
  __redrawSheetChart: function () {
    const model = sandbox.window.SheetChartRefresh.model(chart);
    redraws.push(model && model.series && model.series[0] && model.series[0].data.slice());
  }
};

vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(DATA, "utf8"), sandbox, { filename: "31_charting_data.js" });
vm.runInContext(fs.readFileSync(REFRESH, "utf8"), sandbox, { filename: "37b_charting_refresh.js" });

function firstValue() {
  const model = sandbox.window.SheetChartRefresh && sandbox.window.SheetChartRefresh.model(chart);
  return model && model.series && model.series[0] && model.series[0].data[0];
}

(async function run() {
  check(!!sandbox.window.SheetChartRefresh, "chart refresh module loaded");
  check(typeof sandbox.window.SheetChartRefresh.model === "function", "SheetChartRefresh.model exposed");

  // Baseline: open Summary, wait for the live read snapshot.
  dispatchTab(1);
  await sleep(170);
  check(firstValue() === 3, "baseline chart model reads Summary!B2=3 (got " + firstValue() + ")");
  check(redraws.length > 0, "baseline refresh redraws the mounted chart");

  // Edit Data!B2 -> dependent Summary!B2/B3 are recalculated on the server,
  // then switch back to the Summary tab where the chart is mounted.
  dispatchTab(0);
  await sleep(40);
  setCell(0, 1, 1, 2);
  setCell(0, 4, 1, 4);
  setCell(0, 5, 1, 3);
  setCell(1, 1, 1, 4);
  setCell(1, 2, 1, 3);
  redraws.length = 0;
  dispatchTab(1);
  await sleep(170);
  check(firstValue() === 4, "chart model updates to Summary!B2=4 after edit + tab switch (got " + firstValue() + ")");
  check(redraws.length > 0 && redraws[redraws.length - 1][0] === 4,
    "mounted chart redraws with recalculated values");

  // Same-sheet live edit notification (the updateCell acknowledgement path).
  setCell(1, 1, 1, 5);
  setCell(1, 2, 1, 4);
  redraws.length = 0;
  sandbox.window.SheetDefaults.notifyChartDataChanged("sheet-4252");
  await sleep(170);
  check(firstValue() === 5, "chart model updates after notifyChartDataChanged on the active sheet (got " + firstValue() + ")");
  check(redraws.length > 0 && redraws[redraws.length - 1][0] === 5,
    "active-sheet edit redraws the chart without reopen/export");

  if (failures.length) {
    console.error("#4252 live chart refresh checks failed: " + failures.length + " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4252 live chart refresh checks passed: " + passed);
})().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
