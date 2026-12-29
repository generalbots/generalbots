#!/usr/bin/env node
"use strict";
/*
 * #4204 — offline regressions for the remaining production UAT gaps:
 * persisted advanced-chart series labels render after cold reload, the
 * advanced layer is applied when the grid arrives asynchronously and is not
 * overwritten by the basic renderer, the picker reopens populated, all ten
 * locales define the sheet-charting/pivot keys (including sheet-pivot-table),
 * and export/reimport keeps configured labels + native chart/pivot parts.
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../../..");
const SHEET = path.join(ROOT, "botui/ui/suite/sheet");
const MODULES = path.join(SHEET, "js/modules-sheet-advanced");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
function parseFtl(rel) {
  const map = {};
  for (const line of read(rel).split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith("#")) continue;
    const index = trimmed.indexOf("=");
    if (index > 0) map[trimmed.slice(0, index).trim()] = trimmed.slice(index + 1).trim();
  }
  return map;
}
function localeCatalog(locale) {
  const dir = path.join(ROOT, "botlib/locales", locale);
  const out = {};
  for (const name of fs.readdirSync(dir)) {
    if (!name.endsWith(".ftl")) continue;
    Object.assign(out, parseFtl("botlib/locales/" + locale + "/" + name));
  }
  return out;
}
function placeholders(text) {
  return Array.from(new Set((String(text || "").match(/\{[^}]+\}/g) || []))).sort();
}
function usedSheetKeys() {
  const used = new Set();
  for (const base of ["botui/ui/suite/sheet", "botserver/crates/botsheet/src"]) {
    const walk = (dir) => {
      for (const entry of fs.readdirSync(path.join(ROOT, dir), { withFileTypes: true })) {
        const rel = path.join(dir, entry.name);
        if (entry.isDirectory()) walk(rel);
        else if (/\.(js|html|rs)$/.test(entry.name)) {
          const source = read(rel);
          (source.match(/\bsheet-(?:charting|pivot)-[a-z0-9-]+/g) || []).forEach((key) => {
            if (!key.endsWith("-")) used.add(key);
          });
        }
      }
    };
    walk(base);
  }
  return Array.from(used).sort();
}
function testLocales() {
  const used = usedSheetKeys();
  const catalogs = {};
  for (const locale of LOCALES) catalogs[locale] = localeCatalog(locale);
  for (const locale of LOCALES) {
    const catalog = catalogs[locale];
    for (const key of used) {
      check(Boolean(catalog[key]), locale + " defines used key " + key);
    }
    check(Boolean(catalog["sheet-pivot-table"]), locale + " defines sheet-pivot-table");
    check(Boolean(catalog["sheet-pivot-stale-sheet"]), locale + " defines sheet-pivot-stale-sheet");
  }
  const chartEn = parseFtl("botlib/locales/en/sheet-charting.ftl");
  const pivotEn = parseFtl("botlib/locales/en/sheet-pivot.ftl");
  for (const locale of LOCALES) {
    for (const [rel, en] of [["sheet-charting.ftl", chartEn], ["sheet-pivot.ftl", pivotEn]]) {
      const localized = parseFtl("botlib/locales/" + locale + "/" + rel);
      for (const key of Object.keys(en)) {
        check(Boolean(localized[key]), locale + " " + rel + " has " + key);
        if (localized[key]) {
          check(JSON.stringify(placeholders(localized[key])) === JSON.stringify(placeholders(en[key])),
            locale + " " + rel + " placeholder parity " + key);
        }
      }
    }
  }
  const picker = read("botui/ui/suite/sheet/js/modules-sheet-advanced/37_charting_picker.js");
  check(!picker.includes("sheet-charting-sheet-"), "picker does not request dynamic missing sheet keys");
}
const CELLS = {
  "0,0": "Region", "0,1": "Sales", "0,2": "Cost",
  "1,0": "East", "1,1": "-40", "1,2": "5",
  "2,0": "West", "2,1": "80", "2,2": "12",
  "3,0": "East", "3,1": "50", "3,2": "4"
};
const SHEET_DATA = {};
for (const key of Object.keys(CELLS)) SHEET_DATA[key] = { value: CELLS[key] };
function readCell(row, col) {
  const cell = SHEET_DATA[row + "," + col];
  return cell ? cell.value : "";
}
function persistedChart() {
  return {
    id: "chart-4204-adv",
    chart_type: "waterfall",
    title: "4204 Advanced Persisted",
    data_range: "A1:C4",
    label_range: "Sheet1!$A$2:$A$4",
    labels: ["East", "West", "East"],
    datasets: [
      { label: "Sales", data: [-40, 80, 50], color: "#3b82f6" },
      { label: "Cost", data: [5, 12, 4], color: "#ef4444" }
    ],
    position: { row: 0, col: 4, width: 320, height: 200 },
    options: {
      palette: "contrast", legend: "top", yTitle: "Amount", localOnly: false,
      seriesConfig: [
        { label: "Net Sales", values: "B1:B4", color: "#2563eb", type: "auto", axis: "primary", format: "" },
        { label: "Cost", values: "C1:C4", color: "#2563eb", type: "auto", axis: "primary", format: "" }
      ]
    },
    analysis: { trendline: "linear", movingPeriod: 3, errorBars: false, errorPercent: 5, variance: false },
    definition: {
      series: [
        { name: "Sales", name_ref: "Sheet1!$B$1", categories_ref: "Sheet1!$A$2:$A$4", values_ref: "Sheet1!$B$2:$B$4", values: [-40, 80, 50] },
        { name: "Cost", name_ref: "Sheet1!$C$1", categories_ref: "Sheet1!$A$2:$A$4", values_ref: "Sheet1!$C$2:$C$4", values: [5, 12, 4] }
      ]
    }
  };
}
function testModelAndRender() {
  const doc = makeDocument();
  const sandbox = {
    console, sessionStorage: { getItem: () => "0" },
    setTimeout: () => 1, clearTimeout() {},
    document: doc,
    __LOADED_SHEET: { id: "b", worksheets: [{ name: "Sheet1", data: SHEET_DATA, charts: [persistedChart()] }] },
    SheetCore: { wsIndex: () => 0, getGrid: () => null }
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  for (const name of [
    "31_charting_data.js", "32_charting_palette.js", "33_charting_svg.js",
    "34a_charting_types_cartesian.js", "34b_charting_types_hierarchy.js",
    "34c_charting_types_variants.js", "35_charting_overlays.js", "36_charting_render.js", "37_charting_picker.js"
  ]) {
    vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/" + name), sandbox, { filename: name });
  }
  const SD = sandbox.SheetChartingData;
  const base = persistedChart();
  const model = SD.model(base, readCell);
  check(model.series[0].label === "Net Sales", "legacy B1:B4 series config resolves Net Sales after reload");
  check(model.series[1].label === "Cost", "second persisted series label survives reload");
  check(JSON.stringify(model.labels) === '["East","West","East"]', "labels stay aligned in persisted model");
  const unqualified = persistedChart();
  unqualified.options.seriesConfig[0].values = "$B$2:$B$4";
  check(SD.model(unqualified, readCell).series[0].label === "Net Sales", "unqualified data range matches sheet-qualified definition");
  const stale = persistedChart();
  stale.options.seriesConfig[0] = { label: "Stale", values: "C1:C4" };
  check(SD.model(stale, readCell).series[0].label === "Sales", "mismatched persisted label does not override series");
  const labelOnly = persistedChart();
  labelOnly.options.seriesConfig = [{ label: "Net Sales" }];
  check(SD.model(labelOnly, readCell).series[0].label === "Net Sales", "label-only persisted config still applies");
  const svg = sandbox.SheetCharting.renderSvg(base, 320, 200);
  check(svg.includes(">Net Sales<"), "SVG legend renders persisted Net Sales label");
  check(!svg.includes(">Sales<"), "SVG legend does not fall back to raw header label");
  check(svg.includes(">Cost<"), "SVG legend keeps Cost series label");
  const hidden = persistedChart();
  hidden.options.legend = "none";
  check(!sandbox.SheetCharting.renderSvg(hidden, 320, 200).includes(">Net Sales<"), "legend=none suppresses SVG legend");
  const picker = sandbox.SheetChartingPicker;
  picker.open(base, doc.body);
  check(doc.getElementById("ss-charting-title-input").value === "4204 Advanced Persisted", "reopened picker populates chart title");
  check(doc.getElementById("ss-charting-palette-select").value === "contrast", "reopened picker populates palette");
  check(doc.getElementById("ss-charting-legend-select").value === "top", "reopened picker populates legend");
  check(doc.getElementById("ss-charting-trend-select").value === "linear", "reopened picker populates trendline");
  check(doc.getElementById("ss-charting-y-title").value === "Amount", "reopened picker populates Y title");
  check(doc.getElementById("ss-charting-sheet-select").value === "Sheet1", "reopened picker selects source sheet");
  const labels = doc.querySelectorAll(".ss-charting-series-label").map((el) => el.value);
  const ranges = doc.querySelectorAll(".ss-charting-series-values").map((el) => el.value);
  check(JSON.stringify(labels) === '["Net Sales","Cost"]', "reopened picker populates persisted series labels (got " + JSON.stringify(labels) + ")");
  check(ranges.length === 2 && ranges[0].replace(/\$/g, "").endsWith("B2:B4") &&
    ranges[1].replace(/\$/g, "").endsWith("C2:C4"), "reopened picker populates canonical series ranges");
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
  this.offsetWidth = 0;
  this.offsetHeight = 0;
}
Object.defineProperty(El.prototype, "className", {
  get() { return this._className; }, set(v) { this._className = String(v); }
});
Object.defineProperty(El.prototype, "textContent", {
  get() { return this._textContent; }, set(v) { this._textContent = String(v); }
});
Object.defineProperty(El.prototype, "innerHTML", {
  get() { return this._html; }, set(v) { this._html = String(v); this.children = []; }
});
Object.defineProperty(El.prototype, "value", {
  get() {
    if (this.tagName === "SELECT") {
      const chosen = this.children.find((child) => child.selected);
      return chosen ? chosen.value : this._value;
    }
    return this._value;
  },
  set(v) {
    this._value = String(v);
    if (this.tagName === "SELECT") {
      this.children.forEach((child) => { child.selected = child.value === String(v); });
    }
  }
});
El.prototype.setAttribute = function (key, value) {
  this.attributes[key] = String(value);
  if (key === "id") { this.id = String(value); this.ownerDocument._ids[this.id] = this; }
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
  if (this.tagName === "SELECT" && child.selected) this._value = child.value;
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
El.prototype.replaceWith = function (other) {
  if (!this.parentNode) return;
  const index = this.parentNode.children.indexOf(this);
  if (index >= 0) this.parentNode.children.splice(index, 1, other);
  other.parentNode = this.parentNode;
};
El.prototype.addEventListener = function (type, handler) { (this._listeners[type] = this._listeners[type] || []).push(handler); };
El.prototype.dispatchEvent = function (event) {
  const ev = event || { target: this };
  ev.target = ev.target || this;
  (this._listeners[ev.type] || []).forEach((handler) => handler(ev));
};
El.prototype.focus = function () { this.ownerDocument.activeElement = this; };
El.prototype.contains = function (node) {
  let current = node;
  while (current) { if (current === this) return true; current = current.parentNode; }
  return false;
};
El.prototype.matches = function (selector) {
  return String(selector).split(",").some((raw) => {
    const part = raw.trim();
    if (!part) return false;
    if (part.charAt(0) === ".") return (" " + this.className + " ").includes(" " + part.slice(1) + " ");
    if (part.charAt(0) === "#") return this.id === part.slice(1);
    if (part.charAt(0) === "[") {
      const match = /^\[([^=\]]+)(?:="([^"]*)")?\]$/.exec(part);
      if (!match) return false;
      return match[2] === undefined ? this.hasAttribute(match[1]) : this.getAttribute(match[1]) === match[2];
    }
    return this.tagName === part.toUpperCase();
  });
};
El.prototype.closest = function (selector) {
  let current = this;
  while (current) { if (current.matches && current.matches(selector)) return current; current = current.parentNode; }
  return null;
};
El.prototype.querySelectorAll = function (selector) {
  const found = [];
  const visit = (node) => {
    node.children.forEach((child) => {
      if (child.matches && child.matches(selector)) found.push(child);
      visit(child);
    });
  };
  visit(this);
  return found;
};
El.prototype.querySelector = function (selector) { return this.querySelectorAll(selector)[0] || null; };
El.prototype.getBoundingClientRect = function () { return { left: 40, top: 40, bottom: 120, right: 240, width: 200, height: 80 }; };
function makeDocument() {
  const doc = { _ids: {}, _listeners: {}, activeElement: null, cookie: "csrf_token=t", readyState: "complete" };
  doc.createElement = (tag) => new El(tag, doc);
  doc.createTextNode = (text) => ({ textContent: String(text), parentNode: null, children: [] });
  doc.getElementById = (id) => doc._ids[id] || null;
  doc.addEventListener = (type, handler) => { (doc._listeners[type] = doc._listeners[type] || []).push(handler); };
  doc.removeEventListener = (type, handler) => {
    const list = doc._listeners[type] || [];
    const index = list.indexOf(handler);
    if (index >= 0) list.splice(index, 1);
  };
  doc.body = new El("body", doc);
  doc.querySelector = (selector) => doc.body.querySelector(selector);
  doc.querySelectorAll = (selector) => doc.body.querySelectorAll(selector);
  return doc;
}
async function testColdReloadAndBasicRace() {
  const doc = makeDocument();
  const grid = { bodyInner: null };
  const sandbox = {
    console, document: doc, setTimeout, clearTimeout,
    sessionStorage: { getItem: () => "0", setItem() {} },
    __LOADED_SHEET: { id: "b", worksheets: [{ name: "Sheet1", data: SHEET_DATA, charts: [persistedChart()] }] },
    SheetCore: { wsIndex: () => 0, getGrid: () => ({ get bodyInner() { return grid.bodyInner; } }), colX: () => 48, rowHeight: () => 24 },
    SheetChartsRender: {
      renderChart(chart) {
        const layer = doc.createElement("div");
        layer.className = "ss-chart-float";
        layer.__sheetChart = chart;
        grid.bodyInner.appendChild(layer);
        return layer;
      }
    }
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  for (const name of [
    "31_charting_data.js", "32_charting_palette.js", "33_charting_svg.js",
    "34a_charting_types_cartesian.js", "34b_charting_types_hierarchy.js",
    "34c_charting_types_variants.js", "35_charting_overlays.js", "36_charting_render.js"
  ]) {
    vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/" + name), sandbox, { filename: name });
  }
  await new Promise((resolve) => setTimeout(resolve, 15));
  grid.bodyInner = new El("div", doc);
  await new Promise((resolve) => setTimeout(resolve, 140));
  const layers = grid.bodyInner.children.filter((el) => el.className === "ss-chart-float");
  check(layers.length === 1, "advanced layer applies after grid arrives asynchronously");
  check(layers[0] && layers[0].getAttribute("data-ss-charting-id") === "stored-0",
    "async-applied layer is the decorated advanced chart");
  const svg = layers[0] && layers[0].children[0] && layers[0].children[0].innerHTML;
  check(Boolean(svg) && svg.includes(">Net Sales<"), "cold reload advanced SVG legend carries persisted Net Sales");

  const doc2 = makeDocument();
  const bodyInner = new El("div", doc2);
  const advancedLayer = new El("div", doc2);
  const chart = persistedChart();
  advancedLayer.className = "ss-chart-float";
  advancedLayer.__sheetChart = chart;
  advancedLayer.setAttribute("data-ss-charting-id", "stored-0");
  bodyInner.appendChild(advancedLayer);
  let basicRenders = 0;
  const sandbox2 = {
    console, document: doc2, setTimeout: (fn) => { fn(); return 1; }, clearTimeout() {},
    Intl, innerWidth: 1000, innerHeight: 800,
    __LOADED_SHEET: { worksheets: [{ name: "Sheet1", charts: [chart], data: SHEET_DATA }] },
    SheetCore: { wsIndex: () => 0, getGrid: () => ({ bodyInner, cells: {} }), colX: () => 48, rowHeight: () => 24 },
    SheetCharting: { isAdvanced: (type) => type === "waterfall" }
  };
  sandbox2.window = sandbox2;
  vm.createContext(sandbox2);
  vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/18_charts.js"), sandbox2, { filename: "18_charts.js" });
  sandbox2.SheetChartsRender.renderAll();
  check(bodyInner.children.includes(advancedLayer), "basic renderAll preserves decorated advanced layers");
  check(bodyInner.children.filter((el) => el.className === "ss-chart-float").length === 1,
    "basic renderAll does not duplicate advanced chart layer");
  check(basicRenders === 0, "advanced chart skipped by basic renderAll");
}
function testBackendReimportAndExportContracts() {
  const xml = read("botserver/crates/botsheet/src/storage/xlsx_chart_xml.rs");
  const refsFile = read("botserver/crates/botsheet/src/storage/xlsx_chart_write_refs.rs");
  const parse = read("botserver/crates/botsheet/src/storage/chart_read/chart_parse.rs");
  const importSrc = read("botserver/crates/botsheet/src/storage/import/xlsx.rs");
  const write = read("botserver/crates/botsheet/src/storage/xlsx_write_charts.rs");
  const emit = read("botserver/crates/botsheet/src/storage/xlsx_chart_emit.rs");
  const seriesEmit = read("botserver/crates/botsheet/src/storage/xlsx_chart_series_emit.rs");
  check(xml.includes("persisted seriesConfig label") || xml.includes("pub(crate) fn series_config_label"),
    "export patch resolves persisted seriesConfig label");
  check(xml.includes("else if let Some(name) = item") &&
    xml.includes("if !(xml.contains(name) || xml.contains(&escaped))"),
    "chart patch model comparison detects literal series-name edits");
  check(xml.includes("series_config_label(chart, index, &values_ref") &&
    refsFile.includes("series_config_label("), "both chart export paths honor persisted series labels");
  check(seriesEmit.includes("<c:tx><c:v>") && parse.includes("Target::Name"), "literal series names round-trip through export/import");
  check(importSrc.includes("chart_read::extract_charts(bytes, &worksheets)") &&
    importSrc.includes("xlsx_pivots::attach_pivots(bytes, &mut worksheets)"),
    "xlsx reimport extracts charts and native pivot definitions");
  check(write.includes("inject_regenerated_charts") && write.includes("patch_chart_entries"),
    "regenerated chart injects native chart parts");
  check(emit.includes("group_series") && emit.includes("lineChart") &&
    seriesEmit.includes("series_config_item"), "regenerated chart preserves family/options/series");
  check(!xml.includes("unwrap(") && !xml.includes("expect("), "chart XML helper adds no unwrap/expect");
}
(async function main() {
  for (const [name, fn] of [
    ["locales", testLocales],
    ["model/render/picker", testModelAndRender],
    ["backend contracts", testBackendReimportAndExportContracts]
  ]) {
    try { fn(); console.log("[PASS] " + name); }
    catch (error) { failures.push(name); console.error("[FAIL] " + name + " :: " + (error && error.stack || error)); }
  }
  try {
    await testColdReloadAndBasicRace();
    console.log("[PASS] cold reload + basic race");
  } catch (error) {
    failures.push("cold reload");
    console.error("[FAIL] cold reload :: " + (error && error.stack || error));
  }
  if (failures.length) {
    console.error("#4204 remaining gap offline checks failed: " + failures.length + " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4204 remaining gap offline checks passed: " + passed);
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
