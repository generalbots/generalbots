"use strict";

// #3743 — the sort header used to be a 16x16 inert div. This offline UI test
// replaces the grid header after a sheet load and proves the handle is still a
// real named button that opens .ss-sort-menu with mouse and keyboard, offers
// the selection-only choice with a warning, and has a 44px touch target.
// No server, browser, database or cargo.

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("./lib/mini_dom.js");

const MODULES = path.join(__dirname, "..", "ui", "suite", "sheet", "js", "modules-sheet-advanced");
const CSS_REL = path.join(__dirname, "..", "ui", "suite", "sheet", "css", "04_context_menus.css");

let passed = 0;
let failed = 0;

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + label);
    return;
  }
  failed += 1;
  console.error("FAIL " + label + (detail ? " — " + detail : ""));
}

function loadModules() {
  const document = createDocument();
  const timers = [];
  const sandbox = {
    document: document,
    navigator: { language: "en" },
    localStorage: { getItem: function () { return null; }, setItem: function () {} },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {} },
    console: console,
    setTimeout: function (fn) { timers.push(fn); },
    clearTimeout: function () {},
    CustomEvent: function (type, init) {
      this.type = type;
      this.detail = init && init.detail;
      this.bubbles = !!(init && init.bubbles);
    },
    Promise: Promise,
    Map: Map,
    Set: Set,
    Number: Number,
    String: String,
    Object: Object,
    Array: Array,
    JSON: JSON,
    Math: Math,
    isNaN: isNaN,
    isFinite: isFinite,
    parseInt: parseInt,
    parseFloat: parseFloat,
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.addEventListener = function () {};
  sandbox.dispatchEvent = function () {};
  const ctx = vm.createContext(sandbox);
  ["00_registry.js", "01_core_a.js", "01_core_b.js", "11a_sort_range.js", "11_sort.js"].forEach(function (file) {
    vm.runInContext(fs.readFileSync(path.join(MODULES, file), "utf8"), ctx, { filename: file });
  });
  return { sandbox: sandbox, document: document, timers: timers };
}

function runTimers(timers) {
  for (let round = 0; round < 8; round += 1) {
    const batch = timers.splice(0);
    if (!batch.length) return;
    batch.forEach(function (fn) { fn(); });
  }
}

function invoiceCells() {
  return new Map(Object.entries({
    "0,0": { value: "Invoice" },
    "0,1": { value: "Amount" },
    "0,2": { value: "VAT" },
    "1,0": { value: "A" },
    "1,1": { value: 200 },
    "1,2": { value: 40, formula: "=B2*0.2" },
    "2,0": { value: "B" },
    "2,1": { value: 100 },
    "2,2": { value: 20, formula: "=B3*0.2" },
    "3,0": { value: "C" },
    "3,1": { value: 300 },
    "3,2": { value: 60, formula: "=B4*0.2" },
    "8,5": { value: "KEEP" },
  }));
}

function installGrid(env) {
  const document = env.document;
  const host = document.createElement("div");
  document.body.appendChild(host);
  const headerRow = document.createElement("div");
  const bodyInner = document.createElement("div");
  host.appendChild(headerRow);
  host.appendChild(bodyInner);
  const g = {
    cells: invoiceCells(),
    totalRows: 100,
    totalCols: 26,
    headerRow: headerRow,
    bodyInner: bodyInner,
    visibleColRange: function () { return { start: 0, end: 3 }; },
    requestRange: function () {},
    selectCell: function () {},
    lastRenderedRange: null,
  };
  env.sandbox.window.__LOADED_SHEET = {
    id: "invoice-sheet",
    worksheets: [{
      name: "Invoices",
      tables: [{ id: "Invoices", name: "Invoices", start_row: 0, start_col: 0, end_row: 3, end_col: 2, has_header_row: true }],
      autofilter: "A1:C4",
    }],
  };
  env.sandbox.window.SheetVirtualGrid = g;
  env.sandbox.window.SheetCore.setGrid(g);
  return { host: host, grid: g };
}

function keydown(key) {
  const event = {
    type: "keydown",
    key: key,
    target: null,
    defaultPrevented: false,
    preventDefault: function () { this.defaultPrevented = true; },
    stopPropagation: function () { this._stopped = true; },
  };
  return event;
}

