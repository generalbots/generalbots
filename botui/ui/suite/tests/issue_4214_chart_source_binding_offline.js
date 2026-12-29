#!/usr/bin/env node
"use strict";

/*
 * #4214 — offline regression for source-sheet preservation in the advanced
 * chart picker: stored cross-sheet charts open on their real source sheet,
 * series ranges stay sheet-qualified and header-excluded, and chart creation
 * sends sheet-scoped data/category/series references.
 * Run: node botui/ui/suite/tests/issue_4214_chart_source_binding_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const MODULES = path.join(SUITE, "sheet", "js", "modules-sheet-advanced");
const DATA = path.join(MODULES, "31_charting_data.js");
const PICKER = path.join(MODULES, "37_charting_picker.js");
const RENDER = path.join(MODULES, "36_charting_render.js");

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
  set: function (value) { this._textContent = String(value); },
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
  if (!ev.preventDefault) ev.preventDefault = function () {};
  if (!ev.stopPropagation) ev.stopPropagation = function () { ev._stopped = true; };
  let node = this;
  while (node) {
    (node._listeners[ev.type] || []).slice().forEach(function (handler) { handler(ev); });
    if (ev._stopped) break;
    node = node.parentNode;
  }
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
    return self.tagName === part.split(":")[0].toUpperCase();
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
  doc.removeEventListener = function () {};
  doc.body = new El("body", doc);
  doc.querySelector = function (selector) { return doc.body.querySelector(selector); };
  doc.querySelectorAll = function (selector) { return doc.body.querySelectorAll(selector); };
  return doc;
}

const doc = makeDocument();
const sheet = {
  id: "sheet-4214-source",
  worksheets: [
    {
      name: "Sheet1",
      data: {
        "0,0": { value: "Month" }, "0,1": { value: "Sales" },
        "1,0": { value: "Jan" }, "1,1": { value: "-40" },
        "2,0": { value: "Feb" }, "2,1": { value: "80" },
      },
    },
    {
      name: "Other Sheet",
      data: {
        "0,0": { value: "Label" }, "0,1": { value: "OtherData" },
        "1,0": { value: "x" }, "1,1": { value: "900" },
        "2,0": { value: "y" }, "2,1": { value: "800" },
      },
    },
  ],
  worksheet: 0,
};
const storedCross = {
  id: "chart-cross-4214",
  chart_type: "clustered-column",
  title: "Cross Sheet",
  data_range: "'Other Sheet'!A1:B3",
  label_range: "'Other Sheet'!$A$2:$A$3",
  datasets: [{ label: "OtherData", data: [900, 800], color: "" }],
  labels: ["x", "y"],
  options: {},
  definition: {
    series: [{
      name: "OtherData",
      name_ref: "'Other Sheet'!$B$1",
      categories_ref: "'Other Sheet'!$A$2:$A$3",
      values_ref: "'Other Sheet'!$B$2:$B$3",
      values: [900, 800],
    }],
  },
};

const fetchCalls = [];
const localCharts = [];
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
  SheetCore: { wsIndex: function () { return sheet.worksheet; } },
  SheetCharts: {
    currentSheetId: function () { return sheet.id; },
    currentWorksheetIndex: function () { return sheet.worksheet; },
    currentRange: function () { return "A1:C3"; },
  },
  SheetCharting: {
    t: function (key, fallback) { return fallback || key; },
    renderSvg: function () { return '<svg aria-label="preview"></svg>'; },
    localCharts: function () { return localCharts; },
    addLocal: function (def) { localCharts.push(def); return def; },
    renderAll: function () {},
  },
  sheetNotify: function () {},
  fetch: function (url, init) {
    const call = { url: String(url), init: init || {} };
    try { call.body = JSON.parse(call.init.body || "null"); } catch (error) { call.body = null; }
    fetchCalls.push(call);
    if (/\/api\/sheet\/chart\/update/.test(call.url)) {
      return Promise.resolve({
        ok: true,
        status: 200,
        json: function () { return Promise.resolve({ success: true, message: "Chart updated" }); },
      });
    }
    if (/\/api\/sheet\/chart$/.test(call.url)) {
      return Promise.resolve({
        ok: true,
        status: 200,
        json: function () { return Promise.resolve({ success: true, message: "Chart created" }); },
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
  // Stored cross-sheet chart opens on its real source sheet and scoped range.
  Picker.open(storedCross, doc.body);
  const dialog = doc.querySelector(".ss-charting-dialog");
  check(!!dialog, "advanced picker opens for stored cross-sheet chart");
  const sheetSelect = doc.getElementById("ss-charting-sheet-select");
  check(sheetSelect && sheetSelect.value === "Other Sheet",
    "stored chart picker selects the source worksheet from its range refs");
  const valuesInput = doc.querySelector("#ss-charting-series-values-0") ||
    doc.querySelector(".ss-charting-series-values");
  check(valuesInput && valuesInput.value.replace(/\$/g, "") === "'Other Sheet'!B2:B3",
    "series range is source-sheet qualified and excludes the header row");
  check(doc.getElementById("ss-charting-range-badge").textContent.indexOf("'Other Sheet'!A1:B3") !== -1,
    "range badge preserves the cross-sheet data range");

  fetchCalls.length = 0;
  doc.getElementById("ss-charting-title-input").value = "Cross Sheet Renamed";
  doc.querySelector(".ss-charting-apply").click();
  await flush();
  await flush();
  const updateCall = fetchCalls.find(function (call) { return /\/api\/sheet\/chart\/update/.test(call.url); });
  check(!!updateCall && updateCall.body.title === "Cross Sheet Renamed" &&
    !Object.prototype.hasOwnProperty.call(updateCall.body, "data_range") &&
    !Object.prototype.hasOwnProperty.call(updateCall.body, "label_range"),
    "cross-sheet title-only edit keeps ranges and bindings untouched");
  if (dialog.isConnected) dialog.remove();

  // New chart created from another sheet posts sheet-scoped references.
  fetchCalls.length = 0;
  localCharts.length = 0;
  Picker.open(undefined, doc.body);
  const createDialog = doc.querySelector(".ss-charting-dialog");
  const newSheetSelect = doc.getElementById("ss-charting-sheet-select");
  newSheetSelect.value = "Other Sheet";
  newSheetSelect.dispatchEvent({ type: "change", target: newSheetSelect });
  const rangeInput = doc.getElementById("ss-charting-range-input");
  rangeInput.value = "A1:B3";
  rangeInput.dispatchEvent({ type: "change", target: rangeInput });
  const categoryInput = doc.getElementById("ss-charting-category-range");
  categoryInput.value = "A2:A3";
  categoryInput.dispatchEvent({ type: "input", target: categoryInput });
  doc.getElementById("ss-charting-title-input").value = "Created Cross Sheet";
  doc.querySelector(".ss-charting-apply").click();
  await flush();
  await flush();
  const createCall = fetchCalls.find(function (call) { return /\/api\/sheet\/chart$/.test(call.url); });
  check(!!createCall, "new cross-sheet chart posts /api/sheet/chart");
  check(createCall && createCall.body.data_range === "'Other Sheet'!A1:B3",
    "new chart data range carries the selected source sheet");
  check(createCall && createCall.body.label_range === "'Other Sheet'!A2:A3",
    "new chart category range carries the selected source sheet");
  check(createCall && Array.isArray(createCall.body.series_config) &&
    createCall.body.series_config[0].values.replace(/\$/g, "") === "'Other Sheet'!B2:B3",
    "new chart series config carries the source sheet and excludes headers");
  check(!!createDialog && createDialog.isConnected === false, "successful create closes the picker");

  // Re-imported combo chart projects its advanced family and keeps both series.
  const comboChart = {
    id: "chart-combo-4214",
    chart_type: "clustered-column",
    title: "WB Combo 4214",
    data_range: "Sheet1!$B$2:$C$3",
    label_range: "Sheet1!$A$2:$A$3",
    datasets: [{ label: "Sales", data: [-40, 80], color: "#2563eb" },
      { label: "Cost", data: [5, 12], color: "#112233" }],
    labels: ["Jan", "Feb"],
    options: {
      stacked: false,
      seriesConfig: [
        { label: "Sales", values: "Sheet1!$B$2:$B$3", color: "#2563eb",
          type: "auto", axis: "primary", format: "" },
        { label: "Cost", values: "Sheet1!$C$2:$C$3", color: "#112233",
          type: "line", axis: "secondary", format: "0.0" },
      ],
    },
    definition: {
      raw_type: "barChart",
      chart_type: "clustered-column",
      series: [
        { name: "Sales", name_ref: "Sheet1!$B$1", categories_ref: "Sheet1!$A$2:$A$3",
          values_ref: "Sheet1!$B$2:$B$3", values: [-40, 80] },
        { name: "Cost", name_ref: "Sheet1!$C$1", categories_ref: "Sheet1!$A$2:$A$3",
          values_ref: "Sheet1!$C$2:$C$3", values: [5, 12] },
      ],
    },
  };
  Picker.open(comboChart, doc.body);
  const comboDialog = doc.querySelector(".ss-charting-dialog");
  check(!!comboDialog, "advanced picker opens for re-imported combo chart");
  const checkedType = doc.querySelectorAll(".ss-charting-type-btn").find(function (el) {
    return el.getAttribute("aria-checked") === "true";
  });
  check(!!checkedType && checkedType.dataset.type === "clustered-column",
    "re-imported combo keeps clustered-column selection");
  const comboRows = doc.querySelectorAll(".ss-charting-series-row");
  check(comboRows.length === 2 &&
    comboRows[0].querySelector(".ss-charting-series-type").value === "auto" &&
    comboRows[1].querySelector(".ss-charting-series-type").value === "line" &&
    comboRows[1].querySelector(".ss-charting-series-axis").value === "secondary" &&
    comboRows[1].querySelector(".ss-charting-series-format").value === "0.0",
    "re-imported combo keeps bar+line series types, secondary axis and format");
  if (comboDialog && comboDialog.isConnected) comboDialog.remove();
  const render = fs.readFileSync(RENDER, "utf8");
  check(render.indexOf("function isAdvanced(type)") !== -1 &&
    render.indexOf("if (isAdvanced(chart.chart_type)) makeLayer(chart") !== -1,
    "re-imported advanced chart types render through the advanced layer");

  if (failures.length) {
    console.error("#4214 chart source binding checks failed: " + failures.length + " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4214 chart source binding checks passed: " + passed);
})().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
