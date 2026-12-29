#!/usr/bin/env node
"use strict";
/*
 * #4840 — offline regression for dependent formula visibility after undo.
 * The websocket undo_ack only carries inverse operands (B2/B3), so the client
 * must force one authoritative range refresh to recalculate B4. Covers stale
 * in-flight range replies, render/scroll races and the local undo path.
 * Run: node botui/ui/suite/tests/issue_4840_sheet_undo_refresh_offline.js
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
  }
  focus() {}
  closest() { return null; }
  querySelector() { return null; }
  querySelectorAll() { return []; }
}

function makeDoc() {
  const doc = {
    readyState: "complete",
    _ids: {},
    _listeners: {},
    createElement(tag) { return new El(tag, doc); },
    getElementById(id) { return doc._ids[id] || null; },
    addEventListener(type, handler) { (doc._listeners[type] = doc._listeners[type] || []).push(handler); },
    querySelector() { return null; },
    querySelectorAll() { return []; },
  };
  doc.body = new El("body", doc);
  doc.head = new El("head", doc);
  doc.documentElement = new El("html", doc);
  return doc;
}

function timers() {
  const queue = [];
  return {
    setTimeout(fn) { queue.push({ fn }); return queue.length; },
    clearTimeout(id) { if (queue[id - 1]) queue[id - 1].cancelled = true; },
    setInterval() { return 0; },
    clearInterval() {},
    run() {
      const list = queue.splice(0);
      list.forEach((item) => { if (!item.cancelled) item.fn(); });
    },
  };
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
    Date, Promise, console, Map, Set,
    encodeURIComponent, decodeURIComponent,
    fetch: window.fetch,
  }, extras || {});
  vm.createContext(sandbox);
  vm.runInContext(read(rel), sandbox, { filename: path.basename(rel) });
  return sandbox;
}

function tick() { return new Promise((resolve) => setImmediate(resolve)); }
async function settle(n) { for (let i = 0; i < (n || 5); i += 1) await tick(); }

function makeFixture(opts) {
  opts = opts || {};
  const doc = makeDoc();
  const clock = timers();
  const store = {};
  const localStorage = {
    getItem(k) { return Object.prototype.hasOwnProperty.call(store, k) ? store[k] : null; },
    setItem(k, v) { store[k] = String(v); },
    removeItem(k) { delete store[k]; },
  };
  for (const id of ["undoBtn", "redoBtn"]) {
    const button = doc.createElement("button");
    button.id = id;
    doc.body.appendChild(button);
    doc._ids[id] = button;
  }
  const server = new Map();
  const cells = new Map();
  const nodes = {};
  function recalcServer() {
    const b2 = server.get("1,1");
    const b3 = server.get("2,1");
    if (!b2 || !b3) return;
    const product = Number(b2.value) * Number(b3.value);
    server.set("3,1", {
      value: Number.isFinite(product) ? String(product) : "#ERR",
      formula: "=B2*B3",
    });
  }
  function setServer(values) {
    Object.keys(values).forEach(function (key) {
      const value = values[key];
      if (value && typeof value === "object") server.set(key, Object.assign({}, value));
      else server.set(key, { value: String(value) });
    });
    recalcServer();
  }
  function snapshot(overrides) {
    const out = {};
    server.forEach(function (cell, key) { out[key] = Object.assign({}, cell); });
    Object.keys(overrides || {}).forEach(function (key) {
      const value = overrides[key];
      out[key] = value && typeof value === "object" ? Object.assign({}, value)
        : { value: String(value), formula: key === "3,1" ? "=B2*B3" : undefined };
    });
    return { cells: out };
  }
  const grid = {
    instance: { worksheetIndex: 0 },
    cells: {
      get(k) { return cells.get(k); },
      set(k, v) { cells.set(k, v); },
      delete(k) { cells.delete(k); },
      applyServer(k, v) { cells.set(k, v); },
    },
    bodyInner: {
      querySelector(selector) {
        const match = /data-row="(\d+)"\]\[data-col="(\d+)"/.exec(selector);
        if (!match) return null;
        const key = match[1] + "," + match[2];
        if (!nodes[key]) nodes[key] = { textContent: "", style: {} };
        return nodes[key];
      },
    },
    lastRenderedRange: null,
    requestSeq: 0,
    rangeInFlight: null,
    lastSuccessRange: null,
    failedRange: null,
    pendingRange: null,
    hideRangeFailure() {},
    selectedRow: 1,
    selectedCol: 1,
  };
  let rangeFetcher = function () { return Promise.resolve(snapshot()); };
  const rangeCalls = [];
  function applyRangeData(data) {
    const entries = data && data.cells ? data.cells : {};
    Object.keys(entries).forEach(function (key) {
      const cell = entries[key] || {};
      grid.cells.applyServer(key, cell);
      const parts = key.split(",");
      const node = grid.bodyInner.querySelector('[data-row="' + parts[0] + '"][data-col="' + parts[1] + '"]');
      if (node) node.textContent = cell.value == null ? "" : String(cell.value);
    });
  }
  grid.requestRange = function (afterApply, options) {
    const force = options === true || !!(options && options.force);
    const rangeKey = "0:50|0:26";
    if (!force) {
      if (grid.rangeInFlight === rangeKey) return;
      if (grid.lastSuccessRange === rangeKey) { grid.lastRenderedRange = rangeKey; return; }
      if (grid.lastRenderedRange === rangeKey) return;
    }
    grid.lastRenderedRange = rangeKey;
    grid.rangeInFlight = rangeKey;
    const seq = ++grid.requestSeq;
    const call = { seq, force };
    rangeCalls.push(call);
    Promise.resolve(rangeFetcher(call, rangeCalls.length)).then(function (data) {
      if (seq !== grid.requestSeq) return;
      if (grid.rangeInFlight === rangeKey) grid.rangeInFlight = null;
      grid.lastSuccessRange = rangeKey;
      grid.failedRange = null;
      grid.pendingRange = null;
      applyRangeData(data);
      if (typeof afterApply === "function") afterApply();
    });
  };
  function setGridFromServer() {
    cells.clear();
    server.forEach(function (cell, key) { cells.set(key, Object.assign({}, cell)); });
    Object.keys(nodes).forEach(function (key) { delete nodes[key]; });
  }

  const sent = [];
  const received = [];
  const collab = {
    ws: { readyState: opts.connected === false ? 3 : 1 },
    isConnected() { return !!(this.ws && this.ws.readyState === 1); },
    getUser() { return { id: "user-a", name: "Ana" }; },
    send(type, payload) { sent.push({ type, payload: payload || {} }); return true; },
    _dispatch(msg) { received.push(msg); },
  };
  const D = {
    WORKSHEET_INDEX: 0,
    notifyChartDataChanged() {},
    syncCellLines() {},
  };
  let updateHandler = function (ref, value) {
    const match = /^([A-Z]+)(\d+)$/.exec(String(ref));
    if (match) {
      let col = 0;
      for (let i = 0; i < match[1].length; i += 1) col = col * 26 + (match[1].charCodeAt(i) - 64);
      const key = (parseInt(match[2], 10) - 1) + "," + (col - 1);
      server.set(key, { value: value == null ? "" : String(value) });
      recalcServer();
    }
    return Promise.resolve({ success: true, seq: 6 });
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
    SheetAPI: { updateCell: (ref, value) => updateHandler(ref, value) },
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
  const env = {
    window: win, document: doc, localStorage, sessionStorage: localStorage,
    setTimeout: clock.setTimeout, clearTimeout: clock.clearTimeout,
    setInterval: clock.setInterval, clearInterval: clock.clearInterval,
    Promise, console, Date, Map, Set, encodeURIComponent, decodeURIComponent,
  };
  const add = (rel) => load(win, rel, env);
  add("js/collab-undo.js");
  add("sheet/js/constants/04b_collab_version.js");
  add("sheet/js/modules-sheet-advanced/04_undo.js");
  add("sheet/js/modules-sheet-advanced/04a_undo_keys.js");
  if (opts.noVersion) delete win.SheetVersion;
  clock.run();
  return {
    win, doc, collab, grid, cells, nodes, server, sent, received, clock, rangeCalls,
    setServer, snapshot, setGridFromServer,
    setRangeFetcher(fn) { rangeFetcher = fn; },
    setUpdateHandler(fn) { updateHandler = fn; },
  };
}

async function testRemoteUndoAckRefreshesDependentsAndDropsStaleRange() {
  const f = makeFixture({ connected: true });
  f.setServer({ "1,1": "4", "2,1": "6", "3,1": "24" });
  f.setGridFromServer();
  f.grid.lastSuccessRange = "0:50|0:26";
  f.win.SheetUndo.pushEntry("Scenarios",
    { "1,1": { value: "2", formula: "" }, "2,1": { value: "5", formula: "" } },
    { "1,1": { value: "4", formula: "" }, "2,1": { value: "6", formula: "" } });
  const pending = [];
  f.setRangeFetcher(function () {
    return new Promise((resolve) => { pending.push(resolve); });
  });
  // A range read issued after the apply but before the undo ack carries stale values.
  f.grid.requestRange(null, { force: true });
  assert.strictEqual(pending.length, 1, "stale pre-undo range read is in flight");
  assert.strictEqual(f.win.SheetUndo.undo(), true, "connected undo sends the server frame");
  assert.strictEqual(f.sent.filter((m) => m.type === "undo").length, 1);

  f.setServer({ "1,1": "2", "2,1": "5", "3,1": "10" });
  f.collab._dispatch({
    msg_type: "undo_ack", ok: true, actor: "user-a",
    applied: [
      { worksheet_index: 0, row: 1, col: 1, value: "2", seq: 6 },
      { worksheet_index: 0, row: 2, col: 1, value: "5", seq: 7 },
    ],
    skipped: 0, remaining: 0, version: 7,
  });
  assert.strictEqual(f.cells.get("1,1").value, "2", "undo_ack repaints B2");
  assert.strictEqual(f.cells.get("2,1").value, "5", "undo_ack repaints B3");
  assert.strictEqual(pending.length, 2, "undo_ack starts one authoritative range refresh");
  assert.strictEqual(f.rangeCalls[f.rangeCalls.length - 1].force, true,
    "the undo_ack refresh must force past the cached range");
  f.grid.lastRenderedRange = null;
  f.grid.requestRange();
  assert.strictEqual(pending.length, 2, "a pending render/scroll dedupes behind the forced read");

  // The stale reply (B4=24) arrives first and must not overwrite the ack values.
  pending.shift()(f.snapshot({ "1,1": "4", "2,1": "6", "3,1": "24" }));
  await settle();
  assert.strictEqual(f.cells.get("1,1").value, "2", "stale range reply cannot repaint B2");
  assert.strictEqual(f.cells.get("2,1").value, "5", "stale range reply cannot repaint B3");
  assert.strictEqual(f.cells.get("3,1").value, "24", "B4 waits for the fresh authoritative read");

  pending.shift()(f.snapshot());
  await settle();
  assert.strictEqual(f.cells.get("1,1").value, "2");
  assert.strictEqual(f.cells.get("2,1").value, "5");
  assert.strictEqual(f.cells.get("3,1").value, "10", "remote undo_ack refreshes dependent B4 to 10");
  assert.strictEqual(f.nodes["3,1"].textContent, "10", "visible B4 matches the server after remote undo");
  f.grid.lastRenderedRange = null;
  f.grid.requestRange();
  await settle();
  assert.strictEqual(f.cells.get("3,1").value, "10", "a later render keeps the authoritative B4");
}

async function testFallbackUndoAckAlsoRefreshesDependents() {
  const f = makeFixture({ connected: true, noVersion: true });
  f.setServer({ "1,1": "4", "2,1": "6", "3,1": "24" });
  f.setGridFromServer();
  f.grid.lastSuccessRange = "0:50|0:26";
  f.setServer({ "1,1": "2", "2,1": "5", "3,1": "10" });
  f.collab._dispatch({
    msg_type: "undo_ack", ok: true, actor: "user-a",
    applied: [
      { worksheet_index: 0, row: 1, col: 1, value: "2", seq: 6 },
      { worksheet_index: 0, row: 2, col: 1, value: "5", seq: 7 },
    ],
    skipped: 0, remaining: 0, version: 7,
  });
  await settle();
  assert.strictEqual(f.cells.get("3,1").value, "10",
    "fallback undo_ack refreshes dependent B4 without SheetVersion");
  assert.strictEqual(f.rangeCalls[f.rangeCalls.length - 1].force, true,
    "fallback undo_ack forces the range refresh");
}

async function testLocalUndoRefreshesDependents() {
  const f = makeFixture({ connected: false });
  f.setServer({ "1,1": "4", "2,1": "6", "3,1": "24" });
  f.setGridFromServer();
  f.grid.lastSuccessRange = "0:50|0:26";
  f.win.SheetUndo.pushEntry("Scenarios",
    { "1,1": { value: "2", formula: "" }, "2,1": { value: "5", formula: "" } },
    { "1,1": { value: "4", formula: "" }, "2,1": { value: "6", formula: "" } });
  assert.strictEqual(f.win.SheetUndo.undo(), true, "offline/local undo returns true");
  await settle();
  f.clock.run();
  await settle();
  assert.strictEqual(f.cells.get("1,1").value, "2");
  assert.strictEqual(f.cells.get("2,1").value, "5");
  assert.strictEqual(f.cells.get("3,1").value, "10", "local undo refreshes dependent B4 to 10");
  assert.strictEqual(f.nodes["3,1"].textContent, "10", "visible B4 matches the server after local undo");
  assert.ok(f.rangeCalls.some((call) => call.force), "local undo issues a forced range refresh");
}

(async function main() {
  await testRemoteUndoAckRefreshesDependentsAndDropsStaleRange();
  await testFallbackUndoAckAlsoRefreshesDependents();
  await testLocalUndoRefreshesDependents();
  console.log("issue 4840 sheet undo refresh offline: PASS");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
