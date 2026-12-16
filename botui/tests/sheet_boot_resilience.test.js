"use strict";

// Regression coverage for the /suite/sheet/sheet.html boot race:
// 1) the htmx json-enc extension must not throw when it executes before
//    htmx.min.js has been injected (window.htmx undefined);
// 2) VirtualGrid.getOrCreateHeaderColNode must tolerate a null bodyInner
//    instead of throwing "Cannot read properties of null (reading 'appendChild')".

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.join(__dirname, "..");
const HTMX_EXTENSION = path.join(ROOT, "ui", "suite", "js", "vendor", "htmx-json-enc.js");
const MINIMAL_EXTENSION = path.join(ROOT, "ui", "minimal", "js", "vendor", "htmx-json-enc.js");
const SHEET_CONSTANTS = path.join(ROOT, "ui", "suite", "sheet", "js", "constants", "01_constants.js");
const SHEET_CACHE = path.join(ROOT, "ui", "suite", "sheet", "js", "constants", "01b_cell_cache.js");
const SHEET_GEOMETRY = path.join(ROOT, "ui", "suite", "sheet", "js", "constants", "02_grid_geometry.js");

let passed = 0;
let failed = 0;

function check(label, fn) {
  try {
    fn();
    passed++;
    console.log("ok - " + label);
  } catch (error) {
    failed++;
    console.error("FAIL - " + label);
    console.error("  " + (error && error.stack ? error.stack : error));
  }
}

function assert(cond, message) {
  if (!cond) throw new Error(message || "assertion failed");
}

function assertEqual(actual, expected, message) {
  const a = JSON.stringify(actual);
  const e = JSON.stringify(expected);
  if (a !== e) throw new Error((message || "not equal") + "\n  expected: " + e + "\n  actual:   " + a);
}

// ---------------------------------------------------------------------------
// 1) htmx extension loaded before htmx
// ---------------------------------------------------------------------------

function loadExtensionWithoutHtmx() {
  const timers = [];
  const listeners = {};
  const documentListeners = {};
  const sandbox = {
    console: console,
    setTimeout: function (fn) { timers.push(fn); return timers.length; },
    clearTimeout: function () {},
  };
  sandbox.window = sandbox;
  sandbox.document = {
    addEventListener: function (name, fn) {
      (documentListeners[name] = documentListeners[name] || []).push(fn);
    },
  };
  sandbox.addEventListener = function (name, fn) {
    (listeners[name] = listeners[name] || []).push(fn);
  };
  sandbox.globalThis = sandbox;

  const context = vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(HTMX_EXTENSION, "utf8"), context, { filename: "htmx-json-enc.js" });

  return { sandbox: sandbox, timers: timers, listeners: listeners, documentListeners: documentListeners };
}

function fakeHtmx() {
  return {
    extensions: {},
    defineExtension: function (name, definition) {
      this.extensions[name] = definition;
    },
  };
}

check("extension before htmx: does not throw (window.htmx undefined)", function () {
  const loaded = loadExtensionWithoutHtmx();
  assert(loaded.timers.length > 0, "expected a deferred registration poll");
  assert(!loaded.sandbox.__gbJsonEncRegistered, "must not claim registration before htmx exists");
});

check("extension before htmx: registers json-enc once htmx appears", function () {
  const loaded = loadExtensionWithoutHtmx();
  const htmx = fakeHtmx();
  loaded.sandbox.htmx = htmx;
  while (loaded.timers.length) {
    const timer = loaded.timers.shift();
    timer();
  }
  assert(loaded.sandbox.__gbJsonEncRegistered, "extension was not registered after htmx appeared");
  const definition = htmx.extensions["json-enc"];
  assert(definition && typeof definition.encodeParameters === "function", "json-enc definition missing");
  const evt = { detail: { headers: {} } };
  definition.onEvent("htmx:configRequest", evt);
  assertEqual(evt.detail.headers["Content-Type"], "application/json", "json-enc Content-Type");
  const xhr = { mimetype: null, overrideMimeType: function (m) { this.mimetype = m; } };
  assertEqual(definition.encodeParameters(xhr, { a: 1 }), '{"a":1}', "json-enc payload");
  assertEqual(xhr.mimetype, "text/json", "json-enc mime type");
});

check("extension before htmx: window load event also registers", function () {
  const loaded = loadExtensionWithoutHtmx();
  const htmx = fakeHtmx();
  loaded.sandbox.htmx = htmx;
  (loaded.listeners.load || []).forEach(function (fn) { fn(); });
  assert(loaded.sandbox.__gbJsonEncRegistered, "load listener did not register the extension");
  assert(htmx.extensions["json-enc"], "json-enc not present after load event");
});

check("extension after htmx: registers immediately", function () {
  const htmx = fakeHtmx();
  const sandbox = {
    console: console,
    setTimeout: function () {},
    clearTimeout: function () {},
  };
  sandbox.window = sandbox;
  sandbox.htmx = htmx;
  sandbox.document = { addEventListener: function () {} };
  sandbox.addEventListener = function () {};
  sandbox.globalThis = sandbox;
  const context = vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(HTMX_EXTENSION, "utf8"), context, { filename: "htmx-json-enc.js" });
  assert(htmx.extensions["json-enc"], "json-enc not registered when htmx was already present");
});

