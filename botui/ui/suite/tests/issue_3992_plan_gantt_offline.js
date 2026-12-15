#!/usr/bin/env node
"use strict";

/*
 * #3992 — Plan: Gantt cleared the task view and threw while drawing the first
 * calendar day. `el()` passed `getDate()` (a number) straight to appendChild,
 * and renderGantt emptied #plan-content before the new timeline was ready.
 *
 * This loads the shipped state helper, Gantt renderer and selection module
 * against the narrow mini_dom with a *strict* appendChild (numbers throw, like
 * Chrome) and asserts:
 *   1. the helper turns text/number children (including 0) into text nodes and
 *      keeps real Nodes;
 *   2. a populated plan draws day headers across a month boundary, one row per
 *      task, readable row dates and keyboard/ARIA bar labels — no throw;
 *   3. a mid-render failure keeps the last working view, announces the failure
 *      in a status region and retries cleanly;
 *   4. an empty plan still draws its empty state;
 *   5. the new copy exists in all ten catalogs and the timeline CSS keeps its
 *      own horizontal scroll, 44 px rows and a visible focus ring.
 *
 * Run: node botui/ui/suite/tests/issue_3992_plan_gantt_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument, MiniNode } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

let passed = 0;
let failed = 0;
const failures = [];

function check(label, fn) {
  try {
    fn();
    passed += 1;
  } catch (error) {
    failed += 1;
    failures.push(label + " — " + (error && (error.message || String(error))));
  }
}

/* ── mini_dom with the browser's Node-only appendChild contract ─────────── */
const realAppendChild = MiniNode.prototype.appendChild;
MiniNode.prototype.appendChild = function (child) {
  if (!child || typeof child !== "object" || typeof child.nodeType !== "number") {
    throw new TypeError("Failed to execute 'appendChild' on 'Node': parameter 1 is not of type 'Node'.");
  }
  return realAppendChild.call(this, child);
};

function createSandbox() {
  const doc = createDocument();
  const sandbox = {
    console: { log() {}, error() {}, warn() {}, debug() {} },
    JSON, Date, Math, Object, Array, String, Number, Boolean, Error, RegExp,
    parseInt, parseFloat, isNaN, setTimeout, clearTimeout,
    document: doc,
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    sessionStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    addEventListener() {},
    removeEventListener() {},
    dispatchEvent() { return true; },
    // Locale-agnostic deterministic formatting for the offline assertions.
    gbFormatDate(value, opts) {
      const date = value instanceof Date ? value : new Date(value);
      const narrow = ["S", "M", "T", "W", "T", "F", "S"];
      if (opts && opts.weekday === "narrow") return narrow[date.getDay()];
      if (opts && opts.weekday === "long") {
        return date.toDateString() + " " + optionsDate(date, opts);
      }
      return optionsDate(date, opts || {});
    },
  };
  function optionsDate(date, opts) {
    const day = String(date.getDate());
    const month = String(date.getMonth() + 1);
    if (opts.day === "2-digit") return day.padStart(2, "0") + "/" + month;
    return day + "/" + month;
  }
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.gbT = function (key, fallback, params) {
    return String(fallback).replace(/\{(\w+)\}/g, function (match, name) {
      return params && params[name] != null ? String(params[name]) : match;
    });
  };
  vm.createContext(sandbox);
  ["botui/ui/suite/plan/modules/01_state_helpers.js",
    "botui/ui/suite/plan/modules/02_render.js",
    "botui/ui/suite/plan/modules/05_selection_move.js"].forEach(function (file) {
    vm.runInContext(read(file), sandbox, { filename: path.basename(file) });
  });
  const root = doc.createElement("div");
  root.setAttribute("id", "plan-content");
  root.setAttribute("class", "plan-content");
  doc.body.appendChild(root);
  return { doc, sandbox, app: sandbox.__gbPlan, root };
}

function at(year, month, day) {
  return new Date(year, month - 1, day, 12, 0, 0, 0).getTime();
}

