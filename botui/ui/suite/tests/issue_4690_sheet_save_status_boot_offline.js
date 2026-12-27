#!/usr/bin/env node
"use strict";
/*
 * #4690 — offline proof that reloading a real workbook invokes save-status
 * recovery once (and renders the recovered marker) while local/unsaved ids
 * never call the endpoint.
 * Run: node botui/ui/suite/tests/issue_4690_sheet_save_status_boot_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const SCRIPTS = [
  "botui/ui/suite/sheet/js/constants/05a1_save_status_model.js",
  "botui/ui/suite/sheet/js/constants/05a2_save_status.js",
  "botui/ui/suite/sheet/js/constants/05b_open_pipeline.js",
  "botui/ui/suite/sheet/js/constants/06_boot.js",
];

class El {
  constructor(tag, doc) {
    Object.assign(this, {
      tagName: String(tag || "div").toUpperCase(), nodeType: 1, ownerDocument: doc, id: "",
      className: "", attributes: {}, dataset: {}, children: [], parentNode: null,
      _text: "", _listeners: {}, isConnected: true,
    });
  }
  get textContent() { return this._text + this.children.map((c) => c.textContent).join(""); }
  set textContent(value) { this._text = String(value); this.children = []; }
  get firstChild() { return this.children[0] || null; }
  setAttribute(key, value) {
    this.attributes[key] = String(value);
    if (key === "id") this.id = String(value);
    if (key === "class") this.className = String(value);
  }
  getAttribute(key) { return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null; }
  removeAttribute(key) { delete this.attributes[key]; }
  appendChild(child) { child.parentNode = this; this.children.push(child); return child; }
  removeChild(child) {
    const i = this.children.indexOf(child);
    if (i >= 0) this.children.splice(i, 1);
    child.parentNode = null;
    return child;
  }
  insertBefore(child, ref) {
    child.parentNode = this;
    const i = ref ? this.children.indexOf(ref) : -1;
    if (i >= 0) this.children.splice(i, 0, child); else this.children.push(child);
    return child;
  }
  addEventListener(type, handler) { (this._listeners[type] = this._listeners[type] || []).push(handler); }
  _matches(selector) {
    if (selector.startsWith("#")) return this.id === selector.slice(1);
    if (selector.startsWith(".")) return (" " + this.className + " ").includes(" " + selector.slice(1) + " ");
    return false;
  }
  querySelector(selector) {
    for (const child of this.children) {
      if (child._matches(selector)) return child;
      const nested = child.querySelector(selector);
      if (nested) return nested;
    }
    return null;
  }
}

function makeGrid() {
  const map = new Map();
  return {
    cells: {
      bytes: 0,
      clear() { map.clear(); this.bytes = 0; },
      applyServer(key, cell) { map.set(key, cell); },
      set(key, cell) { map.set(key, cell); },
      get(key) { return map.get(key); },
    },
    viewportWidth: 400, viewportHeight: 200, requestSeq: 0, totalRows: 0,
    init() {}, render() {},
  };
}

function sandbox(sheetId, fetchBody) {
  const doc = {
    readyState: "complete",
    createElement: (tag) => new El(tag, doc),
    getElementById: (id) => doc.body.querySelector("#" + id),
    querySelectorAll: () => [],
    addEventListener() {},
  };
  doc.body = new El("body", doc);
  const host = new El("div", doc);
  host.id = "window-body-sheet";
  host.dataset.windowId = "sheet";
  const content = new El("div", doc);
  content.id = "sheet-content";
  host.appendChild(content);
  doc.body.appendChild(host);
  doc.currentScript = { closest: () => host };

  const grid = makeGrid();
  const loadedSheet = { id: sheetId, name: "Book", worksheets: [{ name: "Sheet1", data: {} }] };
  const inst = {
    windowId: "sheet", body: host, grid, loadedSheet,
    sheetId, worksheetIndex: 0, loadError: null,
    bootPromise: Promise.resolve(),
  };
  const D = {
    colName: () => "A",
    initSidebar() {},
    ensureSheetInstance: () => inst,
    setActiveSheetInstance() {},
    getSheetInstance: () => inst,
    getActiveSheetInstance: () => inst,
    isRealSheetId(id) {
      const value = String(id == null ? "" : id).trim();
      return value !== "" && value !== "current" && value !== "loading";
    },
    currentSheetId() { return (inst.loadedSheet && inst.loadedSheet.id) || inst.sheetId || "current"; },
    virtualGrid: grid,
  };
  const calls = [];
  const context = {
    console, Promise, Date, Math, JSON, String, Object, Array, RegExp, Number, isFinite,
    encodeURIComponent, Map, Set, document: doc, SheetDefaults: D,
    _timers: new Map(), _nextTimer: 1,
    setTimeout(fn, ms) { const id = context._nextTimer++; context._timers.set(id, { fn, ms }); return id; },
    clearTimeout(id) { context._timers.delete(id); },
    addEventListener() {},
    sessionStorage: { getItem: () => "0", setItem() {} },
    fetch(url, opts) {
      calls.push({ url, opts });
      if (!fetchBody) return Promise.resolve({ ok: true, json: () => Promise.resolve({}) });
      return Promise.resolve({ ok: true, json: () => Promise.resolve(fetchBody) });
    },
  };
  context.window = context;
  context.globalThis = context;
  vm.createContext(context);
  for (const script of SCRIPTS) {
    vm.runInContext(read(script), context, { filename: path.basename(script) });
  }
  return { context, inst, host, content, calls };
}

async function settle() {
  await new Promise((resolve) => setImmediate(resolve));
  await new Promise((resolve) => setImmediate(resolve));
  await new Promise((resolve) => setImmediate(resolve));
}

async function testReloadRecoveryFetchesRealSheetOnce() {
  const pendingBody = {
    id: "sheet-1",
    pending: true,
    code: "sheet_write_back_pending",
    write_back: { state: "pending_retry", path: "drive/budget.xlsx", code: "storage_failed", attempts: 1, next_retry_in_ms: 600 },
    source_update: {
      state: "pending_retry", persisted_draft: true, source_updated: false,
      destination: "drive/budget.xlsx", converted_sibling: null,
      retry: { code: "storage_failed", attempts: 1, next_retry_in_ms: 600 }, copy_action: null,
    },
    calculation: { state: "no_formulas", verified_fresh: false, formula_cells: 0, missing_cache: 0 },
  };
  const s = sandbox("sheet-1", pendingBody);
  await settle();
  assert.strictEqual(s.calls.length, 1, "boot fetches save-status exactly once");
  assert.strictEqual(s.calls[0].url, "/api/sheet/save-status?id=sheet-1");
  assert.deepStrictEqual(JSON.parse(JSON.stringify(s.calls[0].opts)), { credentials: "same-origin" });
  const bar = s.content.querySelector(".sheet-save-status");
  assert.ok(bar, "recovered marker is rendered after reload");
  assert.strictEqual(bar.getAttribute("data-source-update"), "pending_retry");
  assert.strictEqual(bar.getAttribute("data-sheet-id"), "sheet-1");

  // A second init pass for the same open must not fetch again.
  s.context.__gbSheetInitCollab(s.inst);
  await settle();
  assert.strictEqual(s.calls.length, 1, "boot/open passes de-duplicate the fetch");
}

async function testLocalAndUnsavedIdsNeverFetch() {
  for (const id of ["current", "loading", ""]) {
    const s = sandbox(id, null);
    await settle();
    assert.strictEqual(s.calls.length, 0, "no save-status call for " + JSON.stringify(id));
    assert.strictEqual(s.content.querySelector(".sheet-save-status"), null);
    s.context.SheetOpenPipeline.refreshSaveStatus(id, { instance: s.inst });
    await settle();
    assert.strictEqual(s.calls.length, 0, "guard refuses " + JSON.stringify(id));
  }
}

(async function main() {
  await testReloadRecoveryFetchesRealSheetOnce();
  await testLocalAndUnsavedIdsNeverFetch();
  console.log("#4690 sheet save-status reload recovery offline checks: PASS");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
