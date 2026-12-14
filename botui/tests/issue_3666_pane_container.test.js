"use strict";

/*
 * #3666 — pane modes must follow the pane's own width, not the viewport.
 *
 * The contract used viewport media queries, so a 550px app embedded in a
 * 1440px desktop resolved "wide" and the list+detail push never happened.
 * These checks drive the shipped 01_contract.js with a 550px pane inside a
 * 1440px viewport (compact), a 1200px pane (wide) and a 900px pane (medium),
 * and assert the CSS ships container queries for the same breakpoints.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("./lib/mini_dom.js");

const SOURCE = path.join(__dirname, "..", "ui", "suite", "js", "panes", "01_contract.js");
const CSS = path.join(__dirname, "..", "ui", "suite", "css", "gb-panes.css");

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
  if (condition) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
  }
}

const document = createDocument();
const listeners = {};
const observers = [];

class FakeResizeObserver {
  constructor(callback) {
    this.callback = callback;
    this.targets = [];
    observers.push(this);
  }
  observe(target) {
    if (this.targets.indexOf(target) === -1) this.targets.push(target);
  }
  unobserve(target) {
    this.targets = this.targets.filter((item) => item !== target);
  }
  disconnect() {
    this.targets = [];
  }
  trigger() {
    this.callback(this.targets.map((target) => ({ target: target })), this);
  }
}

function CustomEvent(type, params) {
  this.type = type;
  this.bubbles = !!(params && params.bubbles);
  this.detail = params ? params.detail : undefined;
}

const sandbox = {
  console,
  document,
  CustomEvent,
  ResizeObserver: FakeResizeObserver,
  String,
  Object,
  Array,
  Math,
  Date,
  JSON,
  RegExp,
  Number,
  parseFloat,
};
sandbox.window = sandbox;
sandbox.innerWidth = 1440;
sandbox.innerHeight = 900;
sandbox.addEventListener = (type, fn) => {
  (listeners[type] || (listeners[type] = [])).push(fn);
};
sandbox.removeEventListener = () => {};
sandbox.requestAnimationFrame = (fn) => {
  fn();
  return 1;
};
sandbox.getComputedStyle = () => ({ overflowY: "visible" });
/* The viewport never matches compact — only the pane width may. */
sandbox.matchMedia = () => ({
  matches: false,
  addEventListener() {},
  addListener() {},
});

function paneRoot(width) {
  const root = document.createElement("div");
  root.className = "gb-panes";
  root.setAttribute("data-gb-panes", "");
  root.setAttribute("data-gb-panes-primary", ".gb-pane-primary");
  root.setAttribute("data-gb-panes-detail", ".gb-pane-detail");
  root.setAttribute("data-gb-panes-rows", ".gb-pane-row");

  const primary = document.createElement("div");
  primary.className = "gb-pane-primary";
  primary._rect = { width, height: 600, top: 0, left: 0, bottom: 600, right: width };
  primary.getClientRects = () => (primary._rect.width ? [primary._rect] : []);

  const detail = document.createElement("div");
  detail.className = "gb-pane-detail";
  detail._rect = { width, height: 600, top: 0, left: 0, bottom: 600, right: width };

  root.appendChild(primary);
  root.appendChild(detail);
  root._rect = { width, height: 800, top: 0, left: 0, bottom: 800, right: width };
  document.body.appendChild(root);
  return { root, primary, detail };
}

const narrow = paneRoot(550);
const app = paneRoot(1200);

sandbox.readyState = "complete";
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, { filename: "01_contract.js" });

check(!!sandbox.GBPanes && typeof sandbox.GBPanes.mode === "function", "module exposes GBPanes.mode");
check(observers.length === 1, "the contract observes pane roots with one ResizeObserver");
check(observers[0].targets.indexOf(narrow.root) !== -1, "a 550px pane root is observed");

/* 550px pane inside a 1440px viewport: compact. */
check(sandbox.GBPanes.mode(narrow.root) === "compact",
  "a 550px pane inside a 1440px viewport resolves compact",
  "mode=" + sandbox.GBPanes.mode(narrow.root) + " innerWidth=" + sandbox.innerWidth);
check(narrow.root.classList.contains("gb-panes-compact"), "the narrow root carries gb-panes-compact");
check(!narrow.root.classList.contains("gb-panes-wide"), "the 1440px viewport does not mark the pane wide");
check(!narrow.root.classList.contains("gb-panes-medium"), "the narrow pane is not medium");