check("minimal vendor copy mirrors the guarded extension", function () {
  const suite = fs.readFileSync(HTMX_EXTENSION, "utf8");
  const minimal = fs.readFileSync(MINIMAL_EXTENSION, "utf8");
  assertEqual(minimal, suite, "minimal/htmx-json-enc.js drifted from suite copy");
});

// ---------------------------------------------------------------------------
// 2) grid geometry with a missing header container
// ---------------------------------------------------------------------------

function fakeElement(tag) {
  return {
    tagName: String(tag || "div").toUpperCase(),
    nodeType: 1,
    className: "",
    style: { cssText: "" },
    dataset: {},
    textContent: "",
    children: [],
    parentNode: null,
    appendChild: function (child) {
      child.parentNode = this;
      this.children.push(child);
      return child;
    },
    setAttribute: function (name, value) { this[name] = value; },
    addEventListener: function () {},
    querySelectorAll: function () { return []; },
    getElementsByClassName: function () { return []; },
  };
}

function loadSheetGeometry() {
  const sandbox = {
    console: console,
    setTimeout: function () {},
    clearTimeout: function () {},
    sessionStorage: { getItem: function () { return null; }, setItem: function () {} },
    localStorage: { getItem: function () { return null; }, setItem: function () {} },
    navigator: { language: "en" },
  };
  sandbox.window = sandbox;
  sandbox.document = {
    createElement: fakeElement,
    addEventListener: function () {},
    getElementById: function () { return null; },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; },
    body: fakeElement("body"),
  };
  sandbox.addEventListener = function () {};
  sandbox.globalThis = sandbox;
  const context = vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(SHEET_CONSTANTS, "utf8"), context, { filename: "01_constants.js" });
  vm.runInContext(fs.readFileSync(SHEET_CACHE, "utf8"), context, { filename: "01b_cell_cache.js" });
  vm.runInContext(fs.readFileSync(SHEET_GEOMETRY, "utf8"), context, { filename: "02_grid_geometry.js" });
  return sandbox.window.SheetDefaults;
}

check("getOrCreateHeaderColNode with null bodyInner does not throw and returns a mounted node", function () {
  const D = loadSheetGeometry();
  const grid = D.createVirtualGrid();
  const body = fakeElement("div");
  grid.body = body;
  grid.bodyInner = null;
  assertEqual(grid.bodyInner, null, "precondition: bodyInner is null");

  const node = grid.getOrCreateHeaderColNode(0);
  assert(node && typeof node === "object", "expected a header node");
  assertEqual(node.className, "ss-row-header", "header node class");
  assert(node.parentNode, "header node was not appended anywhere");
  assert(node.parentNode.parentNode === body, "lazy header host not attached to the grid body");
  assertEqual(grid.headerColPool.length, 1, "header node not pooled");
  assert(grid.headerColPool[0] === node, "pooled node differs");
});

check("getOrCreateHeaderColNode with no container at all still returns a usable detached node", function () {
  const D = loadSheetGeometry();
  const grid = D.createVirtualGrid();
  grid.bodyInner = null;
  grid.body = null;
  grid.scrollArea = null;
  grid.root = null;

  const node = grid.getOrCreateHeaderColNode(0);
  assert(node, "expected a header node even when the grid is not mounted");
  assertEqual(node.className, "ss-row-header", "header node class");
  assert(node.parentNode === grid.headerColHost, "node should live in the lazy header host");
});

check("getOrCreateHeaderColNode still appends to bodyInner when it exists", function () {
  const D = loadSheetGeometry();
  const grid = D.createVirtualGrid();
  const inner = fakeElement("div");
  grid.bodyInner = inner;

  const node = grid.getOrCreateHeaderColNode(0);
  assert(node.parentNode === inner, "node should be a child of bodyInner");
  const reused = grid.getOrCreateHeaderColNode(0);
  assert(reused === node, "pooled node should be reused");
});

check("renderRowHeaders with null bodyInner renders headers without throwing", function () {
  const D = loadSheetGeometry();
  const grid = D.createVirtualGrid();
  const body = fakeElement("div");
  grid.body = body;
  grid.bodyInner = null;

  grid.renderRowHeaders({ start: 0, end: 3 });

  assertEqual(grid.headerColPool.length, 3, "expected three row headers");
  assertEqual(grid.headerColPool[0].textContent, 1, "row header text for row 0");
  assertEqual(grid.headerColPool[1].textContent, 2, "row header text for row 1");
  assertEqual(grid.headerColPool[2].textContent, 3, "row header text for row 2");
  assertEqual(grid.headerColPool[0].style.display, "block", "row header should be visible");
  assertEqual(grid.headerColPool[0].dataset.row, 0, "row header dataset row");
  assertEqual(grid.headerColPool[2].style.top, D.rTop(2) + "px", "row header offset");
});

check("renderRowHeaders before init keeps the pool consistent on re-render", function () {
  const D = loadSheetGeometry();
  const grid = D.createVirtualGrid();
  grid.body = fakeElement("div");
  grid.bodyInner = null;

  grid.renderRowHeaders({ start: 0, end: 2 });
  grid.headerColPool = [];
  grid.renderRowHeaders({ start: 2, end: 5 });

  assertEqual(grid.headerColPool.length, 3, "pool should be rebuilt after reset");
  assertEqual(grid.headerColPool[0].textContent, 3, "first rebuilt header text");
});

console.log("\n" + (failed === 0 ? "PASS" : "FAIL") + ": " + passed + " passed, " + failed + " failed");
if (failed > 0) process.exitCode = 1;
