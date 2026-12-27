#!/usr/bin/env node
"use strict";
/*
 * #3716 — offline proof that Docs, Sheets and Slides catch up missed edits
 * after reconnect and after the server's explicit resync frame.
 *
 * Run: node botui/ui/suite/tests/issue_3716_collab_reconnect_resync_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const read = (rel) => fs.readFileSync(path.join(SUITE, rel), "utf8");

function settle(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 6); i += 1) {
    chain = chain.then(() => new Promise((resolve) => setImmediate(resolve)));
  }
  return chain;
}

function makeNode(tag) {
  const node = {
    tagName: String(tag || "div").toUpperCase(),
    nodeType: 1,
    id: "",
    className: "",
    attributes: {},
    dataset: {},
    style: {},
    children: [],
    parentNode: null,
    textContent: "",
    innerHTML: "",
    value: "",
    classList: {
      contains(name) { return (" " + node.className + " ").indexOf(" " + name + " ") >= 0; },
      add(name) { node.className = (node.className + " " + name).trim(); }
    },
    setAttribute(key, value) {
      this.attributes[key] = String(value);
      if (key === "id") this.id = String(value);
      if (key === "class") this.className = String(value);
    },
    getAttribute(key) {
      return Object.prototype.hasOwnProperty.call(this.attributes, key)
        ? this.attributes[key] : null;
    },
    removeAttribute(key) { delete this.attributes[key]; },
    addEventListener() {},
    appendChild(child) { child.parentNode = this; this.children.push(child); return child; },
    removeChild(child) {
      const i = this.children.indexOf(child);
      if (i >= 0) this.children.splice(i, 1);
      child.parentNode = null;
      return child;
    },
    closest() { return null; },
    querySelector() { return null; },
    querySelectorAll() { return []; }
  };
  return node;
}

function makeDoc() {
  const doc = {
    readyState: "complete",
    _listeners: {},
    createElement: (tag) => makeNode(tag),
    addEventListener(type, fn) { (this._listeners[type] = this._listeners[type] || []).push(fn); },
    removeEventListener() {},
    getElementById() { return null; },
    querySelector() { return null; }
  };
  return doc;
}

function load(window, rel) {
  const sandbox = {
    window,
    document: window.document,
    localStorage: window.localStorage,
    sessionStorage: window.sessionStorage,
    setTimeout,
    clearTimeout,
    setInterval,
    clearInterval,
    Date,
    Promise,
    console,
    fetch: window.fetch,
    encodeURIComponent,
    decodeURIComponent,
    MutationObserver: function () { this.observe = function () {}; }
  };
  if (window.DocsConflictGuard) sandbox.DocsConflictGuard = window.DocsConflictGuard;
  vm.createContext(sandbox);
  vm.runInContext(read(rel), sandbox, { filename: path.basename(rel) });
  return sandbox;
}

async function testDocsReconnectAndResyncCatchUp() {
  const doc = makeDoc();
  const article = makeNode("article");
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = "doc-3716";
  article.innerHTML = "<p>Base</p>";
  doc.querySelector = (sel) => sel === "article[contenteditable]" ? article : null;
  const window = {
    document: doc,
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    sessionStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    location: { protocol: "http:", host: "suite.test" },
    setTimeout, clearTimeout, setInterval, clearInterval,
    encodeURIComponent, decodeURIComponent,
    GBCollab: {
      opts: {}, connect(opts) { this.opts = opts; window.__docsOpts = opts; },
      disconnect() {}, dispose() {}, _scheduleReconnect() {},
      helpers: { renderTypingIndicator() {} }
    },
    DocsPresence: { clearAll() {}, sync() {}, cursor() {}, selection() {} },
    DocsNav: { markEditorStale(reason) { window.__stale = reason; } },
    GBCollabA11y: { announce(text) { window.__announced = text; } }
  };
  window.window = window;
  const requests = [];
  let remote = { id: "doc-3716", title: "Doc", content: "<p>Base</p><p>Remote</p>", version: 2 };
  window.fetch = (url, opts) => {
    requests.push({ url, opts });
    return Promise.resolve({ ok: true, json: () => Promise.resolve(remote) });
  };
  load(window, "docs/docs-conflict-merge.js");
  load(window, "docs/docs-conflict-guard.js");
  load(window, "docs/modules/05_collab.js");
  load(window, "docs/modules/05b_collab_resync.js");
  const api = (function () {
    const source = read("docs/modules/05_collab.js") + "\nreturn { initCollab: initCollab };";
    const context = {
      window, document: doc, localStorage: window.localStorage,
      sessionStorage: window.sessionStorage, setTimeout, clearTimeout,
      MutationObserver: function () { this.observe = function () {}; },
      console, encodeURIComponent, decodeURIComponent, Promise, Date
    };
    return vm.runInContext("(function(){" + source + "})()", vm.createContext(context));
  })();
  // The module above loaded in its own context; load the resync helper on the
  // same shared window object used by its callbacks.
  api.initCollab();
  const opts = window.__docsOpts;
  assert(opts && typeof opts.onConnect === "function", "docs captures onConnect");

  // Reconnect: local body is unchanged from the adopted base -> remote body wins.
  window.DocsConflictGuard.adopt(article, { id: "doc-3716", version: 1 });
  await opts.onConnect();
  await settle();
  assert.strictEqual(requests[0].url, "/api/docs/load?id=doc-3716", "docs fetches the authoritative body on reconnect");
  assert(article.innerHTML.indexOf("Remote") >= 0, "docs applies the missed remote body on reconnect");
  assert.strictEqual(window.DocsConflictGuard.state("doc-3716").baseVersion, 2, "docs advances its merge base");

  // Local edit plus remote edit: three-way merge keeps both blocks.
  article.innerHTML = "<p>Base</p><p>Local</p>";
  remote = { id: "doc-3716", title: "Doc", content: "<p>Base</p><p>Remote 2</p>", version: 3 };
  opts.onResync({ reason: "lagged", skipped: 4 });
  await settle();
  assert(article.innerHTML.indexOf("Local") >= 0 && article.innerHTML.indexOf("Remote 2") >= 0,
    "docs resync merges a local offline edit with the remote body");
  assert.strictEqual(window.__gbLastResync.skipped, 4, "docs keeps the explicit resync state");
  assert.strictEqual(window.__stale, "remote-resync", "docs marks editor history stale on resync");
}

async function testSheetReconcileAndResyncCatchUp() {
  const window = {
    document: makeDoc(),
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    sessionStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    setTimeout, clearTimeout, console, Promise,
    SheetDefaults: { notifyChartDataChanged() {} }
  };
  window.window = window;
  const cells = new Map();
  const grid = {
    instance: { worksheetIndex: 0 },
    cells: {
      get(key) { return cells.get(key); },
      set(key, value) { cells.set(key, value); },
      applyServer(key, value) { cells.set(key, value); }
    }
  };
  const requests = [];
  let response = {
    version: 4,
    oldest_seq: 1,
    truncated: false,
    ops: [{
      kind: "cell_update", seq: 4, user_id: "u2",
      payload: { row: 1, col: 1, worksheet_index: 0, value: "42" }
    }]
  };
  let reloaded = null;
  window.fetch = (url) => {
    requests.push(url);
    return Promise.resolve({ ok: true, json: () => Promise.resolve(response) });
  };
  window.loadSheet = (id) => { reloaded = id; };
  load(window, "sheet/js/constants/04b_collab_version.js");
  const SV = window.SheetVersion;
  SV.reset("sheet-1", 3);
  const reconciled = await SV.reconcile("sheet-1", () => grid);
  assert.strictEqual(requests[0], "/api/sheet/sheet-1/ops?since=3", "sheet asks for ops after its cursor");
  assert.strictEqual(reconciled.applied, 1, "sheet applies the missed cell op");
  assert.strictEqual(cells.get("1,1").value, "42", "sheet grid receives the missed cell");
  assert.strictEqual(SV.cursor("sheet-1"), 4, "sheet cursor advances to server version");

  response = { version: 9, truncated: false, resync_required: true, ops: [] };
  await SV.reconcile("sheet-1", () => grid);
  assert.strictEqual(reloaded, "sheet-1", "sheet resync_required reloads the workbook");
  assert.strictEqual(SV.cursor("sheet-1"), 9, "sheet adopts the authoritative version on resync");

  // Wire-level resync forces reconcile even when the socket did not drop.
  let reconcileCalls = 0;
  let flushed = 0;
  const shared = {
    setOnline() {},
    flush() { flushed += 1; return Promise.resolve({ synced: 0 }); }
  };
  const stubSV = {
    cursor: () => 3,
    hasCursor: () => true,
    isStale: () => false,
    reconcile: () => { reconcileCalls += 1; return Promise.resolve({ ok: true, applied: 2 }); },
    refresh: () => Promise.resolve(3),
    markStale() {},
    announce() {}
  };
  const replayWindow = {
    document: makeDoc(), setTimeout, clearTimeout, console, Promise,
    GBCollab: { send: () => true },
    SheetAnchors: { pointOf: () => null }
  };
  replayWindow.window = replayWindow;
  load(replayWindow, "sheet/js/constants/06a_offline_replay.js");
  const replay = replayWindow.SheetOfflineReplay.wireSheet("sheet-1", stubSV, () => grid, { WORKSHEET_INDEX: 0 });
  let notes = 0;
  await replay.resync(shared, () => { notes += 1; }, () => {});
  assert.strictEqual(reconcileCalls, 1, "sheet explicit resync fetches missed ops even without disconnect");
  assert.strictEqual(flushed, 1, "sheet resync flushes retained offline changes after reconcile");
  assert.strictEqual(notes, 1, "sheet reports reconciled changes");
}

async function testSlidesReconnectAndResyncCatchUp() {
  const doc = makeDoc();
  const canvas = makeNode("div");
  canvas.id = "slide-canvas";
  canvas.dataset.slideId = "0";
  const element = makeNode("div");
  element.className = "sl-element";
  element.dataset.id = "el-1";
  element.style.left = "137.209px";
  element.style.top = "224.806px";
  element.textContent = "Old";
  const byId = { "el-1": element };
  canvas.querySelectorAll = (sel) => sel === ".sl-element" ? [element] : [];
  canvas.querySelector = (sel) => sel.indexOf("el-1") >= 0 ? element : null;
  doc.getElementById = (id) => id === "slide-canvas" ? canvas : null;
  const window = {
    document: doc,
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    sessionStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    __SLIDES_PRESENTATION_ID: "deck-1",
    setTimeout, clearTimeout, console, Promise,
    fetch: (url) => {
      window.__slideFetch = url;
      return Promise.resolve({
        ok: true,
        json: () => Promise.resolve({
          id: "deck-1",
          slides: [{
            id: "s0",
            elements: [{
              id: "el-1", element_type: "text",
              x: 162.015, y: 241.343, width: 150, height: 90, rotation: 10,
              content: { text: "Moved" },
              style: { font_weight: "700", color: "#123456" }
            }]
          }]
        })
      });
    }
  };
  window.window = window;
  window.SlideCanvas = {
    activeCanvas: () => canvas,
    elementById: (id) => byId[id] || null,
    syncHandles() {},
    updateRotationInput() {}
  };
  load(window, "slides/modules/04f_collab_resync.js");
  const result = await window.SlidesCollabResync.catchUp();
  assert.strictEqual(window.__slideFetch, "/api/slides/deck-1", "slides fetches the authoritative deck on reconnect");
  assert(result && result.ok && result.applied === 1, "slides applies one missed element update");
  assert.strictEqual(element.style.left, "162.015px", "slides moves the missed element left position");
  assert.strictEqual(element.style.top, "241.343px", "slides moves the missed element top position");
  assert.strictEqual(element.style.width, "150px", "slides updates missing geometry");
  assert.strictEqual(element.style.transform, "rotate(10deg)", "slides updates rotation");
  assert.strictEqual(element.textContent, "Moved", "slides updates missed text");
  assert.strictEqual(element.style.fontWeight, "700", "slides applies missed style");
  assert.strictEqual(window.__SLIDES_PRESENTATION__.slides[0].elements[0].x, 162.015,
    "slides keeps the authoritative deck model for later reads");

  // Structural difference: re-fetch the current slide view in place.
  let refreshIndex = null;
  window.htmx = {};
  window.refreshSlideView = (index) => { refreshIndex = index; };
  const structural = window.SlidesCollabResync.applyDeck({
    id: "deck-1",
    slides: [{ id: "s0", elements: [] }]
  }, { id: "deck-1" });
  assert(structural.structural === true, "slides detects an element removed remotely");
  assert.strictEqual(refreshIndex, 0, "slides refreshes only the current slide when structure changed");
}

function testWiring() {
  const docs = read("docs/docs.html");
  const sheet = read("sheet/sheet.html");
  const slides = read("slides/slides.html");
  assert(docs.indexOf("/suite/docs/modules/05b_collab_resync.js") >= 0, "docs loads resync catch-up");
  assert(slides.indexOf("/suite/slides/modules/04f_collab_resync.js") >= 0, "slides loads resync catch-up");
  assert(sheet.indexOf("/suite/sheet/js/constants/06a_offline_replay.js") >= 0, "sheet loads offline/resync replay");
  assert(read("slides/modules/04_events.js").indexOf("SlidesCollabResync.catchUp") >= 0,
    "slides connect and resync callbacks trigger catch-up");
  assert(read("sheet/js/constants/06_boot.js").indexOf("catchUpSheet(true)") >= 0,
    "sheet resync callback triggers catch-up");
  assert(read("docs/modules/05_collab.js").indexOf("docsCollabCatchUp(currentDocId)") >= 0,
    "docs connect and resync callbacks trigger catch-up");
  const collab = read("js/collab.js");
  assert(collab.indexOf("docs: true, sheet: true, slides: true") >= 0,
    "shared collab socket covers Docs, Sheet and Slides");
  [["Docs", docs], ["Sheet", sheet], ["Slides", slides]].forEach(function (pair) {
    assert(pair[1].indexOf("/suite/js/collab-socket.js") >= 0 &&
      pair[1].indexOf("/suite/js/collab.js") >= 0,
      pair[0] + " loads the shared watchdog/reconnect client");
  });
}

(async function main() {
  await testDocsReconnectAndResyncCatchUp();
  await testSheetReconcileAndResyncCatchUp();
  await testSlidesReconnectAndResyncCatchUp();
  testWiring();
  console.log("#3716 collab reconnect/resync offline checks: PASS");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
