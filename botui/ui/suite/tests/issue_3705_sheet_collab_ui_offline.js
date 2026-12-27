#!/usr/bin/env node
"use strict";
/*
 * #3705 follow-up offline checks on the current Sheet client:
 *  1. conflict bar substitutes { $cell } / { $actor } / { $value } even when
 *     the standalone sheet page has no suite i18n (or gbT returns a template);
 *  2. undo button / Ctrl+Z / SheetUndo.undo() send the server undo frame while
 *     connected (the local preview must not swallow it), handle undo_ack and
 *     undo_refused, and keep the offline preview path;
 *  3. formula-bar and in-cell commits paint locally before the HTTP ack,
 *     roll back on refusal, and keep queued offline edits;
 *  4. rapid edits to one cell coalesce into one pending write while Save's
 *     flush still waits for it.
 *
 * Run: node botui/ui/suite/tests/issue_3705_sheet_collab_ui_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");

class El {
  constructor(tag, doc) {
    this.tagName = String(tag || "div").toUpperCase();
    this.nodeType = 1;
    this.ownerDocument = doc;
    this.id = "";
    this.className = "";
    this.attributes = {};
    this.dataset = {};
    this.style = {};
    this.children = [];
    this.parentNode = null;
    this._text = "";
    this._html = "";
    this._listeners = {};
    this.disabled = false;
  }
  get textContent() { return this._text; }
  set textContent(value) { this._text = String(value); this.children = []; }
  get innerHTML() { return this._html; }
  set innerHTML(value) { this._html = String(value); this.children = []; }
  setAttribute(key, value) {
    this.attributes[key] = String(value);
    if (key === "id") this.id = String(value);
    if (key === "class") this.className = String(value);
  }
  getAttribute(key) { return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null; }
  removeAttribute(key) { delete this.attributes[key]; }
  appendChild(child) { child.parentNode = this; this.children.push(child); if (child.id && this.ownerDocument) this.ownerDocument._ids[child.id] = child; return child; }
  removeChild(child) { const i = this.children.indexOf(child); if (i >= 0) this.children.splice(i, 1); child.parentNode = null; return child; }
  addEventListener(type, handler) { (this._listeners[type] = this._listeners[type] || []).push(handler); }
  click() {
    const event = { target: this, preventDefault() {}, stopPropagation() {} };
    if (typeof this.onclick === "function") this.onclick(event);
    (this._listeners.click || []).forEach((fn) => fn(event));
  }
  focus() {}
  closest() { return null; }
  querySelector(selector) {
    for (const child of this.children) {
      if (selector.charAt(0) === "#" && child.id === selector.slice(1)) return child;
      if (selector.charAt(0) === "." &&
          (" " + child.className + " ").indexOf(" " + selector.slice(1) + " ") >= 0) return child;
      const nested = child.querySelector(selector);
      if (nested) return nested;
    }
    return null;
  }
  querySelectorAll() { return []; }
}

function makeDoc() {
  const doc = {
    readyState: "complete",
    _ids: {},
    _listeners: {},
    activeElement: null,
    createElement(tag) { return new El(tag, doc); },
    getElementById(id) { return doc._ids[id] || null; },
    addEventListener(type, handler) { (doc._listeners[type] = doc._listeners[type] || []).push(handler); },
    querySelectorAll() { return []; },
    querySelector() { return null; },
  };
  doc.body = new El("body", doc);
  doc.head = new El("head", doc);
  doc.documentElement = new El("html", doc);
  return doc;
}

function load(window, rel, extras) {
  const sandbox = Object.assign({
    window,
    document: window.document,
    localStorage: window.localStorage,
    sessionStorage: window.sessionStorage,
    setTimeout: window.setTimeout,
    clearTimeout: window.clearTimeout,
    setInterval: window.setInterval,
    clearInterval: window.clearInterval,
    Date,
    Promise,
    console,
    Map,
    Set,
    fetch: window.fetch,
    encodeURIComponent,
    decodeURIComponent,
    CustomEvent: function (name, init) { this.type = name; this.detail = init && init.detail; },
  }, extras || {});
  vm.createContext(sandbox);
  vm.runInContext(read(rel), sandbox, { filename: path.basename(rel) });
  return sandbox;
}

function timers() {
  const queue = [];
  return {
    setTimeout(fn, ms) { queue.push({ fn, ms }); return queue.length; },
    clearTimeout(id) { if (queue[id - 1]) queue[id - 1].cancelled = true; },
    setInterval() { return 0; },
    clearInterval() {},
    run() { const list = queue.splice(0); list.forEach((item) => { if (!item.cancelled) item.fn(); }); },
  };
}

function tick() { return new Promise((resolve) => setImmediate(resolve)); }
async function settle(n) { for (let i = 0; i < (n || 4); i += 1) await tick(); }

function testConflictInterpolation() {
  const doc = makeDoc();
  const win = {
    document: doc,
    setTimeout, clearTimeout, console, Promise,
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    sessionStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    addEventListener() {},
  };
  win.window = win;
  load(win, "sheet/js/modules-sheet-advanced/10_i18n.js");
  // Standalone sheet page: no window.i18n, no window.gbT. The fallback still
  // has to substitute Fluent parameters.
  load(win, "sheet/js/constants/04b_collab_version.js");
  assert.strictEqual(win.SheetI18n.t("collab-undo-partial", "Undid { $count } cells.", { count: 3 }),
    "Undid 3 cells.", "SheetI18n substitutes params without the suite i18n bundle");
  win.SheetVersion.showConflict({
    docId: "sheet-1", ref: "B2", mine: "mine",
    conflict: { current_value: "theirs", current_actor: "eric" },
  });
  const bar = doc.getElementById("sheet-conflict-bar");
  assert(bar, "conflict bar is mounted");
  const body = bar.children[1].textContent;
  assert(body.includes("B2: eric saved") && body.includes("theirs"),
    "conflict body substitutes cell, actor and value: " + body);
  assert(body.indexOf("{ $") === -1, "conflict body has no raw Fluent placeholders: " + body);

  // A gbT that returns the raw catalog template is still interpolated locally.
  win.gbT = function (key, fallback) {
    if (key === "sheet-conflict-body") {
      return "{ $cell }: { $actor } saved “{ $value }”. Your edit was not applied.";
    }
    return fallback || key;
  };
  win.SheetVersion.showConflict({
    docId: "sheet-1", ref: "D3", mine: "mine",
    conflict: { current_value: "", current_actor: "" },
  });
  const body2 = doc.getElementById("sheet-conflict-bar").children[1].textContent;
  assert(body2.includes("D3: Another author saved “(empty)”"),
    "local interpolation resolves even a raw template from gbT: " + body2);
}

function undoFixture(opts) {
  opts = opts || {};
  const doc = makeDoc();
  const clock = timers();
  const store = {};
  const localStorage = {
    getItem(k) { return Object.prototype.hasOwnProperty.call(store, k) ? store[k] : null; },
    setItem(k, v) { store[k] = String(v); },
    removeItem(k) { delete store[k]; },
  };
  const cells = new Map();
  const node = doc.createElement("div");
  const grid = {
    instance: { worksheetIndex: 0 },
    cells: {
      get(k) { return cells.get(k); },
      set(k, v) { cells.set(k, v); },
      delete(k) { cells.delete(k); },
      applyServer(k, v) { cells.set(k, v); },
    },
    bodyInner: { querySelector: () => node },
    requestRange() {}, lastRenderedRange: null,
  };
  const sent = [];
  const received = [];
  const toastEl = doc.createElement("div");
  doc.body.appendChild(toastEl);
  for (const id of ["undoBtn", "redoBtn"]) {
    const button = doc.createElement("button");
    button.id = id;
    doc.body.appendChild(button);
    doc._ids[id] = button;
  }
  const collab = {
    ws: { readyState: opts.connected === false ? 3 : 1 },
    connected: opts.connected !== false,
    user: { id: "user-a", name: "Ana" },
    isConnected() { return !!(this.connected && this.ws && this.ws.readyState === 1); },
    getUser() { return this.user; },
    send(type, payload) { sent.push({ type, payload: payload || {} }); return true; },
    _dispatch(msg) { received.push(msg); },
  };
  const inst = { grid, worksheetIndex: 0, sheetId: "sheet-1", loadedSheet: { id: "sheet-1" } };
  const D = {
    WORKSHEET_INDEX: 0,
    currentSheetId() { return "sheet-1"; },
    getActiveSheetInstance() { return inst; },
    getSheetInstance() { return inst; },
    markSheetRecalc() {},
    notifyChartDataChanged() {},
  };
  const win = {
    document: doc,
    localStorage,
    sessionStorage: localStorage,
    setTimeout: clock.setTimeout,
    clearTimeout: clock.clearTimeout,
    setInterval: clock.setInterval,
    clearInterval: clock.clearInterval,
    Promise, console, Date, Map, Set, encodeURIComponent, decodeURIComponent,
    GBCollab: collab,
    SheetDefaults: D,
    SheetVirtualGrid: grid,
    SheetCore: { colName: (c) => String.fromCharCode(65 + c), currentSheetId: () => "sheet-1" },
    SheetAPI: { updateCell: () => Promise.resolve({ success: true }) },
    addEventListener() {},
    gbT: (key, fallback, params) => {
      let text = fallback || key;
      Object.keys(params || {}).forEach((name) => {
        text = text.replace(new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g"), String(params[name]));
      });
      return text;
    },
  };
  win.window = win;
  win.globalThis = win;
  const env = { window: win, document: doc, localStorage, sessionStorage: localStorage,
    setTimeout: clock.setTimeout, clearTimeout: clock.clearTimeout,
    setInterval: clock.setInterval, clearInterval: clock.clearInterval,
    Promise, console, Date, Map, Set, encodeURIComponent, decodeURIComponent };
  const add = (rel) => load(win, rel, env);
  add("js/collab-undo.js");
  add("js/collab-anchors.js");
  add("js/collab-undo-recovery.js");
  add("js/collab-undo-preview.js");
  add("sheet/js/constants/04b_collab_version.js");
  add("sheet/js/modules-sheet-advanced/04_undo_anchors.js");
  add("sheet/js/modules-sheet-advanced/04_undo.js");
  add("sheet/js/modules-sheet-advanced/04b_undo_preview.js");
  add("sheet/js/modules-sheet-advanced/04a_undo_keys.js");
  clock.run();
  return { win, collab, grid, cells, sent, received, clock, doc, node };
}

async function testUndoUiWiring() {
  // A local entry whose grid value is stale (a conflict in preview terms) used
  // to open the review dialog and swallow the server undo frame.
  const f = undoFixture();
  f.cells.set("1,7", { value: "mine" });
  f.win.SheetUndo.pushEntry("Edit", { "1,7": { value: "", formula: "" } },
    { "1,7": { value: "mine", formula: "" } });
  // Simulate a peer edit the local mirror has not caught up with.
  f.cells.set("1,7", { value: "peer" });
  assert.strictEqual(f.win.SheetUndo.preview("undo").needsReview, true,
    "preview sees the stale local cell as a conflict");
  const ret = f.win.SheetUndo.undo();
  assert.strictEqual(ret, true, "connected undo returns true even when local preview wants review");
  const frames = f.sent.filter((m) => m.type === "undo");
  assert.strictEqual(frames.length, 1, "SheetUndo.undo sends one server undo frame");
  assert(!f.doc.body.querySelector(".gb-undo-preview-overlay"), "no review modal blocks the online undo");

  // Route undo_ack through the collaboration dispatcher installed by 04a.
  f.collab._dispatch({
    msg_type: "undo_ack", ok: true, actor: "user-a",
    applied: [{ worksheet_index: 0, row: 1, col: 7, value: "", seq: 9 }],
    skipped: 0, remaining: 0, version: 9,
  });
  assert.strictEqual(f.received.length, 0, "undo_ack is consumed by the sheet history route");
  assert.strictEqual(f.cells.get("1,7").value, "", "undo_ack repaints the reverted cell");

  // The toolbar button sends the same frame.
  f.doc._ids.undoBtn.click();
  assert.strictEqual(f.sent.filter((m) => m.type === "undo").length, 2,
    "undo button sends the server undo frame");
  f.collab._dispatch({
    msg_type: "undo_ack", ok: true, actor: "user-a",
    applied: [{ worksheet_index: 0, row: 1, col: 7, value: "", seq: 10 }],
    skipped: 0, remaining: 0, version: 10,
  });
  // Ctrl+Z uses the same active server undo path.
  const keys = f.doc._listeners.keydown || [];
  assert(keys.length >= 1, "Ctrl+Z handler is bound at document capture");
  keys[0]({ key: "z", ctrlKey: true, shiftKey: false, metaKey: false,
    target: f.win.document.body, preventDefault() {} });
  assert.strictEqual(f.sent.filter((m) => m.type === "undo").length, 3,
    "Ctrl+Z sends the server undo frame");
  f.collab._dispatch({ msg_type: "undo_refused", ok: false, actor: "user-a", reason: "overwritten" });
  assert(f.cells.get("1,7").value === "" && f.sent.filter((m) => m.type === "undo").length === 3,
    "undo_refused is handled without sending a replacement frame");

  // Offline path still uses the local preview/stack (no socket frame).
  const off = undoFixture({ connected: false });
  off.cells.set("1,7", { value: "mine" });
  off.win.SheetUndo.pushEntry("Edit", { "1,7": { value: "", formula: "" } },
    { "1,7": { value: "mine", formula: "" } });
  off.cells.set("1,7", { value: "peer" });
  const offlineRet = off.win.SheetUndo.undo();
  assert.strictEqual(offlineRet, false, "offline conflicting undo opens review instead of sending");
  assert.strictEqual(off.sent.filter((m) => m.type === "undo").length, 0, "offline undo sends no frame");
  assert(off.doc.body.querySelector(".gb-undo-preview-overlay"), "offline review dialog is shown");
}

function makeBootFixture() {
  const doc = makeDoc();
  const cellNode = doc.createElement("div");
  const cells = new Map();
  let requests = 0;
  let pendingRequest = null;
  const grid = {
    instance: { worksheetIndex: 0 },
    cells: {
      get(k) { return cells.get(k); },
      set(k, v) { cells.set(k, v); },
      delete(k) { cells.delete(k); },
    },
    bodyInner: { querySelector: () => cellNode },
    requestRange() {}, lastRenderedRange: null, selectedRow: 1, selectedCol: 7,
    announce() {},
  };
  const inst = { grid, worksheetIndex: 0, sheetId: "sheet-1", loadedSheet: { id: "sheet-1" } };
  const D = {
    colName: (c) => String.fromCharCode(65 + c),
    initSidebar() {}, ensureSheetInstance: () => null,
    setActiveSheetInstance() {}, getSheetInstance: () => null,
    getActiveSheetInstance: () => null,
    isRealSheetId: (id) => !!id && id !== "current" && id !== "loading",
    currentSheetId: () => "sheet-1",
    virtualGrid: grid,
    SheetAPI: {
      updateCell() {
        requests += 1;
        return new Promise((resolve) => { pendingRequest = resolve; });
      },
    },
  };
  let fetchCalls = 0;
  const timers = [];
  const context = {
    console, Promise, Date, Math, JSON, String, Object, Array, RegExp, Number, isFinite,
    encodeURIComponent, Map, Set, document: doc, SheetDefaults: D,
    setTimeout(fn) { timers.push(fn); return timers.length; },
    clearTimeout() {},
    addEventListener() {},
    sessionStorage: { getItem: () => "0", setItem() {} },
    fetch() { fetchCalls += 1; return Promise.resolve({ ok: true, json: () => Promise.resolve({}) }); },
  };
  context.window = context;
  context.globalThis = context;
  vm.createContext(context);
  vm.runInContext(read("sheet/js/constants/06_boot.js"), context, { filename: "06_boot.js" });
  return {
    context, doc, grid, cells, cellNode, inst,
    get requests() { return requests; },
    resolveLast(result) { const resolve = pendingRequest; pendingRequest = null; resolve(result); },
    get fetchCalls() { return fetchCalls; },
  };
}

async function testOptimisticFormulaCommit() {
  const f = makeBootFixture();
  f.cells.set("1,7", { value: "old", formula: "" });
  const edit = f.context.SheetDefaults.commitCell("H2", "42",
    { inst: f.inst, grid: f.grid, sheetId: "sheet-1", worksheetIndex: 0 });
  assert.strictEqual(f.cells.get("1,7").value, "42",
    "formula-bar commit updates the grid model before the HTTP ack");
  assert.strictEqual(f.cellNode.textContent, "42", "formula-bar commit paints the cell text immediately");
  await tick();
  f.resolveLast({ ok: true, success: true, seq: 5 });
  const outcome = await edit;
  assert.strictEqual(outcome.ok, true, "acknowledged edit still resolves committed");
  assert.strictEqual(f.cells.get("1,7").value, "42", "acknowledged edit keeps the value");

  const rejected = f.context.SheetDefaults.commitCell("H2", "bad",
    { inst: f.inst, grid: f.grid, sheetId: "sheet-1", worksheetIndex: 0 });
  assert.strictEqual(f.cells.get("1,7").value, "bad", "second edit paints optimistically");
  await tick();
  f.resolveLast({ ok: false, error: "refused" });
  const rejectedOutcome = await rejected;
  assert.strictEqual(rejectedOutcome.ok, false, "refused edit is not acknowledged");
  assert.strictEqual(f.cells.get("1,7").value, "42", "refused edit rolls the grid model back");
  assert.strictEqual(f.cellNode.textContent, "42", "refused edit restores the displayed value");

  const queued = f.context.SheetDefaults.commitCell("H2", "offline",
    { inst: f.inst, grid: f.grid, sheetId: "sheet-1", worksheetIndex: 0 });
  assert.strictEqual(f.cells.get("1,7").value, "offline", "queued edit paints optimistically");
  await tick();
  f.resolveLast({ ok: false, queued: true });
  const queuedOutcome = await queued;
  assert.strictEqual(queuedOutcome.status, "queued", "queued edit reports queued");
  assert.strictEqual(f.cells.get("1,7").value, "offline", "queued offline edit stays visible");
}

async function testBlurOptimisticAndRollback() {
  const doc = makeDoc();
  const cells = new Map([["1,7", { value: "old", formula: "" }]]);
  const cell = doc.createElement("div");
  cell.dataset.ref = "H2";
  cell.dataset.row = "1";
  cell.dataset.col = "7";
  cell.dataset.origVal = "old";
  cell.textContent = "new";
  const grid = {
    cells: {
      get(k) { return cells.get(k); },
      set(k, v) { cells.set(k, v); },
      delete(k) { cells.delete(k); },
    },
    bodyInner: { querySelector: () => cell },
    requestRange() {}, lastRenderedRange: null,
    announce() {}, selectCell() {},
  };
  const calls = [];
  const win = {
    document: doc,
    setTimeout, clearTimeout, console, Promise, Map,
    SheetDefaults: {
      COL_WIDTH: 96, HEADER_WIDTH: 48, WORKSHEET_INDEX: 0,
      colName: (c) => String.fromCharCode(65 + c),
      rTop: (r) => r * 24, rH: () => 24,
      parseCellRef: () => ({ row: 1, col: 7 }),
      virtualGrid: grid, GridProto: {}, markSheetRecalc() {},
      getActiveSheetInstance: () => ({ worksheetIndex: 0, grid }),
      currentSheetId: () => "sheet-1",
      SheetAPI: { updateCell(ref, val) { calls.push({ ref, val }); return new Promise((resolve) => { win._resolve = resolve; }); } },
    },
    addEventListener() {},
  };
  win.window = win;
  load(win, "sheet/js/constants/04_grid_editing.js", { window: win, document: doc, Map, Promise, Date, console, setTimeout, clearTimeout });
  grid.editingCell = cell;
  grid.onCellBlur({ target: cell });
  assert.strictEqual(calls.length, 1, "blur submits one cell write");
  assert.strictEqual(cells.get("1,7").value, "new", "blur keeps edited value in the grid model before ack");
  win._resolve({ ok: false, error: "refused" });
  await settle();
  assert.strictEqual(cells.get("1,7").value, "old", "blur refusal rolls the grid model back");
  assert.strictEqual(cell.textContent, "old", "blur refusal restores the cell text");
}

async function testUpdateCellCoalescingAndFlush() {
  const doc = makeDoc();
  const D = {
    WORKSHEET_INDEX: 0,
    currentSheetId: () => "sheet-1",
    parseCellRef: () => ({ row: 0, col: 0 }),
    getActiveSheetInstance: () => ({ sheetId: "sheet-1", worksheetIndex: 0 }),
    getSheetInstance: () => null,
  };
  const calls = [];
  const resolvers = [];
  const win = {
    document: doc, localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    sessionStorage: { getItem: () => "0", setItem() {} },
    setTimeout, clearTimeout, console, Promise, Date, Map, Set, encodeURIComponent,
    addEventListener() {},
    fetch(url, opts) {
      calls.push({ url, body: JSON.parse(opts.body) });
      return new Promise((resolve) => {
        resolvers.push((payload) => resolve({ ok: true, json: () => Promise.resolve(payload) }));
      });
    },
    SheetDefaults: D,
    SheetVersion: { hasCursor: () => false, observe() {}, markApplied() {} },
  };
  win.window = win;
  win.globalThis = win;
  load(win, "sheet/js/constants/05_sheet_api.js", { window: win, document: doc, Map, Set, Promise, Date, console, setTimeout, clearTimeout, encodeURIComponent });
  const API = D.SheetAPI;
  const p1 = API.updateCell("A1", "one", { sheetId: "sheet-1", worksheetIndex: 0 });
  await tick();
  assert.strictEqual(calls.length, 1, "first edit starts immediately");
  const p2 = API.updateCell("A1", "two", { sheetId: "sheet-1", worksheetIndex: 0 });
  const p3 = API.updateCell("A1", "three", { sheetId: "sheet-1", worksheetIndex: 0 });
  assert.strictEqual(calls.length, 1, "edits queued behind the in-flight cell write are coalesced");
  const p4 = API.updateCell("A1", "three", { sheetId: "sheet-1", worksheetIndex: 0 });
  assert.strictEqual(p4, p3, "duplicate of the coalesced queued value shares its promise");
  let flushed = false;
  const flushPromise = API.flush("sheet-1").then(() => { flushed = true; });
  await tick();
  assert.strictEqual(flushed, false, "flush waits for the coalesced queued write");
  resolvers.shift()({ success: true, seq: 1 });
  await p1;
  await settle(3);
  assert.strictEqual(calls.length, 2, "only one follow-up request is sent for the coalesced burst");
  assert.strictEqual(calls[1].body.value, "three", "the follow-up carries only the newest value");
  assert.strictEqual(flushed, false, "flush still waits for the follow-up request");
  resolvers.shift()({ success: true, seq: 2 });
  const results = await Promise.all([p2, p3, flushPromise]);
  assert.strictEqual(results[0].success, true, "superseded queued caller resolves with the coalesced ack");
  assert.strictEqual(results[1].seq, 2, "latest queued caller receives the coalesced ack");
  assert.strictEqual(flushed, true, "flush completes after both tracked writes settle");
}

(async function main() {
  testConflictInterpolation();
  await testUndoUiWiring();
  await testOptimisticFormulaCommit();
  await testBlurOptimisticAndRollback();
  await testUpdateCellCoalescingAndFlush();
  console.log("#3705 sheet collaboration UI offline checks: PASS");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
