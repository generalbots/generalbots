#!/usr/bin/env node
"use strict";

/* #4194 — offline regression for the ledger retry button, reopen canvas
 * destination state, failed-write replay and open-waiter resolution. Run:
 * node botui/ui/suite/tests/issue_4194_ledger_retry_reopen_offline.js */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SLIDES = path.resolve(__dirname, "..", "slides");
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function read(name) { return fs.readFileSync(path.join(SLIDES, name), "utf8"); }

function fakeNode(tag) {
  var node = {
    tagName: String(tag || "div").toUpperCase(),
    className: "",
    textContent: "",
    dataset: {},
    attributes: {},
    children: [],
    style: {},
    listeners: {},
    parentNode: null,
    _innerHTML: "",
    appendChild: function (child) {
      child.parentNode = this;
      this.children.push(child);
      return child;
    },
    insertBefore: function (child) {
      child.parentNode = this;
      this.children.push(child);
      return child;
    },
    removeChild: function (child) {
      var index = this.children.indexOf(child);
      if (index >= 0) this.children.splice(index, 1);
      child.parentNode = null;
      return child;
    },
    setAttribute: function (name, value) {
      this.attributes[name] = String(value);
      if (name === "class") this.className = String(value);
    },
    getAttribute: function (name) {
      if (name === "class") return this.className;
      return this.attributes[name];
    },
    addEventListener: function (name, fn) {
      (this.listeners[name] = this.listeners[name] || []).push(fn);
    },
    querySelector: function (selector) {
      if (selector === "[data-slides-ledger]") {
        return this.children.filter(function (child) {
          return child.getAttribute("data-slides-ledger");
        })[0] || null;
      }
      if (selector === ".sl-deck-state" || selector === ".sl-deck-warning") return null;
      return null;
    },
    click: function () {
      var list = this.listeners.click || [];
      list.forEach(function (fn) { fn({ preventDefault: function () {} }); });
    }
  };
  Object.defineProperty(node, "innerHTML", {
    get: function () { return this._innerHTML; },
    set: function (value) {
      this._innerHTML = String(value);
      if (!value) this.children = [];
    }
  });
  return node;
}

const host = fakeNode("div");
host.className = "sl-view-header";
const canvas = fakeNode("div");
canvas.dataset.deckId = "old-deck";
const doc = {
  cookie: "csrf_token=csrf-4194-token",
  readyState: "loading",
  addEventListener: function () {},
  querySelector: function (selector) {
    return selector === ".sl-view-header" ? host : null;
  },
  querySelectorAll: function () { return []; },
  getElementById: function (id) { return id === "slide-canvas" ? canvas : null; },
  createElement: fakeNode,
  body: fakeNode("body"),
  documentElement: fakeNode("html")
};

let fetchMode = "fail500";
const fetchCalls = [];
function response(ok, status, body) {
  return {
    ok: ok,
    status: status,
    headers: {},
    json: function () { return Promise.resolve(body || {}); },
    clone: function () { return { json: function () { return Promise.resolve(body || {}); } }; }
  };
}
const sandbox = {
  console: console,
  setTimeout: function () { return 0; },
  clearTimeout: function () {},
  setInterval: undefined,
  JSON: JSON,
  Object: Object,
  Array: Array,
  String: String,
  Number: Number,
  Math: Math,
  Date: Date,
  Promise: Promise,
  fetch: function (url, init) {
    fetchCalls.push({ url: url, init: init });
    if (String(url).indexOf("/api/slides/load") >= 0) return Promise.resolve(response(true, 200, {}));
    if (fetchMode === "fail500") return Promise.resolve(response(false, 500, { message: "storage unavailable" }));
    return Promise.resolve(response(true, 200, { model_revision: 123 }));
  },
  document: doc,
  gbT: function (key, fallback, params) {
    let text = fallback || key;
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  },
  gbSlidesDeckMeta: function () {
    return {
      id: "deck-4194", persisted: true,
      saveTarget: { bucket: "gbo", path: "users/u1/presentations/deck-4194.json" }
    };
  }
};
sandbox.window = sandbox;
vm.createContext(sandbox);
vm.runInContext(read("modules/99a_deck_ledger_model.js"), sandbox, { filename: "99a_deck_ledger_model.js" });
vm.runInContext(read("modules/99b_deck_ledger.js"), sandbox, { filename: "99b_deck_ledger.js" });
vm.runInContext(read("modules/99d_deck_ledger_watch.js"), sandbox, { filename: "99d_deck_ledger_watch.js" });

const Ledger = sandbox.GBSlidesLedger;
check(!!Ledger, "ledger API loaded with watcher");

