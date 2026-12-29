#!/usr/bin/env node
"use strict";

/*
 * #4214 — offline regression for workbook-backed chart edits:
 * advanced picker persists supported edits through /api/sheet/chart/update,
 * refuses unsupported edits without closing, and stored advanced charts are
 * not labelled "Local only". Also checks the basic editor exposes chart data,
 * axis-unit and per-series style controls.
 * Run: node botui/ui/suite/tests/issue_4214_chart_editor_persist_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const MODULES = path.join(SUITE, "sheet", "js", "modules-sheet-advanced");
const DATA = path.join(MODULES, "31_charting_data.js");
const PICKER = path.join(MODULES, "37_charting_picker.js");
const RENDER = path.join(MODULES, "36_charting_render.js");
const BASIC = path.join(MODULES, "18a_chart_editor.js");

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

function El(tag, doc) {
  this.tagName = String(tag || "div").toUpperCase();
  this.ownerDocument = doc;
  this.children = [];
  this.parentNode = null;
  this.attributes = {};
  this.dataset = {};
  this.style = {};
  this._listeners = {};
  this._className = "";
  this._value = "";
  this._textContent = "";
  this._html = "";
  this.id = "";
  this.type = "";
  this.placeholder = "";
  this.checked = false;
  this.disabled = false;
  this.hidden = false;
  this.selected = false;
  this.tabIndex = 0;
}
Object.defineProperty(El.prototype, "className", {
  get: function () { return this._className; },
  set: function (value) { this._className = String(value); },
});
Object.defineProperty(El.prototype, "textContent", {
  get: function () { return this._textContent; },
  set: function (value) {
    this._textContent = String(value);
    if (this.tagName === "OPTION") this._textContent = String(value);
  },
});
Object.defineProperty(El.prototype, "innerHTML", {
  get: function () { return this._html; },
  set: function (value) {
    this._html = String(value);
    this.children = [];
  },
});
Object.defineProperty(El.prototype, "value", {
  get: function () {
    if (this.tagName === "SELECT") {
      const chosen = this.children.find(function (child) { return child.selected; });
      return chosen ? chosen.value : this._value;
    }
    return this._value;
  },
  set: function (value) {
    this._value = String(value);
    if (this.tagName === "SELECT") {
      this.children.forEach(function (child) { child.selected = child.value === String(value); });
    }
  },
});
Object.defineProperty(El.prototype, "isConnected", {
  get: function () {
    let node = this;
    while (node) {
      if (node === this.ownerDocument.body) return true;
      node = node.parentNode;
    }
    return false;
  },
});
El.prototype.setAttribute = function (key, value) {
  this.attributes[key] = String(value);
  if (key === "id") {
    this.id = String(value);
    this.ownerDocument._ids[this.id] = this;
  }
  if (key === "class") this.className = value;
};
El.prototype.getAttribute = function (key) {
  return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null;
};
El.prototype.hasAttribute = function (key) { return Object.prototype.hasOwnProperty.call(this.attributes, key); };
El.prototype.removeAttribute = function (key) { delete this.attributes[key]; };
El.prototype.appendChild = function (child) {
  child.parentNode = this;
  this.children.push(child);
  if (child.id) this.ownerDocument._ids[child.id] = child;
  if (this.tagName === "SELECT") {
    if (child.selected) this._value = child.value;
    else if (!this.children.some(function (item) { return item.selected; }) && this.children.length === 1) this._value = child.value;
  }
  return child;
};
El.prototype.removeChild = function (child) {
  const index = this.children.indexOf(child);
  if (index >= 0) this.children.splice(index, 1);
  child.parentNode = null;
  if (child.id && this.ownerDocument._ids[child.id] === child) delete this.ownerDocument._ids[child.id];
  return child;
};
El.prototype.remove = function () { if (this.parentNode) this.parentNode.removeChild(this); };
El.prototype.addEventListener = function (type, handler) {
  this._listeners[type] = this._listeners[type] || [];
  this._listeners[type].push(handler);
};
El.prototype.dispatchEvent = function (event) {
  const ev = event || { target: this };
  ev.target = ev.target || this;
  (this._listeners[ev.type] || []).forEach(function (handler) { handler(ev); });
};
El.prototype.click = function () {
  if (this.disabled) return;
  this.dispatchEvent({ type: "click", target: this, preventDefault: function () {}, stopPropagation: function () {} });
};
El.prototype.focus = function () { this.ownerDocument.activeElement = this; };
El.prototype.contains = function (node) {
  let current = node;
  while (current) {
    if (current === this) return true;
    current = current.parentNode;
  }
  return false;
};
El.prototype.matches = function (selector) {
  if (!selector) return false;
  const parts = String(selector).split(",").map(function (part) { return part.trim(); });
  const self = this;
  return parts.some(function (part) {
    if (part.charAt(0) === ".") return (" " + self.className + " ").indexOf(" " + part.slice(1) + " ") >= 0;
    if (part.charAt(0) === "#") return self.id === part.slice(1);
    if (part.charAt(0) === "[") {
      const name = part.slice(1, -1).split("=")[0];
      return self.hasAttribute(name);
    }
    const tag = part.split(":")[0].toUpperCase();
    return self.tagName === tag;
  });
};
El.prototype.closest = function (selector) {
  let current = this;
  while (current) {
    if (current.matches && current.matches(selector)) return current;
    current = current.parentNode;
  }
  return null;
};
El.prototype.querySelectorAll = function (selector) {
  const found = [];
  const visit = function (node) {
    node.children.forEach(function (child) {
      if (child.matches && child.matches(selector)) found.push(child);
      visit(child);
    });
  };
  visit(this);
  return found;
};
El.prototype.querySelector = function (selector) { return this.querySelectorAll(selector)[0] || null; };
El.prototype.getBoundingClientRect = function () { return { left: 40, top: 40, bottom: 40, width: 200, height: 120 }; };

function makeDocument() {
  const doc = {
    _ids: {},
    _listeners: {},
    activeElement: null,
    cookie: "csrf_token=csrf-4214",
  };
  doc.createElement = function (tag) { return new El(tag, doc); };
  doc.createTextNode = function (text) { return { textContent: String(text), parentNode: null, children: [] }; };
  doc.getElementById = function (id) { return doc._ids[id] || null; };
  doc.addEventListener = function (type, handler) {
    doc._listeners[type] = doc._listeners[type] || [];
    doc._listeners[type].push(handler);
  };
  doc.removeEventListener = function (type, handler) {
    const list = doc._listeners[type] || [];
    const index = list.indexOf(handler);
    if (index >= 0) list.splice(index, 1);
  };
  doc.body = new El("body", doc);
  doc.querySelector = function (selector) { return doc.body.querySelector(selector); };
  doc.querySelectorAll = function (selector) { return doc.body.querySelectorAll(selector); };
  return doc;
}

const doc = makeDocument();
const storedChart = {
  id: "chart-adv-4214",
  chart_type: "clustered-column",
  title: "WB Advanced 4214",
  data_range: "A1:C3",
  label_range: "Sheet1!$A$2:$A$3",
  datasets: [{ label: "Sales", data: [-40, 80], color: "" }, { label: "Cost", data: [5, 12], color: "" }],
  labels: ["Jan", "Feb"],
  options: {},
  position: { row: 10, col: 5, width: 400, height: 300 },
  definition: {
    series: [
      { name: "Sales", name_ref: "Sheet1!$B$1", categories_ref: "Sheet1!$A$2:$A$3", values_ref: "Sheet1!$B$2:$B$3", values: [-40, 80] },
      { name: "Cost", name_ref: "Sheet1!$C$1", categories_ref: "Sheet1!$A$2:$A$3", values_ref: "Sheet1!$C$2:$C$3", values: [5, 12] },
    ],
  },
};
const sheet = {
  id: "sheet-4214",
  worksheets: [{
    name: "Sheet1",
    charts: [storedChart],
    data: {
      "0,0": { value: "Month" }, "0,1": { value: "Sales" }, "0,2": { value: "Cost" },
      "1,0": { value: "Jan" }, "1,1": { value: "-40" }, "1,2": { value: "5" },
      "2,0": { value: "Feb" }, "2,1": { value: "80" }, "2,2": { value: "12" },
    },
  }],
};

const fetchCalls = [];
let pendingLoad = null;
const localCharts = [];
const notifications = [];
const sandbox = {
  console: console,
  document: doc,
  sessionStorage: { getItem: function () { return null; }, setItem: function () {} },
  Promise: Promise,
  JSON: JSON,
  Number: Number,
  String: String,
  Object: Object,
  Array: Array,
  Math: Math,
  setTimeout: function (fn) { fn(); return 1; },
  clearTimeout: function () {},
  decodeURIComponent: decodeURIComponent,
  encodeURIComponent: encodeURIComponent,
  __LOADED_SHEET: sheet,
  SheetCore: { wsIndex: function () { return 0; } },
  SheetCharts: {
    currentSheetId: function () { return sheet.id; },
    currentWorksheetIndex: function () { return 0; },
    currentRange: function () { return "A1:C3"; },
  },
  SheetCharting: {
    t: function (key, fallback) { return fallback || key; },
    renderSvg: function () { return '<svg aria-label="preview"></svg>'; },
    localCharts: function () { return localCharts; },
    addLocal: function (def) {
      if (!def.id || !/^local-/.test(String(def.id))) def.id = "local-test-" + (localCharts.length + 1);
      def.localOnly = true;
      localCharts.push(def);
      return def;
    },
    renderAll: function () {},
  },
  sheetNotify: function (message, isError) { notifications.push({ message: message, isError: !!isError }); },
  fetch: function (url, init) {
    const call = { url: String(url), init: init || {} };
    let body = null;
    try { body = JSON.parse(call.init.body || "null"); } catch (error) { body = null; }
    call.body = body;
    fetchCalls.push(call);
    if (/\/api\/sheet\/chart\/update/.test(call.url)) {
      if (pendingLoad && pendingLoad.updatedTitle) storedChart.title = pendingLoad.updatedTitle;
      return Promise.resolve({
        ok: true,
        status: 200,
        json: function () { return Promise.resolve({ success: true, message: "Chart updated" }); },
      });
    }
    if (/\/api\/sheet\/load/.test(call.url)) {
      return Promise.resolve({
        ok: true,
        status: 200,
        json: function () { return Promise.resolve(sheet); },
      });
    }
    return Promise.resolve({ ok: true, status: 200, json: function () { return Promise.resolve({ success: true }); } });
  },
};
sandbox.window = sandbox;
sandbox.globalThis = sandbox;
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(DATA, "utf8"), sandbox, { filename: "31_charting_data.js" });
vm.runInContext(fs.readFileSync(PICKER, "utf8"), sandbox, { filename: "37_charting_picker.js" });
const Picker = sandbox.SheetChartingPicker;

function flush() {
  return new Promise(function (resolve) { setTimeout(resolve, 0); });
}

(async function main() {
  // Stored chart warning, axis-unit and per-series style controls.
  Picker.open(storedChart, doc.body);
  const dialog = doc.querySelector(".ss-charting-dialog");
  check(!!dialog, "advanced picker opens for a stored chart");
  check(doc.getElementById("ss-charting-backing-warning").textContent.indexOf("Workbook-backed") === 0,
    "stored chart shows workbook-backed warning");
  const axisUnit = doc.getElementById("ss-charting-axis-unit");
  check(!!axisUnit && axisUnit.className.indexOf("ss-charting-axis-unit") >= 0,
    "picker exposes axis-units control");
  const rows = doc.querySelectorAll(".ss-charting-series-row");
  check(rows.length === 2, "picker renders two stored series");
  check(rows.every(function (row) {
    return row.querySelector(".ss-charting-series-type") && row.querySelector(".ss-charting-series-axis") &&
      row.querySelector(".ss-charting-series-format") && row.querySelector(".ss-charting-series-color");
  }), "per-series rows expose type, axis, format and color controls");

  // Title-only edit persists through /api/sheet/chart/update and reloads.
  pendingLoad = { updatedTitle: "WB Advanced 4214 Renamed" };
  fetchCalls.length = 0;
  doc.getElementById("ss-charting-title-input").value = "WB Advanced 4214 Renamed";
  doc.querySelector(".ss-charting-apply").click();
  await flush();
  await flush();
  const updateCall = fetchCalls.find(function (call) { return /\/api\/sheet\/chart\/update/.test(call.url); });
  check(!!updateCall, "workbook-backed title edit sends /api/sheet/chart/update");
  check(updateCall && updateCall.body && updateCall.body.chart_id === storedChart.id &&
    updateCall.body.title === "WB Advanced 4214 Renamed" &&
    updateCall.body.sheet_id === sheet.id && updateCall.body.worksheet_index === 0,
    "update payload carries sheet, worksheet, chart id and title only");
  check(updateCall && !Object.prototype.hasOwnProperty.call(updateCall.body, "data_range") &&
    !Object.prototype.hasOwnProperty.call(updateCall.body, "label_range"),
    "title-only edit does not resubmit source ranges/series bindings");
  check(localCharts.length === 0, "stored chart edit is not written to local chart storage");
  check(fetchCalls.some(function (call) { return /\/api\/sheet\/load/.test(call.url); }),
    "stored chart update reloads the workbook");

  // Unsupported style/axis change is disclosed and refused, not silently lost.
  storedChart.title = "WB Advanced 4214";
  Picker.open(storedChart, doc.body);
  fetchCalls.length = 0;
  doc.getElementById("ss-charting-axis-unit").value = "USD";
  doc.getElementById("ss-charting-title-input").value = "Should not save";
  doc.querySelector(".ss-charting-apply").click();
  await flush();
  check(!fetchCalls.some(function (call) { return /\/api\/sheet\/chart\/update/.test(call.url); }),
    "unsupported workbook edit sends no update request");
  const refusedDialog = doc.querySelector(".ss-charting-dialog");
  check(!!refusedDialog && refusedDialog.getAttribute("data-unsupported-edits") === "true",
    "unsupported workbook edit keeps the dialog open and marks refusal");
  const refusal = doc.getElementById("ss-charting-backing-warning") &&
    refusedDialog.querySelector(".ss-charting-status");
  check(refusal && /no changes were saved/i.test(refusal.textContent),
    "unsupported workbook edit discloses that no changes were saved");

  // Basic chart editor exposes panes, axis units, per-series style and refuses unsupported changes.
  const basic = fs.readFileSync(BASIC, "utf8");
  check(basic.indexOf("ss-charting-data-pane") !== -1 && basic.indexOf("ssChartSeriesList") !== -1,
    "basic chart editor exposes a chart data pane and series list");
  check(basic.indexOf("ssChartAxisUnit") !== -1 || basic.indexOf("ss-charting-axis-unit") !== -1,
    "basic chart editor exposes axis units");
  check(basic.indexOf("ss-charting-series-type") !== -1 && basic.indexOf("ss-charting-series-axis") !== -1 &&
    basic.indexOf("ss-charting-series-format") !== -1,
    "basic chart editor exposes per-series style beyond color");
  check(basic.indexOf("data-unsupported-edits") !== -1 && basic.indexOf("No changes were saved") !== -1,
    "basic chart editor refuses unsupported workbook edits");

  const basicDoc = makeDocument();
  const basicCalls = [];
  const basicNotes = [];
  const basicSandbox = {
    console: console,
    document: basicDoc,
    setTimeout: function (fn) { fn(); return 1; },
    clearTimeout: function () {},
    Promise: Promise,
    JSON: JSON,
    String: String,
    Number: Number,
    Object: Object,
    Array: Array,
    Math: Math,
    innerHeight: 900,
    innerWidth: 1200,
    gbT: function (key, fallback) { return fallback || key; },
    sheetNotify: function (message, isError) { basicNotes.push({ message: message, isError: !!isError }); },
  };
  basicSandbox.window = basicSandbox;
  vm.createContext(basicSandbox);
  vm.runInContext(basic, basicSandbox, { filename: "18a_chart_editor.js" });
  const basicChart = {
    id: "chart-basic-4214",
    chart_type: "column",
    title: "WB Basic 4214",
    data_range: "A1:C3",
    label_range: "Sheet1!$A$2:$A$3",
    datasets: [{ label: "Sales", data: [-40, 80], color: "" }, { label: "Cost", data: [5, 12], color: "" }],
    options: {},
    definition: {
      series: [
        { name: "Sales", values_ref: "Sheet1!$B$2:$B$3", values: [-40, 80] },
        { name: "Cost", values_ref: "Sheet1!$C$2:$C$3", values: [5, 12] },
      ],
    },
  };
  basicSandbox.SheetChartEditor.open(basicChart, null, function (changes) { basicCalls.push(changes); });
  const basicEditor = basicDoc.getElementById("ss-chart-editor");
  check(!!basicEditor, "basic editor opens for a stored chart");
  check(!!basicDoc.getElementById("ssChartAxisUnit") && basicDoc.querySelectorAll(".ss-charting-series-row").length === 2,
    "basic editor renders axis units and per-series rows");
  check(basicDoc.querySelectorAll(".ss-charting-series-row").every(function (row) {
    return row.querySelector(".ss-charting-series-type") && row.querySelector(".ss-charting-series-axis") &&
      row.querySelector(".ss-charting-series-format");
  }), "basic per-series rows expose type, axis and format controls");
  basicDoc.getElementById("ssChartTitle").value = "WB Basic 4214 Renamed";
  basicDoc.getElementById("ssChartApply").click();
  check(basicCalls.length === 1 && basicCalls[0].title === "WB Basic 4214 Renamed" &&
    Object.keys(basicCalls[0]).length === 1,
    "basic title-only edit sends only the title change");
  check(!basicDoc.getElementById("ss-chart-editor"), "basic supported edit closes the editor");

  basicSandbox.SheetChartEditor.open(basicChart, null, function (changes) { basicCalls.push(changes); });
  basicDoc.getElementById("ssChartAxisUnit").value = "USD";
  basicDoc.getElementById("ssChartApply").click();
  const refusedBasic = basicDoc.getElementById("ss-chart-editor");
  check(basicCalls.length === 1, "basic unsupported edit sends no apply changes");
  check(!!refusedBasic && refusedBasic.getAttribute("data-unsupported-edits") === "true",
    "basic unsupported edit keeps the editor open");
  check(/no changes were saved/i.test(basicDoc.getElementById("ssChartStatus").textContent),
    "basic unsupported edit discloses that no changes were saved");
  refusedBasic.remove();

  // A new advanced chart from the toolbar persists to the workbook instead of
  // living only in the in-memory local chart list.
  fetchCalls.length = 0;
  localCharts.length = 0;
  Picker.open(undefined, doc.body);
  doc.getElementById("ss-charting-title-input").value = "Advanced Persisted";
  doc.querySelector(".ss-charting-apply").click();
  await flush();
  await flush();
  await flush();
  const createCall = fetchCalls.find(function (call) {
    return /\/api\/sheet\/chart$/.test(call.url);
  });
  check(!!createCall, "new advanced chart posts /api/sheet/chart");
  check(createCall && createCall.body && createCall.body.title === "Advanced Persisted" &&
    createCall.body.chart_type === "waterfall" && createCall.body.data_range === "A1:C3" &&
    createCall.body.sheet_id === sheet.id && createCall.body.worksheet_index === 0,
    "advanced chart create payload carries sheet, type, title and range");
  check(createCall && createCall.body.options && createCall.body.options.palette === "cvd" &&
    createCall.body.options.localOnly === false &&
    createCall.body.analysis && Array.isArray(createCall.body.series_config),
    "advanced chart create payload carries options, analysis and series config");
  check(localCharts.length === 0, "new advanced chart is not written to local-only storage");
  check(fetchCalls.some(function (call) { return /\/api\/sheet\/load/.test(call.url); }),
    "advanced chart create reloads the workbook");

  // Local-only chart creation and persistence when no persisted workbook id is available.
  const originalCurrentSheetId = sandbox.SheetCharts.currentSheetId;
  sandbox.SheetCharts.currentSheetId = function () { return "current"; };
  fetchCalls.length = 0;
  localCharts.length = 0;
  Picker.open(undefined, doc.body);
  doc.getElementById("ss-charting-title-input").value = "Local Persisted";
  doc.querySelector(".ss-charting-apply").click();
  await flush();
  await flush();
  check(localCharts.length === 1 && localCharts[0].title === "Local Persisted" &&
    localCharts[0].localOnly === true && localCharts[0].options &&
    localCharts[0].options.localOnly === true,
    "local-only chart creation stores chart with local mark");
  check(!fetchCalls.some(function (call) { return /\/api\/sheet\/chart$/.test(call.url); }),
    "local-only chart creation sends no workbook API request");
  const localDraft = localCharts[0];
  Picker.open(localDraft, doc.body);
  check(doc.getElementById("ss-charting-backing-warning").textContent.indexOf("Local only") === 0,
    "local chart picker warns that it is local only");
  doc.getElementById("ss-charting-title-input").value = "Local Persisted Renamed";
  doc.querySelector(".ss-charting-apply").click();
  await flush();
  await flush();
  check(localCharts.length === 1 && localCharts[0].title === "Local Persisted Renamed" &&
    localCharts[0].id === localDraft.id,
    "local-only chart edit updates the persisted local chart");
  check(!fetchCalls.some(function (call) { return /\/api\/sheet\/chart\/update/.test(call.url); }),
    "local-only chart edit sends no workbook update request");
  sandbox.SheetCharts.currentSheetId = originalCurrentSheetId;
  localCharts.length = 0;

  const render = fs.readFileSync(RENDER, "utf8");
  check(/if \(localOnly\)[\s\S]*sheet-charting-local-only/.test(render) &&
    render.indexOf('data-ss-charting-backing') !== -1,
    "stored advanced charts are tracked as workbook-backed and not badged Local only");

  if (failures.length) {
    console.error("#4214 chart editor persistence checks failed: " + failures.length + " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4214 chart editor persistence checks passed: " + passed);
})().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
