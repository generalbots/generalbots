/*
 * Shared harness for the #4853 offline regression modules. Kept under the
 * 450-line repository file limit so each test module stays focused.
 */
"use strict";

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.join(__dirname, "..");
const REPO = path.join(SUITE, "..", "..", "..");
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function read(pathname) { return fs.readFileSync(pathname, "utf8"); }
function moduleSource(name) { return read(path.join(SUITE, "slides", "modules", name)); }
function FakeNode(tag) {
  this.tagName = String(tag || "div").toUpperCase();
  this.children = [];
  this.attributes = {};
  this.className = "";
  this.textContent = "";
  this.listeners = {};
}
FakeNode.prototype.setAttribute = function (key, value) { this.attributes[key] = String(value); };
FakeNode.prototype.getAttribute = function (key) {
  return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null;
};
FakeNode.prototype.appendChild = function (child) { child.parentNode = this; this.children.push(child); return child; };
FakeNode.prototype.addEventListener = function (type, handler) {
  this.listeners[type] = this.listeners[type] || [];
  this.listeners[type].push(handler);
};

function makeSandbox() {
  const doc = {
    readyState: "loading",
    addEventListener: function () {},
    createElement: function (tag) { return new FakeNode(tag); },
    getElementById: function () { return null; },
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; }
  };
  const store = {};
  const sandbox = {
    console: console, JSON: JSON, Object: Object, Array: Array, String: String,
    Number: Number, Math: Math, Date: Date, RegExp: RegExp, Promise: Promise, Error: Error,
    Uint8Array: Uint8Array, TextEncoder: TextEncoder, TextDecoder: TextDecoder,
    WebAssembly: WebAssembly, isFinite: isFinite, isNaN: isNaN, parseInt: parseInt,
    encodeURIComponent: encodeURIComponent, decodeURIComponent: decodeURIComponent,
    document: doc,
    localStorage: {
      getItem: function (key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },
      setItem: function (key, value) { store[key] = String(value); }
    },
    __SLIDES_PRESENTATION_ID: "deck-4853",
    gbT: function (key, fallback) { return fallback == null ? key : String(fallback); }
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.__store = store;
  return vm.createContext(sandbox);
}

function createHarness() {
  const context = makeSandbox();
  const rules = require(path.join(SUITE, "slides", "slides-analytics-rules.js"));
  const clientApi = require(path.join(SUITE, "slides", "slides-analytics-client.js"));
  context.GBSlidesAnalyticsRules = rules;
  context.GBSlidesAnalyticsClient = clientApi;
  vm.runInContext(moduleSource("66_analytics_state.js"), context, { filename: "66_analytics_state.js" });
  vm.runInContext(moduleSource("67_analytics_compute.js"), context, { filename: "67_analytics_compute.js" });
  const A = context.GBSlidesAnalytics;
  const baseConsole = function () {};
  const baseReport = function () {};
  A.panels = { console: baseConsole, report: baseReport };
  vm.runInContext(moduleSource("74_analytics_init.js"), context, { filename: "74_analytics_init.js" });
  return { context: context, rules: rules, clientApi: clientApi, A: A,
    baseConsole: baseConsole, baseReport: baseReport };
}

function aggregate(status, opens, sessions, entries, slides) {
  return { status: status, opens: opens, sessions: sessions, slideEntries: entries,
    slides: slides || [] };
}
function fixtureAggregate() {
  return aggregate("ready", 2, 2, 1, [
    { slide_id: "slide-2", order: 1, entries: 1, sessions: 1 },
    { slide_id: "slide-1", order: 0, entries: 0, sessions: 0 }
  ]);
}
const fixtureRows = [
  { id: "1", actor_id: "anonymous-guest", action: "view", payload: { via: "shared-link" },
    created_at: "2026-12-27T10:00:00Z" },
  { id: "2", actor_id: "anonymous-guest", action: "view", payload: { via: "shared-link" },
    created_at: "2026-12-27T11:00:00Z" },
  { id: "3", actor_id: "alice@example.com", action: "view", payload: { via: "shared-link" },
    created_at: "2026-12-27T12:00:00Z" },
  { id: "4", actor_id: "anonymous-guest", action: "share", payload: { via: "shared-link" },
    created_at: "2026-12-27T12:00:00Z" },
  { id: "5", actor_id: "anonymous-guest", action: "view", payload: { via: "demo" },
    created_at: "2026-12-27T12:00:00Z" },
  { id: "6", actor_id: "anonymous-guest", action: "view", payload: null,
    created_at: "2026-12-27T12:00:00Z" },
  { id: "7", actor_id: "anonymous-guest", action: "view", payload: { via: "shared-link" },
    created_at: "not-a-date" }
];

module.exports = {
  SUITE: SUITE, REPO: REPO, check: check, failures: failures,
  passedCount: function () { return passed; },
  read: read, moduleSource: moduleSource, FakeNode: FakeNode, makeSandbox: makeSandbox,
  createHarness: createHarness, aggregate: aggregate,
  fixtureAggregate: fixtureAggregate, fixtureRows: fixtureRows
};