/* Compact interaction proves the model, not just the class. */
sandbox.GBPanes.open(narrow.root);
check(narrow.root.classList.contains("is-detail-open"),
  "a 550px pane in a 1440px viewport can push its detail pane");
check(narrow.detail.classList.contains("open"), "the pushed detail keeps the app-facing open class");

/* 1200px pane: wide, and the pushed detail is released. */
app.root._rect.width = 1200;
sandbox.GBPanes.initAll();
observers[0].trigger();
check(sandbox.GBPanes.mode(app.root) === "wide",
  "a 1200px pane resolves wide",
  "mode=" + sandbox.GBPanes.mode(app.root));
check(app.root.classList.contains("gb-panes-wide"), "the wide root carries gb-panes-wide");
check(!app.root.classList.contains("gb-panes-compact"), "the wide root is not compact");

/* A growing pane must leave compact: no stranded detail pane. */
narrow.root._rect.width = 1200;
observers[0].trigger();
check(sandbox.GBPanes.mode(narrow.root) === "wide", "resizing 550px to 1200px flips to wide");
check(!narrow.root.classList.contains("is-detail-open"), "leaving compact closes the detail pane");
check(!narrow.detail.classList.contains("open"), "leaving compact clears the detail open class");

/* Medium is measured from the pane too. */
narrow.root._rect.width = 900;
observers[0].trigger();
check(sandbox.GBPanes.mode(narrow.root) === "medium", "a 900px pane resolves medium");
check(narrow.root.classList.contains("gb-panes-medium"), "the medium root carries gb-panes-medium");
check(!narrow.root.classList.contains("gb-panes-compact"), "the medium root is not compact");

/* The breakpoints are inclusive at the CSS boundaries. */
const boundaries = [[767, "compact"], [768, "medium"], [1024, "medium"], [1025, "wide"]];
for (const [width, expected] of boundaries) {
  narrow.root._rect.width = width;
  check(sandbox.GBPanes.mode(narrow.root) === expected,
    "a " + width + "px pane resolves " + expected,
    "mode=" + sandbox.GBPanes.mode(narrow.root));
}

/* Invert the viewport: a narrow 400px window with a 1200px pane stays wide. */
sandbox.innerWidth = 400;
sandbox.matchMedia = () => ({
  matches: true,
  addEventListener() {},
  addListener() {},
});
narrow.root._rect.width = 1200;
observers[0].trigger();
check(sandbox.GBPanes.mode(narrow.root) === "wide",
  "a 400px viewport does not force a 1200px pane compact",
  "mode=" + sandbox.GBPanes.mode(narrow.root));

/* A pane back under the breakpoint returns to compact. */
narrow.root._rect.width = 550;
observers[0].trigger();
check(sandbox.GBPanes.mode(narrow.root) === "compact", "shrinking back to 550px returns compact");

/* The CSS declares the contract as container queries. */
const css = fs.readFileSync(CSS, "utf8");
check(/\.gb-panes\s*\{[^}]*container-type:\s*inline-size/s.test(css),
  "the pane root is a size query container");
check(css.indexOf("container-name: gb-panes") !== -1, "the container is named gb-panes");
check(/@container\s+gb-panes\s+\(max-width:\s*767px\)/.test(css),
  "compact is a @container breakpoint");
check(/@container\s+gb-panes\s+\(min-width:\s*768px\)\s+and\s+\(max-width:\s*1024px\)/.test(css),
  "medium is a @container breakpoint");
check(css.indexOf("@media (min-width: 768px) and (max-width: 1024px)") === -1,
  "the viewport medium media query is gone");
check(/\.gb-panes\.gb-panes-compact\s*\{/.test(css),
  "the ResizeObserver mode class drives the compact root layout");
check(/\.gb-panes\.gb-panes-medium:not/.test(css),
  "the ResizeObserver mode class drives the medium root layout");

/* The opt-in apps keep their roots on the contract. */
const optIns = [
  ["xrm", "ui/suite/xrm/xrm.html"],
  ["tasks", "ui/suite/tasks/tasks.html"],
  ["drive", "ui/suite/drive/drive.html"],
  ["billing", "ui/suite/billing/billing.html"],
];
for (const [name, relative] of optIns) {
  const html = fs.readFileSync(path.join(__dirname, "..", relative), "utf8");
  check(/class="[^"]*\bgb-panes\b/.test(html) && html.indexOf("data-gb-panes") !== -1,
    "the " + name + " app still opts into the pane contract");
}

console.log("issue_3666_pane_container: " + passed + " passed, " + failed + " failed");
if (failed) process.exitCode = 1;
