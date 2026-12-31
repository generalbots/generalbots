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


function rowOpsFixture(opts) {
  opts = opts || {};
  const doc = makeDoc();
  const clock = timers();
  const store = {};
  const localStorage = {
    getItem(k) { return Object.prototype.hasOwnProperty.call(store, k) ? store[k] : null; },
    setItem(k, v) { store[k] = String(v); },
    removeItem(k) { delete store[k]; },
  };
  for (const id of ["insertRowsBtn", "deleteRowsBtn", "sheetUndoBtn", "sheetRedoBtn"]) {
    const button = doc.createElement("button");
    button.id = id;
    doc.body.appendChild(button);
    doc._ids[id] = button;
  }
  const cells = new Map([
    ["0,0", { value: "10", formula: "" }],
    ["0,1", { value: "20", formula: "=A1*2" }],
    ["1,0", { value: "30", formula: "" }],
    ["1,1", { value: "60", formula: "=A2*2" }],
    ["2,0", { value: "50", formula: "" }],
    ["2,1", { value: "100", formula: "=A3*2" }],
  ]);
  const grid = {
    instance: { worksheetIndex: 0 },
    cells: Object.assign(cells, {
      applyServer(k, v) { cells.set(k, v); },
    }),
    bodyInner: { querySelector: () => null },
    requestRange() {}, lastRenderedRange: null,
    selectedRow: 1, selectedCol: 0, totalRows: 1048576, totalCols: 16384,
    announce() {},
  };
  const worksheet = {
    name: "Sheet1",
    data: {
      "0,0": { value: "10", formula: null },
      "0,1": { value: "20", formula: "=A1*2" },
      "1,0": { value: "30", formula: null },
      "1,1": { value: "60", formula: "=A2*2" },
      "2,0": { value: "50", formula: null },
      "2,1": { value: "100", formula: "=A3*2" },
    },
    merged_cells: [{ start_row: 1, start_col: 0, end_row: 2, end_col: 0 }],
    validations: { "1,0": { validation_type: "number", operator: "between", value1: "1", value2: "99" } },
    charts: [{
      id: "chart-1", chart_type: "bar", title: "T",
      data_range: "A2:B3", label_range: "A2:A3",
      position: { row: 1, col: 3, width: 300, height: 200 },
      options: {}, datasets: [], labels: [],
    }],
  };
  const loadedSheet = { id: "sheet-1", worksheets: [worksheet] };
  const inst = { grid, worksheetIndex: 0, sheetId: "sheet-1", loadedSheet };
  const sent = [];
  const received = [];
  const collab = {
    ws: { readyState: opts.connected === false ? 3 : 1 },
    connected: opts.connected !== false,
    user: { id: "user-a", name: "Ana" },
    isConnected() { return !!(this.connected && this.ws && this.ws.readyState === 1); },
    getUser() { return this.user; },
    send(type, payload) {
      sent.push({ type, payload: payload || {} });
      return this.connected;
    },
    _dispatch(msg) { received.push(msg); },
  };
  const D = {
    WORKSHEET_INDEX: 0,
    currentSheetId() { return "sheet-1"; },
    getActiveSheetInstance() { return inst; },
    getSheetInstance() { return inst; },
    markSheetRecalc() {},
    notifyChartDataChanged() {},
    parseCellRef(ref) {
      const m = /^([A-Z]+)(\d+)$/.exec(String(ref || ""));
      if (!m) return null;
      return { col: m[1].charCodeAt(0) - 65, row: parseInt(m[2], 10) - 1 };
    },
  };
  const win = {
    document: doc, localStorage, sessionStorage: localStorage,
    setTimeout: clock.setTimeout, clearTimeout: clock.clearTimeout,
    setInterval: clock.setInterval, clearInterval: clock.clearInterval,
    Promise, console, Date, Map, Set, encodeURIComponent, decodeURIComponent,
    GBCollab: collab, SheetDefaults: D,
    SheetVirtualGrid: grid,
    SheetCore: {
      colName: (c) => String.fromCharCode(65 + c),
      currentSheetId: () => "sheet-1",
      getGrid: () => grid,
      getSelection: () => null,
    },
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
  const env = {
    window: win, document: doc, localStorage, sessionStorage: localStorage,
    setTimeout: clock.setTimeout, clearTimeout: clock.clearTimeout,
    setInterval: clock.setInterval, clearInterval: clock.clearInterval,
    Promise, console, Date, Map, Set, encodeURIComponent, decodeURIComponent,
  };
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
  add("sheet/js/modules-sheet-advanced/05d_row_shift.js");
  add("sheet/js/modules-sheet-advanced/05d2_row_state.js");
  add("sheet/js/modules-sheet-advanced/05e_row_ops.js");
  clock.run();
  return { win, collab, grid, cells, sent, received, clock, doc, inst, worksheet, loadedSheet };
}

async function testRowOpsAndActorUndo() {
  const f = rowOpsFixture();
  const id = f.win.SheetAnchors.keyFor("1,0");
  assert.strictEqual(f.win.SheetAnchors.pointOf(id).row, 1, "anchor starts on row 1");
  assert.strictEqual(f.doc._ids.insertRowsBtn.disabled, false, "insert row button is enabled while connected");
  f.doc._ids.insertRowsBtn.click();
  const insertFrame = f.sent.filter((m) => m.type === "row_op")[0];
  assert(insertFrame, "insert row button sends a row_op control frame");
  assert.strictEqual(insertFrame.payload.op, "insert");
  assert.strictEqual(insertFrame.payload.at, 1);
  assert.strictEqual(insertFrame.payload.count, 1);
  assert(insertFrame.payload.control_id, "row_op carries a stable control id");
  assert.strictEqual(f.win.SheetRowOps.pendingCount(), 1, "row op awaits its server acknowledgement");

  // Local optimistic shift: cells, formula references, merges, validations,
  // charts and stable anchors all move together.
  assert.strictEqual(f.cells.get("2,0").value, "30", "row below moves down");
  assert.strictEqual(f.cells.get("2,1").formula, "=A3*2", "formula references shift with the row");
  assert.strictEqual(f.cells.get("3,0").value, "50", "the last row shifts too");
  assert.strictEqual(f.worksheet.merged_cells[0].start_row, 2, "merged range shifts");
  assert(f.worksheet.validations["2,0"], "validation rule moves with its row");
  assert(!f.worksheet.validations["1,0"], "old validation key is cleared");
  assert.strictEqual(f.worksheet.charts[0].data_range, "A3:B4", "chart range shifts");
  assert.strictEqual(f.worksheet.charts[0].label_range, "A3:A4", "chart label range shifts");
  assert.strictEqual(f.win.SheetAnchors.pointOf(id).row, 2, "anchor follows the shifted cell");

  f.collab._dispatch({
    msg_type: "row_applied", ok: true, control_id: insertFrame.payload.control_id,
    op: "insert", worksheet_index: 0, at: 1, count: 1, changed: 8, version: 5,
  });
  assert.strictEqual(f.win.SheetRowOps.pendingCount(), 0, "row_applied settles the pending op");
  assert.strictEqual(f.cells.get("2,0").value, "30", "ack does not apply the shift twice");

  // Undo by the same author: server plans one inverse group; ack restores cells.
  const undoAccepted = f.win.SheetUndo.undo();
  assert.strictEqual(undoAccepted, true, "undo sends the server undo frame");
  assert.strictEqual(f.sent.filter((m) => m.type === "undo").length, 1, "one undo frame sent");
  f.collab._dispatch({
    msg_type: "undo_ack", ok: true, actor: "user-a",
    applied: [
      { worksheet_index: 0, row: 1, col: 0, value: "30", seq: 6 },
      { worksheet_index: 0, row: 1, col: 1, value: "=A2*2", seq: 6 },
      { worksheet_index: 0, row: 2, col: 0, value: "50", seq: 6 },
      { worksheet_index: 0, row: 2, col: 1, value: "=A3*2", seq: 6 },
      { worksheet_index: 0, row: 3, col: 0, value: "", seq: 6 },
      { worksheet_index: 0, row: 3, col: 1, value: "", seq: 6 },
    ],
    skipped: 0, remaining: 0, version: 6,
  });
  assert.strictEqual(f.cells.get("1,0").value, "30", "same-author undo restores the removed row");
  assert.strictEqual(f.cells.get("2,0").value, "50", "same-author undo restores shifted cells");

  // Another author's undo is refused by the server and leaves the grid intact.
  f.win.SheetUndo.undo();
  const beforeForeign = f.cells.get("1,0").value;
  f.collab._dispatch({
    msg_type: "undo_refused", ok: false, actor: "user-b", reason: "foreign_actor",
  });
  assert.strictEqual(f.cells.get("1,0").value, beforeForeign, "foreign undo refusal changes nothing");
  assert.strictEqual(f.sent.filter((m) => m.type === "undo").length, 2, "refusal sends no replacement frame");
}

async function testRowDeletePreviewRefusalAndRemoteRebase() {
  // Delete row command.
  const f = rowOpsFixture();
  f.doc._ids.deleteRowsBtn.click();
  const del = f.sent.filter((m) => m.type === "row_op")[0];
  assert(del && del.payload.op === "delete" && del.payload.at === 1 && del.payload.count === 1,
    "delete row button sends a row_op delete frame");
  assert.strictEqual(f.cells.get("1,0").value, "50", "following row shifts up on delete");
  assert.strictEqual(f.cells.get("1,1").formula, "=A2*2", "formula references shift up on delete");
  assert(!f.cells.has("2,0"), "deleted row cell is removed from the grid");
  assert(!f.worksheet.validations["1,0"], "validation on deleted row is removed");
  assert.strictEqual(f.worksheet.merged_cells[0].start_row, 1, "merged range shrinks/moves on delete");

  // Preview/offline refusal: no socket means the structural op is refused
  // instead of mutating a preview the server will not persist.
  const off = rowOpsFixture({ connected: false });
  assert.strictEqual(off.doc._ids.insertRowsBtn.disabled, true, "row buttons disable while offline preview is incomplete");
  const before = off.cells.get("1,0").value;
  off.doc._ids.insertRowsBtn.click();
  assert.strictEqual(off.sent.filter((m) => m.type === "row_op").length, 0, "offline row op sends no frame");
  assert.strictEqual(off.cells.get("1,0").value, before, "offline row op does not mutate the grid");
  const refused = off.win.SheetRowOps.insertRows({ at: 1 });
  assert.strictEqual(refused.ok, false);
  assert.strictEqual(refused.reason, "offline");

  // Protection refusal mirrors the toolbar guard.
  const prot = rowOpsFixture();
  prot.win.SheetControls = { state: () => ({ protection: { locked: true } }), canEdit: () => true };
  prot.win.SheetControlsProtection = { isAllowed: () => false };
  assert.strictEqual(prot.win.SheetRowOps.deleteRows({ at: 1 }).reason, "protected", "protected sheet refuses row delete");
  assert.strictEqual(prot.sent.filter((m) => m.type === "row_op").length, 0, "protected refusal sends no frame");

  // A server refusal rolls the optimistic local shift back.
  const rollback = rowOpsFixture();
  rollback.doc._ids.insertRowsBtn.click();
  assert.strictEqual(rollback.cells.has("1,0"), false, "optimistic insert clears the inserted row");
  rollback.collab._dispatch({ msg_type: "refused", ok: false, code: "worksheet_protected", message: "protected" });
  assert.strictEqual(rollback.win.SheetRowOps.pendingCount(), 0, "refusal settles the pending row op");
  assert.strictEqual(rollback.cells.get("1,0").value, "30", "refused row op restores the original grid");
  assert.strictEqual(rollback.cells.get("1,1").formula, "=A2*2", "refused row op restores formula references");
  assert.strictEqual(rollback.inst.loadedSheet.worksheets[0].validations["1,0"].validation_type, "number", "refused row op restores metadata");

  // Remote selection/cursor rebase rules.
  const rebase = prot.win.SheetRowOps.rebaseSelection(
    { start_row: 1, start_col: 0, end_row: 2, end_col: 1, worksheet_index: 0 }, "insert", 1, 1);
  assert.deepStrictEqual([rebase.start_row, rebase.end_row], [2, 3], "remote selection shifts on insert");
  assert.strictEqual(prot.win.SheetRowOps.rebaseSelection(
    { start_row: 2, start_col: 0, end_row: 2, end_col: 1, worksheet_index: 0 }, "delete", 2, 1),
    null, "selection wholly inside a deleted row is invalidated");
  assert.strictEqual(prot.win.SheetRowOps.rebasePoint({ row: 3, col: 1 }, "delete", 2, 1).row, 2,
    "remote cursor below a deleted row shifts up");
  assert.strictEqual(prot.win.SheetRowOps.rebasePoint({ row: 2, col: 1 }, "delete", 2, 1), null,
    "remote cursor on a deleted row is invalidated");

  // Remote row_op broadcast shifts another client's grid and anchors.
  const remote = rowOpsFixture();
  const remoteAnchor = remote.win.SheetAnchors.keyFor("1,0");
  remote.collab._dispatch({
    msg_type: "row_op", row: 0, worksheet_index: 0, seq: 9,
    content: JSON.stringify({ op: "insert", worksheet_index: 0, at: 0, count: 1, control_id: "remote-1", version: 9 }),
  });
  assert.strictEqual(remote.cells.get("2,0").value, "30", "remote row_op shifts the local grid");
  assert.strictEqual(remote.win.SheetAnchors.pointOf(remoteAnchor).row, 2, "remote row_op rebases anchors");
  assert.strictEqual(remote.win.SheetRowOps.handleFrame({
    msg_type: "row_op",
    content: JSON.stringify({ op: "insert", worksheet_index: 0, at: 0, count: 1, control_id: "remote-1" }),
  }), true, "duplicate control id is consumed");
  assert.strictEqual(remote.cells.get("2,0").value, "30", "duplicate broadcast does not shift twice");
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

async function testKeepMineConflictRerendersDom() {
  const doc = makeDoc();
  const cells = new Map([["1,3", { value: "A-second", formula: "" }]]);
  const editCell = doc.createElement("div");
  editCell.dataset.ref = "D2";
  editCell.dataset.row = "1";
  editCell.dataset.col = "3";
  editCell.dataset.origVal = "A-second";
  editCell.textContent = "B-second";
  const currentCell = doc.createElement("div");
  currentCell.dataset.row = "1";
  currentCell.dataset.col = "3";
  currentCell.textContent = "A-second";
  const formulaInput = doc.createElement("input");
  formulaInput.id = "formulaInput";
  formulaInput.value = "A-second";
  const cellAddress = doc.createElement("input");
  cellAddress.id = "cellAddress";
  let renders = 0;
  const rangeCalls = [];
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
        return selector.indexOf('data-row="1"') >= 0 && selector.indexOf('data-col="3"') >= 0
          ? currentCell : null;
      },
    },
    windowBody: {
      querySelector(selector) {
        if (selector === "#formulaInput") return formulaInput;
        if (selector === "#cellAddress") return cellAddress;
        return null;
      },
    },
    selectedRow: 1, selectedCol: 3,
    render() {
      renders += 1;
      currentCell.textContent = String((cells.get("1,3") || {}).value || "");
    },
    lastRenderedRange: "0:50|0:26",
    lastSuccessRange: "0:50|0:26",
    requestRange(afterApply, options) {
      rangeCalls.push({ afterApply, options });
    },
    announce() {},
  };
  const inst = { grid, worksheetIndex: 0, sheetId: "sheet-1", loadedSheet: { id: "sheet-1" } };
  const writes = [];
  const D = {
    COL_WIDTH: 96, HEADER_WIDTH: 48, WORKSHEET_INDEX: 0,
    colName: (c) => String.fromCharCode(65 + c),
    rTop: (r) => r * 24, rH: () => 24,
    parseCellRef(ref) {
      const m = /^([A-Z]+)(\d+)$/.exec(String(ref || ""));
      if (!m) return null;
      return { col: m[1].charCodeAt(0) - 65, row: parseInt(m[2], 10) - 1 };
    },
    virtualGrid: grid, GridProto: {}, markSheetRecalc() {},
    syncCellLines() {},
    getActiveSheetInstance: () => inst,
    currentSheetId: () => "sheet-1",
    SheetAPI: {
      updateCell(ref, value) {
        writes.push({ ref, value });
        if (writes.length === 1) {
          return Promise.resolve({
            ok: false, stale: true,
            conflict: { current_seq: 29, current_value: "A-second", current_actor: "alice" },
          });
        }
        return Promise.resolve({ success: true, seq: 31, display_value: value });
      },
    },
  };
  const win = {
    document: doc,
    setTimeout, clearTimeout, console, Promise, Map, Date,
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    sessionStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    SheetDefaults: D,
    SheetVirtualGrid: grid,
    addEventListener() {},
    gbT: (key, fallback) => fallback || key,
  };
  win.window = win;
  win.globalThis = win;
  const env = { window: win, document: doc, Map, Promise, Date, console, setTimeout, clearTimeout };
  load(win, "sheet/js/constants/04b_collab_version.js", env);
  load(win, "sheet/js/constants/04_grid_editing.js", env);
  grid.editingCell = editCell;
  grid.onCellBlur({ target: editCell });
  await settle();
  const bar = doc.getElementById("sheet-conflict-bar");
  assert(bar, "keep-mine conflict bar is mounted");
  bar.children[2].children[0].click();
  await settle();
  assert.strictEqual(writes.length, 2, "keep mine resends on the conflict version");
  assert.strictEqual(writes[1].value, "B-second", "keep mine sends the local value");
  assert.strictEqual(cells.get("1,3").value, "B-second", "model holds the resolved value");
  assert.strictEqual(currentCell.textContent, "B-second",
    "keep-mine resolution repaints the live grid cell without reload");
  assert.strictEqual(formulaInput.value, "B-second",
    "keep-mine resolution updates the formula bar immediately");
  assert(renders >= 1, "keep-mine resolution re-renders the affected visible row");
  assert(rangeCalls.length >= 1 && rangeCalls[rangeCalls.length - 1].options &&
    rangeCalls[rangeCalls.length - 1].options.force === true,
    "keep-mine resolution forces an authoritative range refresh past the cached range");
}

