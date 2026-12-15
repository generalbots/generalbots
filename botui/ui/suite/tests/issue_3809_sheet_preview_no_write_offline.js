#!/usr/bin/env node
"use strict";

/*
 * #3809 — Goal Seek and Scenarios used to claim “Local only” while Apply wrote
 * workbook cells immediately and reported success even when the write adapter
 * refused the edit. This regression loads the shipped structured modules and
 * proves:
 *   - preview (solve / open / save scenario) performs zero cell mutations and
 *     zero save requests;
 *   - an explicit Apply commits through SheetAPI.updateCell exactly once and
 *     mutates the local grid only after the workbook acknowledges it;
 *   - a refused/offline save leaves every local cell unchanged and offers Retry;
 *   - without a workbook writer the dialog labels itself local-only and never
 *     reports the edit as saved.
 *
 * Run: node botui/ui/suite/tests/issue_3809_sheet_preview_no_write_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = [
  "botui/ui/suite/sheet/js/modules-sheet-advanced/37a_structured_geometry.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/38_structured_core.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/41a_structured_goalseek_solver.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/41_structured_goalseek.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/42_structured_scenarios.js",
];

let passed = 0;
let failed = 0;
const failures = [];

function record(label, success, detail) {
  if (success) {
    passed += 1;
    console.log("PASS " + label);
  } else {
    failed += 1;
    failures.push(label + (detail ? " — " + detail : ""));
    console.error("FAIL " + label + (detail ? " — " + detail : ""));
  }
}

async function step(label, fn) {
  try {
    await fn();
    record(label, true);
  } catch (error) {
    record(label, false, error && (error.message || String(error)));
  }
}

function memoryStorage() {
  const map = new Map();
  return {
    getItem(key) { return map.has(String(key)) ? map.get(String(key)) : null; },
    setItem(key, value) { map.set(String(key), String(value)); },
    removeItem(key) { map.delete(String(key)); },
    clear() { map.clear(); },
  };
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function flush() {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

function interpolate(text, params) {
  let out = String(text == null ? "" : text);
  Object.keys(params || {}).forEach(function (key) {
    out = out.split("{" + key + "}").join(String(params[key]));
  });
  return out;
}

function makeEnvironment(options) {
  const settings = options || {};
  const document = createDocument();
  const sandbox = {
    console,
    JSON,
    Date,
    Math,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    Promise,
    Map,
    Set,
    parseInt,
    parseFloat,
    isNaN,
    setTimeout,
    clearTimeout,
    document,
    localStorage: memoryStorage(),
    sessionStorage: memoryStorage(),
    gbT: (key, fallback, params) => interpolate(fallback == null ? key : fallback, params),
    sheetNotify: () => {},
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  const listeners = Object.create(null);
  sandbox.addEventListener = (type, handler) => {
    (listeners[type] || (listeners[type] = [])).push(handler);
  };
  sandbox.removeEventListener = (type, handler) => {
    listeners[type] = (listeners[type] || []).filter((item) => item !== handler);
  };
  sandbox.dispatchEvent = (event) => {
    if (!event.target) event.target = sandbox;
    (listeners[event.type] || []).slice().forEach((handler) => handler.call(sandbox, event));
    return true;
  };
  sandbox.SheetAdvanced = {
    getSelection: () => ({ startRow: 0, startCol: 0, endRow: 0, endCol: 0 }),
  };
  sandbox.SheetUndo = null;
  const cells = new Map();
  const grid = { cells, lastRenderedRange: null, requestRange: () => {} };
  sandbox.SheetVirtualGrid = grid;
  vm.createContext(sandbox);
  for (const rel of MODULES) {
    vm.runInContext(read(rel), sandbox, { filename: path.basename(rel) });
  }
  const counters = { mutations: 0, saves: 0, offline: false };
  const originalSet = cells.set.bind(cells);
  cells.set = (key, value) => {
    counters.mutations += 1;
    return originalSet(key, value);
  };
  sandbox.SheetAPI = undefined;
  if (settings.writer !== false) {
    sandbox.SheetAPI = {
      updateCell(ref) {
        counters.saves += 1;
        if (counters.offline) return Promise.resolve({ ok: false, success: false, queued: true });
        return Promise.resolve({ ok: true, success: true, seq: counters.saves, id: "sheet-1" });
      },
    };
  }
  return { sandbox, cells, counters, document, originalSet };
}

function cell(env, ref, data) {
  const pos = env.sandbox.SheetStructured.parseRef(ref);
  env.cells.set(pos.row + "," + pos.col, data);
}

function value(env, ref) {
  const pos = env.sandbox.SheetStructured.parseRef(ref);
  const data = env.cells.get(pos.row + "," + pos.col);
  return data && data.value != null ? String(data.value) : "";
}

function button(dialog, text) {
  const found = dialog.querySelectorAll("button").filter((node) => node.textContent.trim() === text);
  assert(found.length > 0, "button not found: " + text);
  return found[0];
}

function dialogFor(document, title) {
  const dialogs = document.querySelectorAll(".ss-structured-dialog");
  const found = dialogs.filter((node) => {
    const heading = node.querySelector("h2");
    return heading && heading.textContent === title;
  });
  assert(found.length > 0, "dialog not found: " + title);
  return found[found.length - 1];
}

async function goalSeekPreviewThenApply() {
  const env = makeEnvironment();
  const S = env.sandbox.SheetStructured;
  const Goal = env.sandbox.SheetStructuredGoalSeek;
  cell(env, "A1", { value: "3" });
  cell(env, "B1", { formula: "=A1*2" });
  env.counters.mutations = 0;
  env.counters.saves = 0;

  Goal.open();
  const dialog = dialogFor(env.document, "Goal Seek");
  const note = dialog.querySelector(".ss-structured-local-note").textContent;
  assert(note.indexOf("Preview stays") !== -1, "writer-backed dialog did not announce the workbook apply: " + note);
  const inputs = dialog.querySelectorAll(".ss-structured-input");
  assert(inputs.length >= 3, "goal seek inputs missing");
  inputs[0].value = "B1";
  inputs[1].value = "20";
  inputs[2].value = "A1";

  button(dialog, "Solve").click();
  await flush();

  assert(env.counters.saves === 0, "preview sent " + env.counters.saves + " save request(s)");
  assert(env.counters.mutations === 0, "preview mutated " + env.counters.mutations + " cell(s)");
  assert(value(env, "A1") === "3", "preview changed A1 to " + value(env, "A1"));
  assert(dialog.querySelector(".ss-structured-goalseek-result").textContent.indexOf("10") !== -1,
    "preview did not report the solution");

  button(dialog, "Apply").click();
  await flush();
  await flush();

  assert(env.counters.saves === 1, "expected one save request, got " + env.counters.saves);
  assert(env.counters.mutations === 1, "expected one cell mutation, got " + env.counters.mutations);
  assert(value(env, "A1") === "10", "apply wrote " + value(env, "A1") + " instead of 10");
  assert(dialog.querySelector(".ss-structured-status").textContent.indexOf("Wrote") !== -1,
    "apply did not report the acknowledged write");
}

async function scenarioPreviewThenApply() {
  const env = makeEnvironment();
  const Scenarios = env.sandbox.SheetStructuredScenarios;
  cell(env, "A1", { value: "55", bold: true });
  env.counters.mutations = 0;
  env.counters.saves = 0;

  Scenarios.open();
  const dialog = dialogFor(env.document, "Scenarios");
  const note = dialog.querySelector(".ss-structured-local-note").textContent;
  assert(note.indexOf("Preview stays") !== -1, "writer-backed dialog did not announce the workbook apply: " + note);
  const inputs = dialog.querySelectorAll(".ss-structured-input");
  inputs[0].value = "Base";
  inputs[1].value = "A1";
  button(dialog, "Save scenario").click();
  await flush();

  assert(env.counters.saves === 0, "scenario preview sent " + env.counters.saves + " save request(s)");
  assert(env.counters.mutations === 0, "scenario preview mutated " + env.counters.mutations + " cell(s)");
  const apply = button(dialog, "Apply");
  assert(apply && !apply.disabled, "scenario apply was not offered");

  env.originalSet("0,0", { value: "99", bold: true });
  env.counters.mutations = 0;
  env.counters.saves = 0;
  apply.click();
  await flush();
  await flush();

  assert(env.counters.saves === 1, "expected one save request, got " + env.counters.saves);
  assert(env.counters.mutations === 1, "expected one cell mutation, got " + env.counters.mutations);
  assert(value(env, "A1") === "55", "apply wrote " + value(env, "A1") + " instead of 55");
  assert(env.cells.get("0,0").bold === true, "apply dropped cell metadata");
  assert(dialog.querySelector(".ss-structured-status").textContent.indexOf("applied") !== -1,
    "apply did not report the acknowledged write");
}

async function rejectedWriteKeepsPreview() {
  const env = makeEnvironment();
  const Goal = env.sandbox.SheetStructuredGoalSeek;
  cell(env, "A1", { value: "3" });
  cell(env, "B1", { formula: "=A1*2" });
  env.counters.mutations = 0;
  env.counters.saves = 0;
  env.counters.offline = true;

  Goal.open();
  const dialog = dialogFor(env.document, "Goal Seek");
  const inputs = dialog.querySelectorAll(".ss-structured-input");
  inputs[0].value = "B1";
  inputs[1].value = "20";
  inputs[2].value = "A1";
  button(dialog, "Solve").click();
  await flush();
  button(dialog, "Apply").click();
  await flush();
  await flush();

  assert(env.counters.saves === 1, "expected the rejected attempt to be sent once, got " + env.counters.saves);
  assert(env.counters.mutations === 0, "refused save mutated " + env.counters.mutations + " cell(s)");
  assert(value(env, "A1") === "3", "refused save changed A1 to " + value(env, "A1"));
  const status = dialog.querySelector(".ss-structured-status").textContent;
  assert(status.indexOf("Not applied") !== -1, "refused save was reported as success: " + status);
  assert(!button(dialog, "Apply").disabled, "refused save did not keep Retry available");
}

async function scenarioRejectedSaveRollsBack() {
  const env = makeEnvironment();
  const Scenarios = env.sandbox.SheetStructuredScenarios;
  cell(env, "A1", { value: "55" });
  cell(env, "B1", { value: "60" });
  Scenarios.open();
  const dialog = dialogFor(env.document, "Scenarios");
  const inputs = dialog.querySelectorAll(".ss-structured-input");
  inputs[0].value = "Budget";
  inputs[2].value = "B1";
  button(dialog, "Add").click();
  await flush();
  button(dialog, "Save scenario").click();
  await flush();

  env.originalSet("0,0", { value: "99" });
  env.originalSet("0,1", { value: "88" });
  env.counters.mutations = 0;
  env.counters.saves = 0;
  env.counters.offline = true;
  const apply = button(dialog, "Apply");
  apply.click();
  await flush();
  await flush();

  assert(env.counters.saves === 2, "expected both saves to be attempted once, got " + env.counters.saves);
  assert(env.counters.mutations === 0, "refused batch mutated " + env.counters.mutations + " cell(s)");
  assert(value(env, "A1") === "99", "refused save rolled A1 back to " + value(env, "A1"));
  assert(value(env, "B1") === "88", "refused save rolled B1 back to " + value(env, "B1"));
  const status = dialog.querySelector(".ss-structured-status").textContent;
  assert(status.indexOf("Not applied") !== -1, "refused batch was reported as success: " + status);
  assert(status.indexOf("offline") !== -1, "refused batch did not explain the failure: " + status);
  assert(!button(dialog, "Apply").disabled, "refused batch did not keep Retry available");
}

async function goalSeekLocalOnlyNeverClaimsSaved() {
  const env = makeEnvironment({ writer: false });
  const Goal = env.sandbox.SheetStructuredGoalSeek;
  cell(env, "A1", { value: "3" });
  cell(env, "B1", { formula: "=A1*2" });
  env.counters.mutations = 0;
  env.counters.saves = 0;

  Goal.open();
  const dialog = dialogFor(env.document, "Goal Seek");
  const note = dialog.querySelector(".ss-structured-local-note").textContent;
  assert(note.indexOf("Local only") !== -1, "local-only dialog promised a workbook save: " + note);
  const inputs = dialog.querySelectorAll(".ss-structured-input");
  inputs[0].value = "B1";
  inputs[1].value = "20";
  inputs[2].value = "A1";
  button(dialog, "Solve").click();
  await flush();
  button(dialog, "Apply").click();
  await flush();
  await flush();

  assert(env.counters.saves === 0, "local-only apply attempted a save");
  assert(value(env, "A1") === "10", "local-only apply did not update the grid: " + value(env, "A1"));
  const status = dialog.querySelector(".ss-structured-status").textContent;
  assert(status.indexOf("browser only") !== -1, "local-only apply did not say it stayed local: " + status);
  assert(status.indexOf("workbook was not changed") !== -1, "local-only apply claimed a workbook save: " + status);
  assert(status.indexOf("Wrote") === -1, "local-only apply still claimed a write: " + status);
}

async function scenarioLocalOnlyNeverClaimsSaved() {
  const env = makeEnvironment({ writer: false });
  const Scenarios = env.sandbox.SheetStructuredScenarios;
  cell(env, "A1", { value: "55" });
  Scenarios.open();
  const dialog = dialogFor(env.document, "Scenarios");
  const note = dialog.querySelector(".ss-structured-local-note").textContent;
  assert(note.indexOf("Local only") !== -1, "local-only dialog promised a workbook save: " + note);
  const inputs = dialog.querySelectorAll(".ss-structured-input");
  inputs[0].value = "Base";
  button(dialog, "Save scenario").click();
  await flush();

  env.originalSet("0,0", { value: "99" });
  env.counters.mutations = 0;
  env.counters.saves = 0;
  button(dialog, "Apply").click();
  await flush();
  await flush();

  assert(env.counters.saves === 0, "local-only scenario attempted a save");
  assert(value(env, "A1") === "55", "local-only scenario did not update the grid: " + value(env, "A1"));
  const status = dialog.querySelector(".ss-structured-status").textContent;
  assert(status.indexOf("browser only") !== -1, "local-only scenario did not say it stayed local: " + status);
  assert(status.indexOf("workbook was not changed") !== -1, "local-only scenario claimed a workbook save: " + status);
}

async function main() {
  await step("goal seek preview has zero writes and apply commits once", goalSeekPreviewThenApply);
  await step("scenario preview has zero writes and apply commits once", scenarioPreviewThenApply);
  await step("a refused save leaves the preview intact and is not reported as success", rejectedWriteKeepsPreview);
  await step("a refused scenario batch leaves every local cell unchanged", scenarioRejectedSaveRollsBack);
  await step("goal seek without a writer stays local and never claims a save", goalSeekLocalOnlyNeverClaimsSaved);
  await step("scenarios without a writer stay local and never claim a save", scenarioLocalOnlyNeverClaimsSaved);

  console.log("");
  console.log("TOTAL: " + (passed + failed) + " | PASS: " + passed + " | FAIL: " + failed);
  if (failures.length) {
    console.log("FAILURES: " + failures.join("; "));
  }
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error("FATAL " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
