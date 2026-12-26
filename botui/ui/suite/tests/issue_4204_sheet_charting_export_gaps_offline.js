#!/usr/bin/env node
"use strict";
/*
 * #4204 — offline regressions for the Sheet charting/export UI gaps:
 * all sheet-charting-* keys in all 10 catalogs, bounded sparse/large chart
 * reads, export-menu pointer stacking above the desktop shell, chart/pivot
 * keyboard and ARIA affordances, and save dedupe/two-tab interrupted handling.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const SHEET = path.join(ROOT, "botui/ui/suite/sheet");
const MODULES = path.join(SHEET, "js/modules-sheet-advanced");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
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
function placeholders(text) {
  return Array.from(new Set((text.match(/\{[^}]+\}/g) || []))).sort();
}
function scanUsedChartKeys() {
  const used = new Set();
  const walk = (dir) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) walk(full);
      else if (/\.(js|html)$/.test(entry.name)) {
        const source = fs.readFileSync(full, "utf8");
        const matches = source.match(/sheet-charting-[a-z0-9-]+/g) || [];
        matches.forEach((key) => {
          if (!key.endsWith("-")) used.add(key);
        });
      }
    }
  };
  walk(SHEET);
  return Array.from(used).sort();
}
function testLocaleKeys() {
  const used = scanUsedChartKeys();
  const en = parseFtl("botlib/locales/en/sheet-charting.ftl");
  for (const key of used) {
    check(Object.prototype.hasOwnProperty.call(en, key), "en chart catalog defines used key " + key);
  }
  check(placeholders(en["sheet-charting-range-highlight"]).includes("{range}"), "range highlight keeps {range}");
  check(placeholders(en["sheet-charting-status-too-large"]).includes("{max}"), "too-large status keeps {max}");
  for (const key of ["sheet-charting-add-series", "sheet-charting-axis-primary", "sheet-charting-legend-auto",
    "sheet-charting-series-type-auto", "sheet-charting-source-sheet", "sheet-charting-transpose"]) {
    check(Boolean(en[key]), "en chart catalog includes " + key);
  }
  for (const locale of LOCALES) {
    const cat = parseFtl("botlib/locales/" + locale + "/sheet-charting.ftl");
    for (const key of Object.keys(en)) {
      check(Boolean(cat[key]), locale + " chart catalog has " + key);
      if (cat[key]) check(JSON.stringify(placeholders(cat[key])) === JSON.stringify(placeholders(en[key])),
        locale + " placeholder parity for " + key);
    }
  }
  const saveEn = parseFtl("botlib/locales/en/sheet-save-status.ftl");
  check(Boolean(saveEn["sheet-save-status-external-tab"]), "en save status has external-tab key");
  for (const locale of LOCALES) {
    const cat = parseFtl("botlib/locales/" + locale + "/sheet-save-status.ftl");
    check(Boolean(cat["sheet-save-status-external-tab"]), locale + " save status has external-tab key");
  }
}
function testBoundedChartReads() {
  const sandbox = {
    console: console,
    sessionStorage: { getItem: () => "0", setItem: () => {} },
  };
  sandbox.window = sandbox;
  sandbox.__LOADED_SHEET = { worksheets: [{ name: "Sheet1", data: {} }] };
  sandbox.SheetCore = { wsIndex: () => 0 };
  vm.createContext(sandbox);
  vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/31_charting_data.js"), sandbox,
    { filename: "31_charting_data.js" });
  const SD = sandbox.SheetChartingData;
  check(SD.MAX_RANGE_CELLS > 0 && SD.MAX_RANGE_ROWS > 0, "chart data exposes bounded limits");
  check(SD.parseRef("A1048576") && SD.parseRef("A1048576").row === 1048575, "parseRef accepts last Excel row");
  check(SD.parseRef("A1048577") === null, "parseRef rejects row beyond Excel limit");
  check(SD.parseRef("XFE1") === null, "parseRef rejects column beyond Excel limit");
  const started = Date.now();
  const huge = SD.bindRange("A1:XFD1048576");
  check(huge.tooLarge === true && huge.truncated === true && huge.series.length === 0,
    "huge range returns bounded too-large result without reading cells");
  check(Date.now() - started < 1000, "huge range check is fast");
  const tall = SD.bindRange("A1:B100001");
  check(tall.tooLarge === true, "tall range is capped at MAX_RANGE_ROWS");
  const multi = SD.bindRange("A1:Z5000,B1:Z5000");
  check(multi.tooLarge === true, "multi-area total cells are capped");
  let calls = 0;
  const sparse = SD.bindRange("A1:B4", {
    header: true, labelColumn: true,
    readCell: (r, c) => {
      calls += 1;
      if (r === 0) return c === 0 ? "Label" : "Value";
      if (r === 1) return c === 0 ? "A" : "10";
      if (r === 2) return c === 0 ? "B" : "";
      return c === 0 ? "C" : "20";
    },
  });
  check(sparse.labels.join(",") === "A,B,C", "sparse labels stay aligned");
  check(sparse.series.length === 1 && sparse.series[0].label === "Value", "sparse series header resolves");
  check(JSON.stringify(sparse.series[0].data) === "[10,null,20]", "sparse blanks stay null without dropping rows");
  check(calls <= 16, "sparse range only reads its bounded cells");
  let visits = 0;
  const limited = SD.seriesRangeValues("A1:A500000", () => { visits += 1; return "1"; });
  check(visits === SD.MAX_RANGE_CELLS, "series range walk stops at MAX_RANGE_CELLS");
  check(limited.length === SD.MAX_RANGE_CELLS, "series range values are bounded");
  const persisted = SD.model({ data_range: "A1:B2", definition: { series: [{ name: "Sales", name_ref: "B1", categories_ref: "A2:A2", values_ref: "B2:B2", values: [5] }] }, options: { seriesConfig: [{ label: "Net Sales" }] } });
  check(persisted.series[0].label === "Net Sales", "persisted series label overrides live header after reload");
  const picker = read("botui/ui/suite/sheet/js/modules-sheet-advanced/37_charting_picker.js");
  check(picker.includes('label("sheet-charting-status-too-large"'), "picker reports too-large ranges");
  check(picker.includes("currentBound.tooLarge"), "picker disables apply for too-large ranges");
  check(read("botui/ui/suite/sheet/js/modules-sheet-advanced/03_charts.js").includes("bound.tooLarge"), "basic chart modal reports too-large ranges");
}
class FakeEl {
  constructor(tag, doc) {
    this.tagName = String(tag || "div").toUpperCase();
    this.ownerDocument = doc;
    this.id = "";
    this.className = "";
    this.attributes = {};
    this.style = {};
    this.children = [];
    this.parentNode = null;
    this.parentElement = null;
    this.listeners = {};
    this._text = "";
    this._html = "";
    this.tabIndex = 0;
    this.disabled = false;
    this.hidden = false;
    this.offsetWidth = 0;
    this.offsetHeight = 0;
  }
  get firstChild() { return this.children[0] || null; }
  get textContent() { return this._text; }
  set textContent(v) { this._text = String(v); }
  get innerHTML() { return this._html; }
  set innerHTML(v) { this._html = String(v); }
  setAttribute(k, v) {
    this.attributes[k] = String(v);
    if (k === "id") { this.id = String(v); this.ownerDocument._ids[this.id] = this; }
  }
  getAttribute(k) { return Object.prototype.hasOwnProperty.call(this.attributes, k) ? this.attributes[k] : null; }
  removeAttribute(k) { delete this.attributes[k]; }
  appendChild(child) {
    child.parentNode = this;
    child.parentElement = this;
    this.children.push(child);
    if (child.id) this.ownerDocument._ids[child.id] = child;
    return child;
  }
  insertBefore(child, ref) {
    child.parentNode = this;
    child.parentElement = this;
    const index = ref ? this.children.indexOf(ref) : -1;
    if (index >= 0) this.children.splice(index, 0, child);
    else this.children.push(child);
    if (child.id) this.ownerDocument._ids[child.id] = child;
    return child;
  }
  removeChild(child) {
    const index = this.children.indexOf(child);
    if (index >= 0) this.children.splice(index, 1);
    child.parentNode = null;
    child.parentElement = null;
    if (child.id && this.ownerDocument._ids[child.id] === child) delete this.ownerDocument._ids[child.id];
    return child;
  }
  remove() { if (this.parentNode) this.parentNode.removeChild(this); }
  addEventListener(type, handler) { (this.listeners[type] = this.listeners[type] || []).push(handler); }
  removeEventListener() {}
  dispatchEvent(event) {
    event.target = event.target || this;
    event.preventDefault = event.preventDefault || function () { event.defaultPrevented = true; };
    event.stopPropagation = event.stopPropagation || function () { event.stopped = true; };
    event.stopImmediatePropagation = event.stopImmediatePropagation || function () { event.stopped = true; };
    (this.listeners[event.type] || []).forEach((handler) => handler(event));
    return !event.defaultPrevented;
  }
  focus() { this.ownerDocument.activeElement = this; }
  contains(node) {
    let cur = node;
    while (cur) { if (cur === this) return true; cur = cur.parentNode; }
    return false;
  }
  closest(selector) {
    let cur = this;
    while (cur) { if (cur.matches && cur.matches(selector)) return cur; cur = cur.parentElement; }
    return null;
  }
  matches(selector) {
    return String(selector).split(",").some((part) => {
      part = part.trim();
      if (part.startsWith(".")) return (" " + this.className + " ").includes(" " + part.slice(1) + " ");
      if (part.startsWith("#")) return this.id === part.slice(1);
      const attr = /^\[([^=\]]+)(?:="([^"]*)")?\]$/.exec(part);
      if (attr) return attr[2] === undefined ? this.getAttribute(attr[1]) !== null : this.getAttribute(attr[1]) === attr[2];
      return this.tagName === part.toUpperCase();
    });
  }
  querySelectorAll(selector) {
    const out = [];
    const visit = (node) => {
      node.children.forEach((child) => {
        if (child.matches && child.matches(selector)) out.push(child);
        visit(child);
      });
    };
    visit(this);
    return out;
  }
  querySelector(selector) { return this.querySelectorAll(selector)[0] || null; }
  getBoundingClientRect() { return { left: 100, top: 100, bottom: 124, right: 200, width: 100, height: 24 }; }
}
function testExportMenuStackingAndKeyboard() {
  const doc = {
    _ids: {},
    _listeners: {},
    activeElement: null,
    createElement: (tag) => new FakeEl(tag, doc),
    getElementById: (id) => doc._ids[id] || null,
    addEventListener(type, handler) { (doc._listeners[type] = doc._listeners[type] || []).push(handler); },
    removeEventListener(type, handler) {
      const list = doc._listeners[type] || [];
      const index = list.indexOf(handler);
      if (index >= 0) list.splice(index, 1);
    },
  };
  doc.body = new FakeEl("body", doc);
  doc.documentElement = new FakeEl("html", doc);
  doc.body.id = "body";
  const build = new FakeEl("div", doc);
  build.style.zIndex = "400";
  const win = new FakeEl("div", doc);
  win.className = "window-element-glass";
  win.style.zIndex = "101";
  const app = new FakeEl("div", doc);
  app.id = "sheet-app";
  const right = new FakeEl("div", doc);
  right.className = "toolbar-right";
  app.appendChild(right);
  win.appendChild(app);
  build.appendChild(win);
  doc.body.appendChild(build);
  const sandbox = {
    console, document: doc, setTimeout: (fn) => { fn(); return 1; }, clearTimeout: () => {},
    innerWidth: 1200, innerHeight: 800,
    getComputedStyle: () => ({ getPropertyValue: (name) => name === "--z-dropdown" ? "1000" : "" }),
  };
  sandbox.window = sandbox;
  sandbox.URL = { createObjectURL: () => "blob:x", revokeObjectURL: () => {} };
  vm.createContext(sandbox);
  vm.runInContext(read("botui/ui/suite/sheet/js/modules-sheet-advanced/12_export.js"), sandbox,
    { filename: "12_export.js" });
  const anchor = doc.getElementById("exportSheetBtn");
  check(Boolean(anchor) && anchor.parentElement === right, "wire creates the export trigger in the toolbar");
  sandbox.SheetExportMenu.open(anchor);
  let menu = doc.getElementById("sheet-export-menu");
  check(Boolean(menu), "export menu opens as a body portal");
  check(menu && Number(menu.style.zIndex) > 400,
    "export menu stacks above the desktop .build-container z-index 400 (got " + (menu && menu.style.zIndex) + ")");
  check(menu && Number(menu.style.zIndex) >= 1000, "export menu uses at least the dropdown z token");
  check(menu && String(menu.style.cssText || "").includes("pointer-events:auto"), "export menu accepts pointer events");
  const items = menu ? menu.querySelectorAll('[role="menuitem"]') : [];
  check(items.length === 7, "export menu exposes seven menuitem entries");
  check(doc.activeElement === items[0], "first export item receives focus");
  menu.dispatchEvent({ type: "keydown", key: "ArrowDown" });
  check(doc.activeElement === items[1], "ArrowDown moves focus in export menu");
  (doc._listeners.keydown || []).forEach((handler) => handler({
    key: "Escape", preventDefault() {}, stopPropagation() {},
  }));
  check(!doc.getElementById("sheet-export-menu"), "Escape closes the export menu");
  check(doc.activeElement === anchor, "Escape restores focus to the export trigger");

  anchor.dispatchEvent({ type: "keydown", key: "ArrowDown" });
  menu = doc.getElementById("sheet-export-menu");
  check(Boolean(menu), "ArrowDown on the export trigger opens the menu");
  if (menu) menu.remove();
  check(doc.getElementById("exportSheetBtn"), "export trigger remains wired after closing");

  // A higher inline window z-index still wins over the dropdown floor.
  win.style.zIndex = "1500";
  sandbox.SheetExportMenu.open(anchor);
  menu = doc.getElementById("sheet-export-menu");
  check(menu && menu.style.zIndex === "1501", "export menu follows a higher owning window z-index");
  sandbox.SheetExportMenu.close(false);
}
function testChartAndPivotAccessibilitySources() {
  const editor = read("botui/ui/suite/sheet/js/modules-sheet-advanced/18a_chart_editor.js");
  check(editor.includes('setAttribute("aria-modal", "true")'), "editor is aria-modal");
  check(editor.includes('"Tab"') && editor.includes("last.focus()"), "basic chart editor traps Tab");
  check(editor.includes("restoreFocus") && editor.includes("event.key === \"Escape\""), "basic chart editor restores focus on Escape");
  const render = read("botui/ui/suite/sheet/js/modules-sheet-advanced/36_charting_render.js");
  check(render.includes("layer.tabIndex = 0"), "advanced chart layer is focusable");
  check(render.includes('["Enter", " ", "F2"]') || render.includes('event.key !== "Enter"'), "advanced chart layer opens editor from keyboard");
  const charts = read("botui/ui/suite/sheet/js/modules-sheet-advanced/18_charts.js");
  check(charts.includes("layer.tabIndex = 0"), "basic chart layer is keyboard focusable");
  check(charts.includes('["Enter", " ", "F2"]'), "basic chart layer opens editor from keyboard");
  const picker = read("botui/ui/suite/sheet/js/modules-sheet-advanced/37_charting_picker.js");
  check(picker.includes("option.tabIndex = type === selectedType ? 0 : -1"), "chart type radiogroup uses roving tabindex");
  check(picker.includes('aria-describedby", "ss-charting-backing-warning"'), "picker dialog describes its backing warning");
  const pivotA11y = read("botui/ui/suite/sheet/js/modules-sheet-advanced/22c3_pivot_a11y.js");
  check(pivotA11y.includes('event.key === "Escape"') && pivotA11y.includes("lastFocus.focus()"),
    "pivot dialog keyboard module closes on Escape and restores focus");
  check(read("botui/ui/suite/sheet/sheet.html").includes("22c3_pivot_a11y.js"), "sheet page loads pivot keyboard module");
}

async function testSaveDedupeInterruptedAndTwoTabs() {
  const listeners = {};
  const storage = {};
  const notifications = [];
  const reports = [];
  const notices = [];
  let staleMarked = null;
  const dirty = new Map([["sheet-1", 3]]);
  const ctx = { body: new FakeEl("div", {}), foreign: false, inst: { loadedSheet: { id: "sheet-1" }, sheetId: "sheet-1", windowId: "win-1" } };
  const context = {
    console, Promise, JSON, Date, Math, Object, Array, String, Number, Error,
    setTimeout: () => 1, clearTimeout: () => {},
    window: null, htmx: {},
    document: {
      _listeners: {},
      createElement: () => new FakeEl("script", { _ids: {} }),
      body: { appendChild() {} },
      addEventListener(type, handler) { (this._listeners[type] = this._listeners[type] || []).push(handler); },
      getElementById: () => null,
      querySelectorAll: () => [],
    },
    _sheetCtx: () => ctx,
    getLiveSheetId: () => "sheet-1",
    _q: () => null,
    sheetNotify: (message, isError) => notifications.push({ message, isError }),
    SheetDefaults: {
      SheetAPI: { flush: () => Promise.resolve() },
      dirtyRevisions: dirty,
      currentSheetId: () => "sheet-1",
    },
    SheetSaveStatus: { report: (body, c, opts) => reports.push({ body, c, opts }) },
    GBOfficeSaveNotice: { show: (body, opts) => notices.push({ body, opts }) },
    SheetVersion: { markStale: (id) => { staleMarked = id; } },
    gbT: (key, fallback) => fallback || key,
    localStorage: {
      getItem: (key) => Object.prototype.hasOwnProperty.call(storage, key) ? storage[key] : null,
      setItem: (key, value) => { storage[key] = String(value); },
    },
    addEventListener(type, handler) { (listeners[type] = listeners[type] || []).push(handler); },
  };
  context.window = context;
  vm.createContext(context);
  vm.runInContext(read("botui/ui/suite/sheet/sheet-inline/01_sidebar_b.js"), context, { filename: "01_sidebar_b.js" });
  check(typeof context.saveSheet === "function", "saveSheet loads");
  check(context.__GBSheetSaveTabBound === true, "cross-tab save listener binds once");

  let resolveFetch = null;
  const calls = [];
  context.fetch = (url, opts) => {
    calls.push({ url, opts });
    return new Promise((resolve) => { resolveFetch = resolve; });
  };
  const okReply = {
    id: "sheet-1", success: true, model_saved: true,
    source_update: { state: "updated_in_place", persisted_draft: true, source_updated: true, destination: "drive/a.xlsx" },
    calculation: { state: "no_formulas", verified_fresh: false },
  };
  const first = context.saveSheet({});
  const second = context.saveSheet({});
  await new Promise((resolve) => setImmediate(resolve));
  check(calls.length === 1, "concurrent saves for the same workbook share one request");
  check(typeof resolveFetch === "function", "deduped save reaches fetch once");
  if (typeof resolveFetch === "function") resolveFetch({ ok: true, status: 200, json: () => Promise.resolve(okReply) });
  const results = await Promise.all([first, second]);
  check(results[0] === true && results[1] === true, "deduped save resolves for both callers");
  check(JSON.parse(storage["gb-sheet-saved:sheet-1"] || "{}").id === "sheet-1",
    "successful save broadcasts the workbook id for other tabs");
  check(reports.length === 1, "only one save report is emitted for the deduped request");

  // Interrupted/failed save: reports failure, keeps dirty revision, clears the lock for retry.
  calls.length = 0;
  dirty.set("sheet-1", 4);
  context.fetch = () => Promise.reject(new Error("network interrupted"));
  const failed = await context.saveSheet({});
  check(failed === false, "interrupted save resolves false instead of claiming success");
  check(dirty.get("sheet-1") === 4, "interrupted save leaves the dirty revision intact");
  check(notifications.some((n) => n.isError && String(n.message).includes("network interrupted")),
    "interrupted save surfaces an error notice");
  context.fetch = () => Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(okReply) });
  const retried = await context.saveSheet({});
  check(retried === true, "retry after an interrupted save succeeds once the lock is cleared");

  // Another tab saves the same workbook: mark version stale and notify the active tab.
  const handler = (listeners.storage || [])[0];
  check(typeof handler === "function", "storage event listener registered");
  if (handler) handler({
    key: "gb-sheet-saved:sheet-1",
    newValue: JSON.stringify({ id: "sheet-1", at: 1234, tab: "other-tab" }),
  });
  check(staleMarked === "sheet-1", "another tab save marks the workbook version stale");
  check(context.SheetDefaults.externalSaveAt && context.SheetDefaults.externalSaveAt["sheet-1"] === 1234,
    "another tab save timestamp is recorded");
  check(notifications.some((n) => n.isError && String(n.message).includes("another tab")),
    "another tab save warns the active workbook tab");
}

(async function main() {
  for (const [name, fn] of [
    ["locale catalogs include every chart and external-tab key", testLocaleKeys],
    ["sparse/large chart ranges are bounded", testBoundedChartReads],
    ["export menu stacks above desktop shell and works by keyboard", testExportMenuStackingAndKeyboard],
    ["chart and pivot keyboard/ARIA affordances", testChartAndPivotAccessibilitySources],
  ]) {
    try { fn(); console.log("[PASS] " + name); }
    catch (error) { failures.push(name); console.error("[FAIL] " + name + " :: " + (error && error.stack || error)); }
  }
  try {
    await testSaveDedupeInterruptedAndTwoTabs();
    console.log("[PASS] save dedupe, interrupted save and two-tab warning");
  } catch (error) {
    failures.push("save dedupe");
    console.error("[FAIL] save dedupe :: " + (error && error.stack || error));
  }
  if (failures.length) {
    console.error("#4204 charting/export gap offline checks failed: " + failures.length + " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4204 charting/export gap offline checks passed: " + passed);
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