function testRemoteFormulaOpShowsCachedValue() {
  const doc = makeDoc();
  const cells = new Map([
    ["1,1", { value: "15", formula: "" }],
    ["1,2", { value: "", formula: "" }],
  ]);
  const nodes = { "1,2": { textContent: "", dataset: {} } };
  const formulaInput = doc.createElement("input");
  formulaInput.id = "formulaInput";
  formulaInput.value = "";
  const rangeCalls = [];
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
        return nodes[match[1] + "," + match[2]] || null;
      },
    },
    windowBody: {
      querySelector(selector) {
        return selector === "#formulaInput" ? formulaInput : null;
      },
    },
    selectedRow: 1, selectedCol: 2,
    lastRenderedRange: "0:50|0:26",
    lastSuccessRange: "0:50|0:26",
    requestRange(afterApply, options) { rangeCalls.push(options || null); },
    announce() {},
  };
  const win = {
    document: doc,
    setTimeout, clearTimeout, console, Promise, Map, Date,
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    sessionStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    SheetDefaults: {
      WORKSHEET_INDEX: 0, notifyChartDataChanged() {}, syncCellLines() {},
      colName: (c) => String.fromCharCode(65 + c),
    },
    addEventListener() {},
  };
  win.window = win;
  win.globalThis = win;
  load(win, "sheet/js/constants/04b_collab_version.js",
    { window: win, document: doc, Map, Promise, Date, console, setTimeout, clearTimeout });
  const SV = win.SheetVersion;
  SV.applyRemote("sheet-1", grid, {
    msg_type: "cell_update", row: 1, col: 2, worksheet_index: 0, seq: 7,
    value: "=B2*2+1", formula: "=B2*2+1", display_value: "31",
  });
  const formulaCell = cells.get("1,2");
  assert.strictEqual(formulaCell.value, "31", "peer grid model stores the cached evaluated value");
  assert.strictEqual(formulaCell.formula, "=B2*2+1", "peer grid model preserves the formula text");
  assert.strictEqual(nodes["1,2"].textContent, "31", "peer grid paints the evaluated value, not raw formula");
  assert.strictEqual(nodes["1,2"].dataset.formula, "=B2*2+1", "cell keeps its formula for editing");
  assert.strictEqual(formulaInput.value, "=B2*2+1", "formula bar shows the formula for the selected peer cell");

  SV.applyRemote("sheet-1", grid, {
    msg_type: "cell_update", row: 1, col: 2, worksheet_index: 0, seq: 8,
    value: "42", display_value: "42",
  });
  const textCell = cells.get("1,2");
  assert.strictEqual(textCell.value, "42", "remote text update replaces the cached value");
  assert.strictEqual(textCell.formula, undefined, "remote text update clears the old formula");
  assert.strictEqual(nodes["1,2"].textContent, "42", "peer grid paints the new text");
  assert.strictEqual(nodes["1,2"].dataset.formula, "", "cell formula metadata is cleared");
  assert.strictEqual(formulaInput.value, "42", "formula bar falls back to the displayed text");

  // Reconnect/reconcile op payloads carry the same formula + cached value pair.
  SV.applyRemote("sheet-1", grid, {
    seq: 9, user_id: "peer",
    payload: { row: 1, col: 2, worksheet_index: 0, value: "=B2*3", formula: "=B2*3", display_value: "45" },
  });
  assert.strictEqual(cells.get("1,2").value, "45", "reconciled op stores the cached value");
  assert.strictEqual(cells.get("1,2").formula, "=B2*3", "reconciled op preserves the formula");
  assert.strictEqual(nodes["1,2"].textContent, "45", "reconciled op paints the evaluated value");
  assert.strictEqual(formulaInput.value, "=B2*3", "reconciled op updates the formula bar");
}

(async function main() {
  testConflictInterpolation();
  await testUndoUiWiring();
  await testOptimisticFormulaCommit();
  await testBlurOptimisticAndRollback();
  await testUpdateCellCoalescingAndFlush();
  await testRowOpsAndActorUndo();
  await testRowDeletePreviewRefusalAndRemoteRebase();
  await testKeepMineConflictRerendersDom();
  testRemoteFormulaOpShowsCachedValue();
  console.log("#3705 sheet collaboration UI offline checks: PASS");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