const env = loadModules();
const mounted = installGrid(env);
runTimers(env.timers);

let head = env.document.querySelector('.ss-sort-head[data-col="1"]');
check(!!head, "the loaded grid renders a sort handle");
check(head && head.getAttribute("role") === "button", "the sort handle exposes role=button");
check(head && head.getAttribute("tabindex") === "0", "the sort handle is keyboard reachable (tabindex=0)");
check(head && !!head.getAttribute("aria-label"), "the sort handle has an accessible name",
  head && head.getAttribute("aria-label"));
check(head && head.getAttribute("aria-label") === "Sort column B",
  "the accessible name names the sorted column", head && head.getAttribute("aria-label"));

const css = fs.readFileSync(CSS_REL, "utf8");
check(/\.ss-sort-head\s*\{[^}]*width:44px/.test(css), "the sort handle is 44px wide");
check(css.indexOf("@media (pointer:coarse)") >= 0 &&
  css.indexOf("min-inline-size:44px") >= 0 &&
  css.indexOf("min-block-size:44px") >= 0,
  "coarse pointers get the full 44x44 touch target");
check(css.indexOf(".ss-sort-head:focus-visible") >= 0 &&
  css.indexOf("box-shadow:var(--id-focus)") >= 0,
  "keyboard focus stays visible on the sort handle");

head.click();
let menu = env.document.querySelector(".ss-sort-menu");
check(!!menu, "a real click opens .ss-sort-menu");
check(menu && menu.getAttribute("role") === "menu", "the menu exposes role=menu");
check(menu && menu.textContent.indexOf("Sort range: A2:C4") >= 0,
  "the menu shows the resolved range as text", menu && menu.textContent);
check(menu && env.document.activeElement === menu.querySelector("button"),
  "opening the menu moves focus to the first item");
env.sandbox.window.SheetSort.closeMenu();

head = env.document.querySelector(".ss-sort-head");
const enter = keydown("Enter");
enter.target = head;
head.dispatchEvent(enter);
check(!!env.document.querySelector(".ss-sort-menu") && enter.defaultPrevented,
  "Enter on the sort handle opens the menu");
env.sandbox.window.SheetSort.closeMenu();

head = env.document.querySelector(".ss-sort-head");
const space = keydown(" ");
space.target = head;
head.dispatchEvent(space);
check(!!env.document.querySelector(".ss-sort-menu") && space.defaultPrevented,
  "Space on the sort handle opens the menu");
env.sandbox.window.SheetSort.closeMenu();

// A sheet load replaces the header row. The document-level delegation must
// still open the menu on the freshly rendered handle.
mounted.host.remove();
const loaded = installGrid(env);
env.sandbox.window.SheetCore.setGrid(loaded.grid);
env.sandbox.window.SheetSort.refreshHandles();
const reloadedHead = env.document.querySelector(".ss-sort-head");
check(!!reloadedHead && reloadedHead !== head, "a sheet load renders a new sort handle");
reloadedHead.click();
menu = env.document.querySelector(".ss-sort-menu");
check(!!menu, "the sort handle still opens the menu after a sheet load");
env.sandbox.window.SheetSort.closeMenu();

// B2:B4 resolves to A2:C4: the menu must offer the selection-only sort with a
// warning instead of silently moving the whole record.
env.sandbox.window.SheetAdvanced.setRange(1, 1, 3, 1);
const partialHead = env.document.querySelector('.ss-sort-head[data-col="1"]');
partialHead.click();
menu = env.document.querySelector(".ss-sort-menu");
check(menu && menu.textContent.indexOf("Sort range: A2:C4") >= 0,
  "partial selection shows the expanded record range", menu && menu.textContent);
check(menu && !!menu.querySelector(".ss-sort-partial"),
  "partial selection offers a selection-only sort choice");
check(menu && menu.textContent.indexOf("Only the selected rows will move") >= 0,
  "partial selection warns that only the selected rows move");
env.sandbox.window.SheetSort.closeMenu();

console.log("\nSheet sort UI: " + passed + " passed, " + failed + " failed");
process.exit(failed ? 1 : 0);