/* ── 1. Shared element helper: numbers are text, Nodes are preserved ────── */
check("el() renders 0 as a text node", function () {
  const { app, doc } = createSandbox();
  const zero = app.el("span", null, 0);
  assert.strictEqual(zero.textContent, "0", "0 must render");
  assert.strictEqual(zero.firstChild.nodeType, 3, "0 must be a text node");
  const number = app.el("span", null, 21);
  assert.strictEqual(number.textContent, "21");
  const existing = doc.createElement("em");
  const holder = app.el("span", null, [existing, "tail", 7]);
  assert.strictEqual(holder.firstChild, existing, "a real Node is appended untouched");
  assert.strictEqual(holder.textContent, "tail7");
  assert.ok(!/appendChild\(typeof c === "string"/.test(read("botui/ui/suite/plan/modules/01_state_helpers.js")),
    "the old string-only branch is gone");
  // The harness itself reproduces the reported browser contract.
  assert.throws(function () { doc.createElement("span").appendChild(21); }, TypeError,
    "strict appendChild rejects the old numeric child");
});

/* ── 2. Populated Gantt draws headers, rows, dates and labels ───────────── */
check("populated Gantt renders without throwing", function () {
  const { app, root } = createSandbox();
  app.Store.data.tasks = [
    { id: "t1", title: "Launch", status: "inprogress", priority: "high", start: at(2026, 1, 29), end: at(2026, 2, 3), progress: 40, assignee: "Ana" },
    { id: "t2", title: "Review", status: "todo", priority: "medium", start: at(2026, 2, 2), end: at(2026, 2, 5), progress: 0, assignee: "Bruno" },
  ];
  app.renderGantt();
  assert.ok(root.querySelector(".plan-gantt-scroll"), "the timeline scroll region exists");
  assert.strictEqual(root.querySelectorAll(".plan-gantt-row").length, 2, "one row per task");
  const numbers = root.querySelectorAll(".plan-gantt-day-num").map((node) => node.textContent);
  assert.ok(numbers.length >= 8, "day headers were built");
  assert.ok(numbers.every((text) => /^\d+$/.test(text)), "every day number is text");
  const boundary = numbers.join(",").indexOf("29,30,31,1");
  assert.ok(boundary >= 0, "day numbers cross the month boundary in order: " + numbers.slice(0, 8).join(","));
  root.querySelectorAll(".plan-gantt-day-num").forEach((node) => {
    assert.strictEqual(node.firstChild.nodeType, 3, "calendar numbers are text nodes");
  });
});

check("rows keep dates readable without colour", function () {
  const { app, root } = createSandbox();
  app.Store.data.tasks = [
    { id: "t1", title: "Launch", status: "inprogress", priority: "high", start: at(2026, 1, 29), end: at(2026, 2, 3), progress: 40, assignee: "Ana" },
  ];
  app.renderGantt();
  const dates = root.querySelector(".plan-gantt-label-dates");
  assert.ok(dates && dates.textContent.indexOf("/") >= 0, "the row label prints start and end dates");
  const bar = root.querySelector(".plan-gantt-bar");
  assert.strictEqual(bar.getAttribute("data-id"), "t1");
  assert.strictEqual(bar.getAttribute("role"), "button");
  assert.strictEqual(bar.getAttribute("tabindex"), "0");
  assert.ok(/Launch/.test(bar.getAttribute("aria-label")), "the bar names its task");
  assert.ok(/40%/.test(root.querySelector(".plan-gantt-label-meta").textContent), "progress stays in the row");
  assert.ok(root.querySelector(".plan-gantt-scroll").getAttribute("aria-label"), "the scroll region is labelled");
});

/* ── 3. A failed rebuild keeps the last working view and retries ────────── */
check("failed render keeps the previous view and offers retry", function () {
  const ctx = createSandbox();
  const { app, doc, root } = ctx;
  app.Store.data.tasks = [
    { id: "n1", title: "Design", status: "todo", priority: "medium", start: app.addDays(app.today(), -1), end: app.addDays(app.today(), 2), progress: 10 },
    { id: "n2", title: "Build", status: "inprogress", priority: "high", start: app.today(), end: app.addDays(app.today(), 4), progress: 55 },
  ];
  app.renderGantt();
  const previous = root.querySelector(".plan-gantt-scroll");
  const text = root.textContent;
  assert.ok(previous, "a working timeline exists first");

  let armed = true;
  const realText = doc.createTextNode;
  doc.createTextNode = function (value) {
    if (armed) {
      armed = false;
      throw new Error("synthetic mid-render failure");
    }
    return realText.call(doc, value);
  };
  try {
    app.renderGantt();
  } finally {
    doc.createTextNode = realText;
  }
  assert.strictEqual(root.querySelector(".plan-gantt-scroll"), previous, "the old timeline node survived");
  assert.strictEqual(root.textContent, text, "the working view was not cleared");
  const status = doc.getElementById("plan-gantt-status");
  assert.ok(status, "the failure is reported");
  assert.strictEqual(status.getAttribute("role"), "status");
  assert.strictEqual(status.getAttribute("aria-live"), "polite");
  const retry = status.querySelector("button");
  assert.ok(retry && retry.textContent.length > 0, "a retry command is present");

  retry.click();
  assert.strictEqual(doc.getElementById("plan-gantt-status"), null, "a successful retry clears the status");
  assert.strictEqual(root.querySelectorAll(".plan-gantt-row").length, 2, "the retry rebuilds every row");
  assert.notStrictEqual(root.querySelector(".plan-gantt-scroll"), previous, "the retry swapped in a fresh view");
});

/* ── 4. Empty plan still draws its empty state ──────────────────────────── */
check("empty plan renders its empty state", function () {
  const { app, doc, root } = createSandbox();
  app.Store.data.tasks = [];
  app.renderGantt();
  assert.ok(root.querySelector(".plan-empty"), "the empty state is shown");
  assert.strictEqual(doc.getElementById("plan-gantt-status"), null, "no failure banner for a legitimate empty plan");
});

/* ── 5. Selection survives a rebuild (data-id linkage) ──────────────────── */
check("selection can be repainted after a Gantt rebuild", function () {
  const { app, sandbox, root } = createSandbox();
  app.Store.data.tasks = [
    { id: "s1", title: "One", status: "todo", priority: "low", start: app.today(), end: app.addDays(app.today(), 2) },
    { id: "s2", title: "Two", status: "todo", priority: "low", start: app.addDays(app.today(), 1), end: app.addDays(app.today(), 3) },
  ];
  app.renderGantt();
  sandbox.PlanMove.select("s2");
  assert.ok(root.querySelector('.plan-gantt-bar[data-id="s2"]').classList.contains("is-selected"), "the clicked task is marked");
  app.renderGantt();
  assert.ok(root.querySelector('.plan-gantt-bar[data-id="s2"]'), "the rebuilt timeline keeps the task id");
  sandbox.PlanMove.select("s2");
  assert.ok(root.querySelector('.plan-gantt-bar[data-id="s2"]').classList.contains("is-selected"), "the same selection repaints");
});

/* ── 6. Offscreen build and shared copy in every catalog ────────────────── */
check("renderGantt builds offscreen before replacing the panel", function () {
  const source = read("botui/ui/suite/plan/modules/02_render.js");
  const start = source.indexOf("function renderGantt()");
  const end = source.indexOf("function renderList()");
  const fn = source.slice(start, end);
  assert.ok(start >= 0 && end > start, "renderGantt is present");
  assert.ok(fn.indexOf("try") >= 0 && fn.indexOf("replaceContent(root, view)") >= 0,
    "the swap happens only after a successful build");
  assert.ok(fn.indexOf('root.innerHTML = ""') < 0, "renderGantt no longer clears the panel first");
  const build = source.slice(source.indexOf("function buildGantt()"), start);
  assert.ok(build.indexOf("root.appendChild") < 0, "the build never touches the mounted panel");
  assert.ok(fn.indexOf("showGanttFailure(root)") >= 0, "a failure keeps the previous view");
});

check("new Gantt copy exists in all ten catalogs", function () {
  const keys = ["plan-gantt-timeline", "plan-gantt-render-failed", "plan-gantt-retry", "plan-gantt-bar-label"];
  LOCALES.forEach(function (locale) {
    const catalog = read("botlib/locales/" + locale + "/suite-apps-extra.ftl");
    keys.forEach(function (key) {
      assert.ok(new RegExp("^" + key + " = .+", "m").test(catalog), locale + " is missing " + key);
    });
  });
  const render = read("botui/ui/suite/plan/modules/02_render.js");
  assert.ok(render.indexOf('"plan-gantt-render-failed"') >= 0 && render.indexOf('"plan-gantt-retry"') >= 0 &&
    render.indexOf('"plan-gantt-timeline"') >= 0 && render.indexOf('"plan-gantt-bar-label"') >= 0,
    "the renderer uses the catalog keys");
});

check("timeline scroll, 44 px rows and focus ring are styled", function () {
  const css = read("botui/ui/suite/plan/plan.css");
  const scroll = css.slice(css.indexOf(".plan-gantt-scroll {"), css.indexOf(".plan-gantt-scroll {") + 220);
  assert.ok(/overscroll-behavior-x:\s*contain/.test(scroll), "horizontal scroll stays in the timeline");
  assert.ok(/max-width:\s*100%/.test(scroll), "the timeline cannot widen the page");
  const row = css.slice(css.indexOf(".plan-gantt-row {"), css.indexOf(".plan-gantt-row {") + 220);
  assert.ok(/min-height:\s*44px/.test(row), "rows are 44 px touch targets");
  assert.ok(css.indexOf(".plan-gantt-bar:focus-visible") >= 0, "bars show a focus ring");
  assert.ok(css.indexOf(".plan-gantt-status") >= 0, "the recovery status is styled");
});

MiniNode.prototype.appendChild = realAppendChild;

if (failed) {
  console.error("issue_3992_plan_gantt_offline: " + passed + " passed, " + failed + " failed");
  failures.forEach((line) => console.error("FAIL " + line));
  process.exit(1);
}
console.log("issue_3992_plan_gantt_offline: " + passed + " checks passed");
