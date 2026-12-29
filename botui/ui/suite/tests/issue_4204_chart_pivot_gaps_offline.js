#!/usr/bin/env node
"use strict";

/*
 * #4204 — offline regressions for the production chart/pivot gaps:
 * saved native pivot data-field captions resolve back to base fields,
 * stale local definitions are repaired, and negative chart bars keep a
 * non-zero height on a signed axis.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const MODULES = path.join(SUITE, "sheet", "js", "modules-sheet-advanced");

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) passed += 1;
  else { failures.push(label); console.error("FAIL " + label); }
}

function loadPivot(saved) {
  const store = new Map();
  if (saved) store.set("gb-sheet-pivots:book", JSON.stringify({ entries: saved }));
  const sheet = {
    id: "book",
    version: 1,
    worksheets: [
      {
        name: "Sheet1",
        data: {
          "0,0": { value: "Region" }, "0,1": { value: "Sales" },
          "0,2": { value: "Cost" }, "0,3": { value: "OrderID" },
          "1,0": { value: "East" }, "1,1": { value: "-40" },
          "1,2": { value: "5" }, "1,3": { value: "X1" },
          "2,0": { value: "West" }, "2,1": { value: "80" },
          "2,2": { value: "12" }, "2,3": { value: "X2" },
          "3,0": { value: "East" }, "3,1": { value: "50" },
          "3,2": { value: "4" }, "3,3": { value: "X3" },
        },
      },
      {
        name: "Pivot",
        data: {},
        pivots: [{
          name: "Pivot",
          worksheet_index: 1,
          worksheet_name: "Pivot",
          location: "A1:B4",
          source: { sheet: "Sheet1", range: "A1:D4", status: "ok" },
          fields: [
            { axis: "row", index: 0, name: "Region" },
            { axis: "data", index: 1, name: "Sales (SUM)", aggregation: "sum" },
            { axis: "data", index: 2, name: "Cost (SUM)", aggregation: "sum" },
            { axis: "data", index: 3, name: "OrderID (COUNT)", aggregation: "count" },
          ],
        }],
      },
    ],
  };
  const sandbox = {
    console,
    document: { cookie: "" },
    localStorage: {
      getItem: function (key) { return store.has(key) ? store.get(key) : null; },
      setItem: function (key, value) { store.set(key, String(value)); },
    },
    __LOADED_SHEET: sheet,
    __SHEET_INITIAL_ID: "book",
    SheetDefaults: { getActiveSheetInstance: function () { return null; } },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  for (const file of ["22a_pivot_fields.js", "22a2_pivot_estimate.js", "22d_pivot_saved.js"]) {
    vm.runInContext(fs.readFileSync(path.join(MODULES, file), "utf8"), sandbox, { filename: file });
  }
  return { sandbox, sheet };
}

(function testNativePivotCaptions() {
  const { sandbox, sheet } = loadPivot(null);
  const entries = sandbox.SheetPivotSaved.listEntries(sheet, "book");
  check(entries.length === 1, "native pivot lists once");
  const def = entries[0].definition;
  check(def.rows.length === 1 && def.rows[0].fieldId === "col:0" && def.rows[0].field === "Region",
    "native row field resolves stable col id");
  check(def.values.map(function (v) { return v.field; }).join(",") === "Sales,Cost,OrderID",
    "native data captions strip (AGG) suffix");
  check(def.values.map(function (v) { return v.fieldId; }).join(",") === "col:1,col:2,col:3",
    "native data fields map to source columns");
  check(def.values.map(function (v) { return v.agg; }).join(",") === "SUM,SUM,COUNT",
    "native data fields preserve aggregations");
  const fields = sandbox.SheetPivotFields.extractFields(sheet.worksheets[0], sandbox.SheetPivotFields.parseRange("A1:D4"));
  const reconciled = sandbox.SheetPivotFields.reconcile(def, fields);
  check(reconciled.definition.values.length === 3 && reconciled.invalidated.length === 0,
    "reopened pivot edit keeps values populated");
})();

(function testLegacyLocalDefinitionRepair() {
  const legacy = [{
    id: "pivot:1:Pivot",
    name: "Pivot",
    source: { worksheetIndex: 0, worksheetName: "Sheet1", range: "A1:D4" },
    destination: { worksheetIndex: 1, worksheetName: "Pivot", startCell: "A1" },
    definition: {
      rows: [{ field: "Region" }],
      cols: [],
      values: [{ field: "Sales (SUM)", agg: "SUM" }, { field: "OrderID (COUNT)", agg: "SUM" }],
      filters: [],
    },
  }];
  const { sandbox, sheet } = loadPivot(legacy);
  const entries = sandbox.SheetPivotSaved.listEntries(sheet, "book");
  const values = entries[0].definition.values;
  check(values.length === 2, "legacy local definition keeps values");
  check(values[0].fieldId === "col:1" && values[0].field === "Sales",
    "legacy decorated Sales caption repaired");
  check(values[1].fieldId === "col:3" && values[1].field === "OrderID" && values[1].agg === "COUNT",
    "legacy decorated COUNT caption repaired with aggregation");
})();

(function testNegativeBars() {
  function makeEl(tag) {
    return {
      tagName: String(tag || "div").toUpperCase(), attributes: {},
      style: {}, children: [], innerHTML: "", className: "", title: "",
      setAttribute: function (key, value) { this.attributes[key] = String(value); },
      getAttribute: function (key) { return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null; },
      appendChild: function (child) { this.children.push(child); return child; },
      addEventListener: function () {},
      querySelector: function () { return null; },
      querySelectorAll: function () { return []; },
      remove: function () {},
    };
  }
  const bodyInner = makeEl();
  const doc = {
    body: makeEl(),
    createElement: function (tag) { return makeEl(tag); },
    addEventListener: function () {},
  };
  const chart = {
    id: "chart-4204",
    chart_type: "bar",
    title: "Sales and Cost",
    data_range: "A1:C4",
    label_range: "Sheet1!$A$2:$A$4",
    datasets: [
      { label: "Sales", data: [-40, 80, 50], color: "#2563eb" },
      { label: "Cost", data: [5, 12, 4], color: "#ef4444" },
    ],
    labels: ["East", "West", "East"],
    position: { row: 1, col: 5, width: 400, height: 300 },
  };
  const sandbox = {
    console,
    document: doc,
    setTimeout: function (fn) { fn(); return 1; },
    Intl,
    Number,
    Math,
    String,
    Object,
    Array,
    JSON,
    __LOADED_SHEET: { worksheets: [{ name: "Sheet1", charts: [chart], data: {} }] },
    SheetCore: {
      wsIndex: function () { return 0; },
      getGrid: function () { return { bodyInner }; },
      colX: function () { return 48; },
      rowHeight: function () { return 24; },
    },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(path.join(MODULES, "18_charts.js"), "utf8"), sandbox, { filename: "18_charts.js" });
  const layer = sandbox.SheetChartsRender.renderChart(chart);
  const html = layer && layer.innerHTML || "";
  const bars = (html.match(/<rect x="[^"]+" y="[^"]+" width="[^"]+" height="[^"]+"/g) || [])
    .map(function (rect) { return Number((/width="([^"]+)"/.exec(rect) || [])[1] || 0); })
    .map(function (width, index, widths) {
      const match = /height="([^"]+)"/.exec((html.match(/<rect x="[^"]+" y="[^"]+" width="[^"]+" height="[^"]+"/g) || [])[index] || "");
      return { width: width, height: match ? Number(match[1]) : 0 };
    })
    .filter(function (bar) { return bar.width > 20; });
  check(bars.length === 6, "negative bar chart renders all six bars");
  check(bars.length === 6 && bars.every(function (bar) { return bar.height > 0; }),
    "negative bar keeps a non-zero height");
  check(/(-44|−44)/.test(html), "y axis includes negative ticks");
  check(/role="img"/.test(html) && /aria-label="/.test(html),
    "basic chart SVG exposes role and aria-label");
  const children = layer && layer.children || [];
  const table = children.find(function (el) { return el.tagName === "TABLE"; });
  const toggle = children.find(function (el) { return el.tagName === "BUTTON"; });
  check(Boolean(table) && table.className.indexOf("ss-charting-table") !== -1 &&
    table.children.length === 3, "basic chart includes a data-table alternative");
  check(Boolean(toggle) && toggle.className === "ss-charting-table-toggle" &&
    toggle.getAttribute("aria-expanded") === "false", "data table starts hidden with an accessible toggle");
  const hidden = sandbox.SheetChartsRender.renderChart(Object.assign({}, chart, {
    options: { show_grid: false, show_legend: false, stacked: false },
  }));
  const hiddenHtml = hidden && hidden.innerHTML || "";
  check(!/<line /.test(hiddenHtml), "show_grid:false suppresses basic chart gridlines");
  check(!/>Sales</.test(hiddenHtml) && !/>Cost</.test(hiddenHtml), "show_legend:false suppresses basic chart legend");
})();

(function testStrictRangeValidation() {
  const chartSandbox = {
    console,
    sessionStorage: { getItem: function () { return "0"; } },
    window: { __LOADED_SHEET: { worksheets: [{ name: "Sheet1", data: {} }] }, SheetCore: { wsIndex: function () { return 0; } } },
  };
  chartSandbox.window.window = chartSandbox.window;
  vm.createContext(chartSandbox);
  vm.runInContext(fs.readFileSync(path.join(MODULES, "31_charting_data.js"), "utf8"), chartSandbox, { filename: "31_charting_data.js" });
  const SD = chartSandbox.window.SheetChartingData;
  check(Boolean(SD.parseRange("A1:C4")), "chart range parser accepts ordered multi-cell range");
  check(SD.parseRange("NOTARANGE") === null, "chart range parser rejects bad syntax");
  check(SD.parseRange("C4:A1") === null, "chart range parser rejects reversed range");
  check(SD.parseRange("A1:A1") === null, "chart range parser rejects single-cell range");
  check(SD.parseRange("Sheet1!A1:C4") !== null, "chart range parser accepts sheet-qualified range");

  const pivotSandbox = { console };
  pivotSandbox.window = pivotSandbox;
  vm.createContext(pivotSandbox);
  vm.runInContext(fs.readFileSync(path.join(MODULES, "22a_pivot_fields.js"), "utf8"), pivotSandbox, { filename: "22a_pivot_fields.js" });
  const F = pivotSandbox.SheetPivotFields;
  check(Boolean(F.parseRange("A1:D4")), "pivot range parser accepts ordered range");
  check(Boolean(F.parseRange("A1:A4")), "pivot range parser accepts one-column header+data range");
  check(F.parseRange("C4:A1") === null, "pivot range parser rejects reversed range");
  check(F.parseRange("A1:A1") === null, "pivot range parser rejects single-cell range");
  check(F.parseRange("A1:D1") === null, "pivot range parser rejects header-only row");

  const REPO = path.resolve(SUITE, "..", "..", "..");
  const validation = fs.readFileSync(
    path.join(REPO, "botserver/crates/botsheet/src/handlers/data_ops/charts_validation.rs"), "utf8");
  const charts = fs.readFileSync(
    path.join(REPO, "botserver/crates/botsheet/src/handlers/data_ops/charts.rs"), "utf8");
  const resolve = fs.readFileSync(
    path.join(REPO, "botserver/crates/botsheet/src/handlers/pivot/resolve.rs"), "utf8");
  check(validation.includes("chart_invalid_type") && validation.includes("chart_invalid_range") &&
    validation.includes("chart_empty_range"), "chart validation defines typed 4xx codes");
  check(validation.includes("end.0 < start.0 || end.1 < start.1") &&
    validation.includes("\"pie\""), "chart validation rejects reversed ranges and unsupported types");
  check(charts.includes("validate_create_request(&req, &sheet.worksheets)?") &&
    charts.includes("validate_update_request(&req, &sheet.worksheets)?") &&
    charts.includes("validate_resolved_chart(&resolved)?"),
    "chart handlers validate before persistence");
  check(resolve.includes("pivot_invalid_range"), "pivot range refusal carries a typed error code");
  const emit = fs.readFileSync(
    path.join(REPO, "botserver/crates/botsheet/src/storage/xlsx_chart_emit.rs"), "utf8");
  const model = fs.readFileSync(
    path.join(REPO, "botserver/crates/botsheet/src/storage/chart_read/chart_model.rs"), "utf8");
  check(emit.includes("if !chart.options.show_legend") &&
    emit.includes("position == \"l\" && chart.options.show_grid"),
    "chart export honors show_legend/show_grid flags");
  check(model.includes("show_grid: parsed.show_grid") &&
    model.includes("show_legend: parsed.legend_pos.is_some()"),
    "chart reimport derives option flags without forced grid drift");

  const picker = fs.readFileSync(path.join(MODULES, "37_charting_picker.js"), "utf8");
  check(picker.includes("show_legend: legendSelect.value !== \"none\"") &&
    picker.includes("show_grid: source.options") &&
    picker.includes("stacked: selectedType === \"stacked-bar\""),
    "advanced picker submits explicit show_legend/show_grid/stacked options");
  const editor = fs.readFileSync(path.join(MODULES, "18a_chart_editor.js"), "utf8");
  check(editor.includes("data-invalid-range") && editor.includes("sheet-charting-status-invalid-range"),
    "basic chart editor refuses invalid ranges before applying");
})();

if (failures.length) {
  console.error("#4204 chart/pivot gap offline checks failed: " + failures.length + " (passed " + passed + ")");
  process.exit(1);
}
console.log("#4204 chart/pivot gap offline checks passed: " + passed);
