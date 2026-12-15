"use strict";

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");
const { colIndex } = require("./issue_3705_five_editor_model.js");

const ROOT = path.resolve(__dirname, "../../../..");
const SOURCES = [
  "botui/ui/suite/js/collab-socket.js",
  "botui/ui/suite/js/collab.js",
  "botui/ui/suite/js/collab-undo.js",
  "botui/ui/suite/js/collab-anchors.js",
  "botui/ui/suite/sheet/js/constants/04b_collab_version.js",
  "botui/ui/suite/sheet/js/constants/05_sheet_api.js",
  "botui/ui/suite/sheet/js/constants/06a_offline_replay.js",
];
const CODE = SOURCES.map((rel) => ({
  rel,
  text: fs.readFileSync(path.join(ROOT, rel), "utf8"),
}));

function createClient(env, identity, options) {
  const opts = options || {};
  const document = createDocument();
  const store = Object.create(null);
  const storage = {
    getItem(key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
    setItem(key, value) { store[key] = String(value); },
    removeItem(key) { delete store[key]; },
  };
  const listeners = Object.create(null);
  let timerId = 0;
  const timers = new Map();

  const sandbox = {
    console: { log() {}, error() {}, warn() {}, debug() {}, info() {} },
    Promise, JSON, Math, Date,
    localStorage: storage,
    sessionStorage: storage,
    document,
    navigator: { language: "en", clipboard: { readText() { return Promise.resolve(""); } } },
    location: { protocol: "http:", host: "suite.test", href: "http://suite.test/sheet" },
    gbT(key, fallback) { return fallback; },
    gbLogError() {},
    gbFormatDateTime(value) { return String(value); },
    setTimeout(fn, ms) {
      timerId += 1;
      timers.set(timerId, { at: now + Number(ms || 0), fn, interval: 0 });
      return timerId;
    },
    clearTimeout(id) { timers.delete(id); },
    setInterval(fn, ms) {
      timerId += 1;
      timers.set(timerId, { at: now + Number(ms || 0), fn, interval: Number(ms) || 1 });
      return timerId;
    },
    clearInterval(id) { timers.delete(id); },
    addEventListener(name, fn) { (listeners[name] = listeners[name] || []).push(fn); },
  };
  let now = 0;
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;

  async function advance(ms) {
    const target = now + Number(ms || 0);
    for (;;) {
      let next = null;
      timers.forEach((timer, id) => {
        if (timer.at <= target && (!next || timer.at < next.timer.at)) next = { id, timer };
      });
      if (!next) break;
      now = next.timer.at;
      if (next.timer.interval) next.timer.at += next.timer.interval;
      else timers.delete(next.id);
      next.timer.fn();
      // A reconnect schedules its next attempt from the close event, not from
      // the timer callback; let those microtasks run before the next timer.
      for (let i = 0; i < 4; i += 1) await Promise.resolve();
    }
    now = target;
  }

  storage.setItem("gb-user-data", JSON.stringify({ id: identity.id, display_name: identity.name }));
  // A cookie-only session deliberately has no JS-readable token (#3705).
  if (!opts.cookieSession) storage.setItem("gb-ws-token", "test-token");

  const grid = {
    cells: new CellMap(),
    instance: { worksheetIndex: 0, sheetId: null, loadedSheet: null, windowId: "win-" + identity.id },
    lastRenderedRange: "0:1000|0:100",
    bodyInner: document.createElement("div"),
    requestRange() {},
  };
  grid.root = document.createElement("div");
  document.body.appendChild(grid.root);

  function fetchStub(url, options) {
    try {
      return Promise.resolve(env.http(identity.id, String(url), options || {}));
    } catch (error) {
      return Promise.reject(error);
    }
  }

  let lastSocketUrl = "";
  class FakeSocket {
    constructor(url) {
      lastSocketUrl = String(url);
      this.url = url;
      this.readyState = 0;
      this.listeners = Object.create(null);
      this._client = identity.id;
      env.hub.attach(this, identity.id, docIdOfUrl(url));
    }
    addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); }
    _fire(type, event) {
      (this.listeners[type] || []).slice().forEach((fn) => fn(event));
    }
    send(raw) {
      if (this.readyState !== 1) return false;
      try { env.hub.receive(this, JSON.parse(String(raw))); return true; } catch (_) { return false; }
    }
    close() {
      if (this.readyState >= 2) return;
      this.readyState = 2;
      env.hub.detach(this);
      Promise.resolve().then(() => this._fire("close", { code: 1000, reason: "" }));
    }
  }
  sandbox.WebSocket = FakeSocket;

  const context = vm.createContext(sandbox);
  sandbox.SheetDefaults = {
    WORKSHEET_INDEX: 0,
    parseCellRef(ref) {
      const match = String(ref || "").match(/^([A-Z]+)(\d+)$/);
      if (!match) return null;
      return { row: Number(match[2]) - 1, col: colIndex(match[1]) };
    },
    currentSheetId() { return grid.instance.loadedSheet && grid.instance.loadedSheet.id; },
    getActiveSheetInstance() { return grid.instance; },
    setActiveSheetInstance() {},
    pendingWrites: new Map(),
    dirtyRevisions: new Map(),
  };
  sandbox.GBSession = { fetch: fetchStub, token() { return ""; } };
  sandbox.fetch = fetchStub;
  CODE.forEach(({ rel, text }) => vm.runInContext(text, context, { filename: rel }));

  const client = {
    id: identity.id,
    name: identity.name,
    sandbox,
    document,
    grid,
    docId: null,
    selection: null,
    presence: [],
    conflict: null,
    conflictDone: null,
    historyDone: null,
    init(savedId) {
      client.docId = savedId;
      grid.instance.sheetId = savedId;
      grid.instance.loadedSheet = { id: savedId };
      const collab = sandbox.GBCollab;
      const SV = sandbox.SheetVersion;
      const offline = sandbox.SheetOfflineReplay.wireSheet(savedId, SV, () => grid, sandbox.SheetDefaults);
      const original = collab._dispatch;
      collab._dispatch = function (msg) {
        if (msg && (msg.msg_type === "undo_ack" || msg.msg_type === "undo_refused")) {
          if (client.historyDone) {
            const done = client.historyDone;
            client.historyDone = null;
            done(msg);
          }
          return;
        }
        return original.apply(this, arguments);
      };
      client.offline = offline;
      client.ready = SV.refresh(savedId).then(() => collab.connect({
        app: "sheet",
        docId: savedId,
        url: "ws://suite.test/ws/sheet/" + encodeURIComponent(savedId) +
          (opts.cookieSession ? "" : "?token=test-token"),
        collaboratorsEl: document.createElement("div"),
        opLogUrl(id, since) { return "/api/sheet/" + encodeURIComponent(id) + "/ops?since=" + since; },
        opSeqOf(op) { return op.seq; },
        onConnect() {
          offline.reconnect(sandbox.GBUndoEngine, () => {}, () => {});
        },
        onDisconnect() {
          SV.markStale(savedId);
          sandbox.GBUndoEngine.setOnline(false);
        },
        onEdit(msg) { SV.applyRemote(savedId, grid, msg); },
        onSelection(msg) { client.selection = msg; },
        onPresence(users) { client.presence = users; },
        onMessage(msg) {
          if (offline.consume(msg)) return;
          if (msg && msg.msg_type === "cell_conflict") SV.applyRemote(savedId, grid, msg);
        },
      }));
      const engine = sandbox.GBUndoEngine;
      engine.configure({
        actor: identity.id,
        app: "sheet",
        maxDepth: 100,
        read(key) { return cellText(grid, key); },
        apply(key, value) { applyKey(grid, key, value); },
        persist(key, value) {
          const point = String(key).split(",").map(Number);
          return client.write(point[1], point[0], value, { direct: true });
        },
      });
      return client.ready;
    },
    seed(workbook) {
      grid.cells.clear();
      const data = workbook.worksheets[0] && workbook.worksheets[0].data || {};
      Object.keys(data).forEach((key) => {
        const item = data[key];
        grid.cells.set(key, { value: item.value, formula: item.formula || null });
      });
    },
    switchTab(index, workbook) {
      grid.instance.worksheetIndex = index;
      sandbox.SheetDefaults.WORKSHEET_INDEX = index;
      grid.cells.clear();
      const data = workbook.worksheets[index] && workbook.worksheets[index].data || {};
      Object.keys(data).forEach((key) => {
        const item = data[key];
        grid.cells.set(key, { value: item.value, formula: item.formula || null });
      });
    },
    async reload() {
      const response = await sandbox.fetch("/api/sheet/load?id=" + encodeURIComponent(client.docId));
      const workbook = await response.json();
      client.workbook = workbook;
      return workbook;
    },
    write(row, col, value, opts) {
      const ref = colName(col) + (row + 1);
      const key = row + "," + col;
      const before = cellText(grid, key);
      const api = sandbox.SheetDefaults.SheetAPI;
      const ctx = { sheetId: client.docId, worksheetIndex: grid.instance.worksheetIndex };
      return api.updateCell(ref, value, ctx).then((result) => {
        if (result && result.queued) {
          applyKey(grid, key, value);
          sandbox.GBUndoEngine.noteLocal(key, before, value);
          return result;
        }
        if (result && result.stale) {
          client.pendingConflict = client.resolveStale(key, value, result.conflict);
          return result;
        }
        if (result && result.ok === false) return result;
        applyKey(grid, key, value);
        if (typeof result.seq === "number") {
          sandbox.SheetVersion.observe(client.docId, result.seq);
          sandbox.SheetVersion.markApplied(client.docId, key, result.seq);
        }
        if (!(opts && opts.noUndo)) sandbox.GBUndoEngine.noteLocal(key, before, value);
        return result;
      });
    },
    paste(row, col, values) {
      const changes = [];
      let chain = Promise.resolve();
      values.forEach((value, index) => {
        const r = row + Math.floor(index / 3);
        const c = col + (index % 3);
        const key = r + "," + c;
        changes.push({ key, before: cellText(grid, key), after: value });
        chain = chain.then(() => client.write(r, c, value, { direct: true, noUndo: true }));
      });
      return chain.then(() => {
        sandbox.GBUndoEngine.noteBulk(changes);
      });
    },
    resolveStale(key, mine, conflict) {
      const parts = String(key).split(",").map(Number);
      const ref = colName(parts[1]) + (parts[0] + 1);
      return new Promise((resolve) => {
        client.conflict = { key, mine, conflict };
        client.conflictDone = resolve;
        sandbox.SheetVersion.showConflict({
          docId: client.docId,
          ref,
          mine,
          conflict,
          onResolve(kind, value) {
            const SV = sandbox.SheetVersion;
            if (typeof conflict.current_seq === "number") {
              SV.markApplied(client.docId, key, conflict.current_seq);
              SV.observe(client.docId, conflict.current_seq);
            }
            client.conflict = null;
            if (kind === "take") {
              applyKey(grid, key, value);
              if (client.conflictDone) { const done = client.conflictDone; client.conflictDone = null; done({ kind, value }); }
              return;
            }
            applyKey(grid, key, value);
            client.write(parts[0], parts[1], value).then((result) => {
              if (client.conflictDone) { const done = client.conflictDone; client.conflictDone = null; done({ kind, value, result }); }
            });
          },
        });
      });
    },
    clickConflict(label) {
      const buttons = document.querySelectorAll(".sheet-conflict-action");
      const button = buttons.filter((node) => node.textContent === label)[0];
      if (!button) return false;
      button.click();
      return true;
    },
    offlineEdit(row, col, value) {
      const key = row + "," + col;
      const before = cellText(grid, key);
      applyKey(grid, key, value);
      const engine = sandbox.GBUndoEngine;
      engine.setOnline(false);
      engine.noteLocal(key, before, value);
    },
    undo() {
      const collab = sandbox.GBCollab;
      if (!collab.isConnected()) return Promise.resolve(sandbox.GBUndoEngine.undo());
      return new Promise((resolve) => {
        client.historyDone = (msg) => {
          if (msg.msg_type === "undo_ack") {
            (msg.applied || []).forEach((item) => {
              sandbox.SheetVersion.applyRemote(client.docId, grid, {
                row: item.row, col: item.col, value: item.value, seq: item.seq,
                worksheet_index: item.worksheet_index, user_id: client.id,
              });
            });
          }
          const engine = sandbox.GBUndoEngine;
          const stacks = engine.stacksFor(client.id);
          const record = (msg.msg_type === "undo_ack" ? stacks.undo : stacks.undo).pop();
          if (record && msg.msg_type === "undo_ack") stacks.redo.push(record);
          resolve(msg);
        };
        if (!collab.send("undo", {})) { client.historyDone = null; resolve({ ok: false, reason: "offline" }); }
      });
    },
    advance,
    timers,
    socketUrl() { return lastSocketUrl; },
    now() { return now; },
  };
  return client;
}

class CellMap extends Map {
  applyServer(key, next) { this.set(key, next); }
}

function cellText(grid, key) {
  const data = grid.cells.get(key);
  if (!data) return "";
  return data.formula || (data.value == null ? "" : String(data.value));
}

function applyKey(grid, key, value) {
  const text = value == null ? "" : String(value);
  const data = grid.cells.get(key) || {};
  if (text.startsWith("=")) {
    data.value = "";
    data.formula = text;
  } else {
    data.value = text;
    data.formula = null;
  }
  grid.cells.set(key, data);
}

function colName(index) {
  let n = index + 1;
  let out = "";
  while (n > 0) {
    const r = (n - 1) % 26;
    out = String.fromCharCode(65 + r) + out;
    n = Math.floor((n - 1) / 26);
  }
  return out;
}

function docIdOfUrl(url) {
  const match = String(url).match(/\/ws\/sheet\/([^?]+)/);
  return match ? decodeURIComponent(match[1]) : "";
}

module.exports = { createClient };

