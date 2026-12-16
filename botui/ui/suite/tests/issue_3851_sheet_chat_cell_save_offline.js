#!/usr/bin/env node
"use strict";

/*
 * #3851 — Chat automation counted a cell edit as a completed step as soon as
 * the formula bar replayed Enter, before SheetAPI.updateCell had been
 * acknowledged. This offline regression loads the real constants, SheetAPI,
 * formula-bar boot module and UI orchestrator in a tiny DOM/VM and proves:
 *   1. an immediate 409 is awaited, reports failure, restores the previous
 *      value and never announces a completed step;
 *   2. a delayed 409 is not reported as success while the write is pending;
 *   3. a transport rejection/offline queue is reported as queued, not saved;
 *   4. a 200 acknowledgement is the only success, writes once and notifies the
 *      grid exactly once;
 *   5. a failed cell step stops the steps that follow it;
 *   6. the formula bar keyboard path shares the same awaitable commit.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3851_sheet_chat_cell_save_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = [
  "botui/ui/suite/sheet/js/constants/01_constants.js",
  "botui/ui/suite/sheet/js/constants/05_sheet_api.js",
  "botui/ui/suite/sheet/js/constants/06_boot.js",
  "botui/ui/suite/js/ui-orchestrator/02_steps_a.js",
  "botui/ui/suite/js/ui-orchestrator/02_steps_b.js",
  "botui/ui/suite/js/ui-orchestrator/99_execute.js",
];

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail ? " — " + detail : ""));
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

async function settle(rounds) {
  for (let i = 0; i < (rounds || 60); i += 1) await Promise.resolve();
}

function response(ok, status, payload) {
  return {
    ok: ok,
    status: status,
    json: function () { return Promise.resolve(payload); },
    text: function () { return Promise.resolve(typeof payload === "string" ? payload : JSON.stringify(payload)); },
  };
}

function makeEnvironment(options) {
  options = options || {};
  const document = createDocument();
  const body = document.createElement("div");
  body.id = "window-body-sheet-1";
  body.dataset.windowId = "sheet-1";
  document.body.appendChild(body);

  const formula = document.createElement("input");
  formula.id = "formulaInput";
  formula.value = "12";
  body.appendChild(formula);

  const cellEl = document.createElement("div");
  cellEl.dataset.row = "1";
  cellEl.dataset.col = "1";
  cellEl.dataset.ref = "B2";
  cellEl.textContent = "12";
  body.appendChild(cellEl);

  const cellUpdated = [];
  const announcements = [];
  const notifications = [];
  const rangeRequests = [];
  const grid = {
    cells: new Map([["1,1", { value: "12" }]]),
    selectedRow: 1,
    selectedCol: 1,
    totalRows: 100,
    totalCols: 26,
    bodyInner: body,
    lastRenderedRange: null,
    requestRange: function () { rangeRequests.push(1); },
    onCellValueChanged: function (row, col, value) { cellUpdated.push([row, col, value]); },
    announce: function (message) { announcements.push(message); },
    formatSelectedCell: function () { return Promise.resolve(true); },
  };
  const book = {
    id: "wb1",
    name: "Budget",
    worksheets: [{ name: "Sheet1", data: { "1,1": { value: "12" } } }],
  };
  const instance = {
    windowId: "sheet-1",
    body: body,
    sheetId: "wb1",
    loadedSheet: book,
    worksheetIndex: 0,
    grid: grid,
  };

  const fetchCalls = [];
  let mode = options.mode || "reject";
  let deferred = null;
  const reports = [];
  const steps = [];

  function fetchMock(url, init) {
    let parsed = null;
    try { parsed = init && init.body ? JSON.parse(init.body) : null; } catch (_) { parsed = null; }
    fetchCalls.push({ url: String(url), body: parsed });
    if (mode === "ok") return Promise.resolve(response(true, 200, { success: true, seq: 8 }));
    if (mode === "reject") return Promise.resolve(response(false, 409, { error: "QA edit rejected" }));
    if (mode === "offline") return Promise.reject(new Error("network down"));
    if (mode === "deferred") {
      return new Promise(function (resolve, reject) {
        deferred = { resolve: resolve, reject: reject };
      });
    }
    return Promise.reject(new Error("unknown mode"));
  }

  const N = {
    s: { ACTIVE: null, focusRing: { style: {} } },
    reportStep: function (text, status) { reports.push({ text: String(text), status: status || "info" }); },
    ensureOverlay: function () {},
    resetStepCard: function () {},
    EXECUTORS: {},
    openApp: function () { return Promise.resolve(true); },
    waitFor: function () { return Promise.resolve(null); },
    normalize: function (value) { return String(value || ""); },
    STEP_TIMEOUT_MS: 1000,
    getElementRect: function () { return { left: 0, top: 0, width: 10, height: 10 }; },
    moveCursorTo: function (_rect, done) { done(); },
    highlightFlash: function () {},
    pulseClick: function () {},
    findClickable: function () { return null; },
    findField: function () { return null; },
    visibleText: function (el) { return el && el.textContent ? el.textContent : ""; },
    fieldScope: function () { return document; },
    waitMs: function () { return Promise.resolve(); },
    TYPE_DELAY_MS: 0,
  };

  const sandbox = {
    console: console,
    JSON: JSON,
    Date: Date,
    Math: Math,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    Boolean: Boolean,
    Error: Error,
    RegExp: RegExp,
    Promise: Promise,
    Map: Map,
    Set: Set,
    parseInt: parseInt,
    parseFloat: parseFloat,
    isFinite: isFinite,
    document: document,
    fetch: fetchMock,
    sessionStorage: {
      getItem: function () { return null; },
      setItem: function () {},
      removeItem: function () {},
    },
    gbT: function (_key, fallback) { return fallback; },
    sheetNotify: function (message, isError) { notifications.push({ message: message, error: !!isError }); },
    SheetVersion: {
      cursor: function () { return 7; },
      hasCursor: function () { return true; },
      observe: function () {},
      markApplied: function () {},
    },
    CSS: { supports: function () { return false; } },
    Event: function Event(type, init) { this.type = type; Object.assign(this, init || {}); this.preventDefault = function () {}; },
    MouseEvent: function MouseEvent(type, init) { this.type = type; Object.assign(this, init || {}); this.preventDefault = function () {}; },
    KeyboardEvent: function KeyboardEvent(type, init) { this.type = type; Object.assign(this, init || {}); this.preventDefault = function () {}; },
    CustomEvent: function CustomEvent(type, init) { this.type = type; Object.assign(this, init || {}); this.preventDefault = function () {}; },
    setTimeout: function (fn) { Promise.resolve().then(fn); return 0; },
    clearTimeout: function () {},
    dispatchEvent: function () { return true; },
    addEventListener: function () {},
    APPS_REGISTRY: [],
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.document.__gb_mod_ui_orchestrator = N;
  vm.createContext(sandbox);
  MODULES.forEach(function (rel) {
    vm.runInContext(read(rel), sandbox, { filename: rel });
  });

  sandbox.__SHEET_INSTANCES__ = { "sheet-1": instance };
  sandbox.__SHEET_ACTIVE_WINDOW_ID__ = "sheet-1";
  sandbox.SheetVirtualGrid = grid;
  // 06_boot auto-boots at load and attaches the real formula-bar handler to the
  // mounted input; do not call initToolbar again or the keyboard path writes
  // twice in this fixture.

  function setMode(next, payload) {
    mode = next;
    if (next === "deferred") return;
    deferred = null;
  }

  function resolveDeferred(ok, status, payload) {
    if (deferred) deferred.resolve(response(ok, status, payload));
  }

  function rejectDeferred(error) {
    if (deferred) deferred.reject(error);
  }

  return {
    document: document,
    sandbox: sandbox,
    grid: grid,
    instance: instance,
    formula: formula,
    fetchCalls: fetchCalls,
    reports: reports,
    steps: steps,
    cellUpdated: cellUpdated,
    announcements: announcements,
    notifications: notifications,
    rangeRequests: rangeRequests,
    setMode: setMode,
    resolveDeferred: resolveDeferred,
    rejectDeferred: rejectDeferred,
  };
}

function reportTexts(env) {
  return env.reports.map(function (report) { return report.text; }).join("\n");
}

function doneReports(env, needle) {
  return env.reports.filter(function (report) {
    return report.status === "done" && (!needle || report.text.indexOf(needle) !== -1);
  });
}

function plan(value, extra) {
  const steps = [{ op: "cell", cell: "B2", value: value }];
  if (extra) steps.push(extra);
  return { app: "sheet", steps: steps };
}

async function runPlan(env, value, extra) {
  return env.sandbox.GBUiOrchestrator.executePlan(plan(value, extra));
}

async function main() {
  /* 1. Immediate 409: await it, restore the bar, never report a done step. */
  {
    const env = makeEnvironment({ mode: "reject" });
    const result = await runPlan(env, "99");
    await settle();
    check(result === false, "an immediate 409 returns false", String(result));
    check(env.formula.value === "12", "an immediate 409 restores the previous bar value", env.formula.value);
    check(env.fetchCalls.length === 1, "an immediate 409 posts one cell write", JSON.stringify(env.fetchCalls));
    check(env.cellUpdated.length === 0, "an immediate 409 never notifies a committed value", JSON.stringify(env.cellUpdated));
    check(doneReports(env, "B2").length === 0, "an immediate 409 reports no done cell step", reportTexts(env));
    check(doneReports(env, "Automation complete").length === 0, "an immediate 409 never reports automation complete", reportTexts(env));
    check(reportTexts(env).indexOf("Could not update B2") !== -1,
      "an immediate 409 reports the failure honestly", reportTexts(env));
    check(reportTexts(env).indexOf("QA edit rejected") === -1,
      "an immediate 409 does not leak raw server text", reportTexts(env));
    check(env.announcements.some(function (message) { return message.indexOf("previous value was kept") !== -1; }),
      "an immediate 409 announces the kept value", JSON.stringify(env.announcements));
  }

  /* 2. Delayed 409: while pending there is no success; afterwards failure. */
  {
    const env = makeEnvironment({ mode: "deferred" });
    const running = runPlan(env, "99");
    await settle(20);
    check(env.formula.value === "99", "a pending write leaves the proposed value visible", env.formula.value);
    check(doneReports(env, "B2").length === 0, "a pending write reports no done cell step", reportTexts(env));
    check(doneReports(env, "Automation complete").length === 0, "a pending write never reports automation complete", reportTexts(env));
    check(reportTexts(env).indexOf("Updating cell 'B2'") !== -1,
      "a pending write announces progress", reportTexts(env));
    check(env.sandbox.SheetDefaults.pendingWrites.has("wb1"),
      "the pending write is tracked against the workbook");
    env.resolveDeferred(false, 409, { error: "QA edit rejected" });
    const result = await running;
    await settle();
    check(result === false, "a delayed 409 returns false after it resolves", String(result));
    check(env.formula.value === "12", "a delayed 409 restores the previous bar value", env.formula.value);
    check(env.cellUpdated.length === 0, "a delayed 409 never notifies a committed value", JSON.stringify(env.cellUpdated));
    check(env.sandbox.SheetDefaults.pendingWrites.has("wb1") === false,
      "the settled write is removed from the pending set");
  }

  /* 3. Offline/transport rejection: queued is distinct and is not success. */
  {
    const env = makeEnvironment({ mode: "offline" });
    const result = await runPlan(env, "99");
    await settle();
    check(result === false, "an offline write returns false", String(result));
    check(env.formula.value === "12", "an offline write restores the previous bar value", env.formula.value);
    check(reportTexts(env).indexOf("queued") !== -1,
      "an offline write is reported as queued, not saved", reportTexts(env));
    check(doneReports(env, "B2").length === 0, "an offline write reports no done cell step", reportTexts(env));
  }

  /* 4. 200 acknowledgement: one write, one grid notification, automation done. */
  {
    const env = makeEnvironment({ mode: "ok" });
    const result = await runPlan(env, "99");
    await settle();
    check(result === true, "an acknowledged write returns true", String(result));
    check(env.formula.value === "99", "an acknowledged write keeps the proposed value", env.formula.value);
    check(env.fetchCalls.length === 1, "an acknowledged write posts exactly one cell write", JSON.stringify(env.fetchCalls));
    check(env.cellUpdated.length === 1 && env.cellUpdated[0].join(",") === "1,1,99",
      "an acknowledged write notifies the grid exactly once", JSON.stringify(env.cellUpdated));
    check(doneReports(env, "Cell 'B2' = 99").length === 1,
      "an acknowledged write reports the cell step as done once", reportTexts(env));
    check(doneReports(env, "Automation complete: 1/1 steps").length === 1,
      "an acknowledged write reports automation complete", reportTexts(env));
  }

  /* 5. A failed first step stops the dependent step. */
  {
    const env = makeEnvironment({ mode: "reject" });
    const result = await runPlan(env, "99", { op: "cell", cell: "B3", value: "7" });
    await settle();
    check(result === false, "a failed first step returns false", String(result));
    check(env.fetchCalls.length === 1, "the dependent cell write does not run", JSON.stringify(env.fetchCalls));
    check(reportTexts(env).indexOf("B3") === -1, "no later step is reported", reportTexts(env));
  }

  /* 6. The formula-bar keyboard path uses the same awaitable commit. */
  {
    const env = makeEnvironment({ mode: "reject" });
    check(typeof env.sandbox.SheetDefaults.commitCell === "function",
      "the awaitable editor commit is exposed");
    env.formula.value = "99";
    env.formula.dispatchEvent({ type: "keydown", key: "Enter", preventDefault: function () {} });
    await settle();
    check(env.formula.value === "12", "a keyboard rejection restores the previous bar value", env.formula.value);
    check(env.fetchCalls.length === 1, "a keyboard rejection posts one cell write", JSON.stringify(env.fetchCalls));
    check(env.cellUpdated.length === 0, "a keyboard rejection never notifies a committed value", JSON.stringify(env.cellUpdated));

    env.setMode("ok");
    env.formula.value = "99";
    env.formula.dispatchEvent({ type: "keydown", key: "Enter", preventDefault: function () {} });
    await settle();
    check(env.formula.value === "99", "a keyboard acknowledgement keeps the value", env.formula.value);
    check(env.fetchCalls.length === 2, "a keyboard acknowledgement writes again only for the new attempt", JSON.stringify(env.fetchCalls));
    check(env.cellUpdated.length === 1 && env.cellUpdated[0].join(",") === "1,1,99",
      "a keyboard acknowledgement notifies the grid once", JSON.stringify(env.cellUpdated));
  }

  /* 7. A retry after a rejection commits once on acknowledgement. */
  {
    const env = makeEnvironment({ mode: "reject" });
    const commit = env.sandbox.SheetDefaults.commitCell;
    const first = await commit("B2", "99", { grid: env.grid, formulaInput: env.formula });
    await settle();
    check(first.status === "rejected", "the first attempt is rejected", first.status);
    check(env.formula.value === "12", "the rejected attempt restores the bar", env.formula.value);
    env.setMode("ok");
    env.formula.value = "99";
    const second = await commit("B2", "99", { grid: env.grid, formulaInput: env.formula });
    await settle();
    check(second.status === "committed", "a retry after a rejection is committed", second.status);
    check(env.fetchCalls.length === 2, "the retry writes one additional time", JSON.stringify(env.fetchCalls));
    check(env.cellUpdated.length === 1, "the retry commits exactly once", JSON.stringify(env.cellUpdated));
  }

  console.log("");
  console.log(passed + " passed, " + failed + " failed");
  process.exitCode = failed ? 1 : 0;
}

main().catch(function (error) {
  console.error("FAIL test crashed — " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