const base = { slides: [{ layout: "blank", elements: [
  { id: "shape-1", element_type: "shape", x: 0, y: 0, width: 10, height: 10, rotation: 0,
    style: { fill: "#111111" }, content: { text: "A" } }
] }] };
const edited = { slides: [{ layout: "blank", elements: [
  { id: "shape-1", element_type: "shape", x: 0, y: 0, width: 10, height: 10, rotation: 25,
    style: { fill: "#ff0000" }, content: { text: "A" } }
] }] };
Ledger.state.baseline = base;
Ledger.state.current = edited;

// Destination stays honest while a reopened deck's canvas still shows the old deck.
check(Ledger.destinationText() === "Opening presentation…",
  "ledger destination waits for the reopened deck canvas instead of claiming the old canvas");
canvas.dataset.deckId = "deck-4194";
check(/users\/u1\/presentations\/deck-4194\.json/.test(Ledger.destinationText()),
  "ledger destination names the target once the matching canvas is mounted");
canvas.dataset.deckId = "old-deck";

// Render a failed export: the retry button appears and invokes Save PPTX.
let exportRetries = 0;
sandbox.GBSlidesSavePptx = function () { exportRetries += 1; return Promise.resolve(true); };
Ledger.markExportFailed({ message: "HTTP 503" });
Ledger.render();
let ledgerNode = host.querySelector("[data-slides-ledger]");
check(!!ledgerNode, "ledger node rendered in the view header");
let retryButton = ledgerNode.children.filter(function (child) {
  return child.getAttribute("data-slides-ledger-retry") === "export";
})[0];
check(!!retryButton && retryButton.textContent === "Retry export",
  "failed export renders a labelled retry button");
check(Ledger.dirty().length === 1, "failed export keeps the dirty change in the ledger");
retryButton.click();
check(exportRetries === 1 && Ledger.state.retryKind === "" && Ledger.dirty().length === 1,
  "retry button re-runs Save PPTX without losing pending edits");

async function main() {
  // A failed write is surfaced and retried by replaying the safe POST payload.
  fetchMode = "fail500";
  await sandbox.fetch("/api/slides/element/update", {
    method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ element_id: "shape-1" })
  });
  await Promise.resolve();
  await Promise.resolve();
  check(Ledger.state.modelFailed === true && Ledger.state.retryKind === "save",
    "failed element write marks the model failed with a retry action");
  check(Ledger.state.modelSaved === false, "failed write is never shown as saved");
  const before = fetchCalls.length;
  fetchMode = "ok";
  await Ledger.retry();
  await Promise.resolve();
  check(fetchCalls.length === before + 1 &&
    fetchCalls[fetchCalls.length - 1].url === "/api/slides/element/update",
    "retry replays the failed mutation instead of discarding work");
  check(Ledger.state.modelFailed === false && Ledger.state.modelSaved === true &&
    Ledger.state.retryKind === "",
    "successful retry clears the failed-write state");

  // Failed export fetch marks the ledger and exposes the export retry path.
  fetchMode = "fail500";
  await sandbox.fetch("/api/slides/export", { method: "POST", body: "{}" });
  await Promise.resolve();
  await Promise.resolve();
  check(Ledger.state.exportFailed === true && Ledger.state.retryKind === "export",
    "failed export response marks export failed with a retry action");

  // Open waiter resolves only for the current generation and is superseded on
  // a newer open, matching the timed gbSlidesOpenDeck canvas check contract.
  const guardSandbox = {
    console: console,
    Promise: Promise,
    Object: Object,
    JSON: JSON,
    window: null,
    document: { addEventListener: function () {} },
    slidesScope: function () { return { isConnected: true, ownerDocument: null }; }
  };
  guardSandbox.window = guardSandbox;
  vm.createContext(guardSandbox);
  vm.runInContext(read("modules/98_open_guard.js"), guardSandbox, { filename: "98_open_guard.js" });
  const gen1 = guardSandbox.beginDeckOpen();
  const first = guardSandbox.waitForDeckOpen(gen1, "deck-1");
  guardSandbox.resolveDeckOpenWaiters(gen1, "deck-1", { ok: true, canvas: true });
  const firstResult = await first;
  check(firstResult.ok === true && firstResult.canvas === true && firstResult.id === "deck-1",
    "deck open waiter resolves with canvas readiness for the requested deck");
  const gen2 = guardSandbox.beginDeckOpen();
  const superseded = guardSandbox.waitForDeckOpen(gen2, "deck-2");
  guardSandbox.beginDeckOpen();
  const supersededResult = await superseded;
  check(supersededResult.ok === false && supersededResult.superseded === true,
    "a newer deck open resolves older waiters as superseded");

  if (failures.length) {
    console.error(`\n${failures.length} failure(s), ${passed} passed`);
    process.exit(1);
  }
  console.log(`ok — ${passed} checks passed`);
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
