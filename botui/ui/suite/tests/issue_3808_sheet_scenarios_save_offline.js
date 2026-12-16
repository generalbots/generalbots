#!/usr/bin/env node
"use strict";

/*
 * #3808 — Saving a scenario used to ask for the wrong information (a raw
 * "changing cells" string), silently drop invalid references, store numeric
 * zero/false as an empty string, claim success when browser storage failed,
 * and show "No scenarios saved yet" twice.
 *
 * This regression loads the shipped structured modules against an isolated DOM
 * and proves the save dialog now:
 *   - asks for a name and a description;
 *   - starts the cell set from the sheet selection and shows removable chips;
 *   - rejects invalid/duplicate references, empty names and duplicate names
 *     with a reason beside the field, without partial storage;
 *   - round-trips zero, blank, false, negative and decimal values;
 *   - reports a failed browser write and keeps every form value;
 *   - keeps a single empty state.
 *
 * Run: node botui/ui/suite/tests/issue_3808_sheet_scenarios_save_offline.js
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
  "botui/ui/suite/sheet/js/modules-sheet-advanced/38a_structured_commit.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/42_structured_scenarios.js",
];
const STORAGE_KEY = "gb-sheet-structured:current";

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

function interpolate(text, params) {
  let out = String(text == null ? "" : text);
  Object.keys(params || {}).forEach(function (key) {
    out = out.split("{" + key + "}").join(String(params[key]));
  });
  return out;
}

function memoryStorage() {
  const map = new Map();
  const storage = {
    failed: false,
    getItem(key) { return map.has(String(key)) ? map.get(String(key)) : null; },
    setItem(key, value) {
      if (storage.failed) throw new Error("QuotaExceededError");
      map.set(String(key), String(value));
    },
    removeItem(key) { map.delete(String(key)); },
    clear() { map.clear(); },
  };
  return storage;
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function makeEnvironment() {
  const document = createDocument();
  const localStorage = memoryStorage();
  let selection = { startRow: 0, startCol: 0, endRow: 0, endCol: 0 };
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
    localStorage,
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
    getSelection: () => selection,
  };
  sandbox.SheetUndo = null;
  sandbox.SheetVirtualGrid = { cells: new Map(), lastRenderedRange: null, requestRange: () => {} };
  vm.createContext(sandbox);
  for (const rel of MODULES) {
    vm.runInContext(read(rel), sandbox, { filename: path.basename(rel) });
  }
  return {
    sandbox,
    cells: sandbox.SheetVirtualGrid.cells,
    localStorage,
    document,
    setSelection(next) { selection = next; },
  };
}

function cell(env, ref, data) {
  const pos = env.sandbox.SheetStructured.parseRef(ref);
  env.cells.set(pos.row + "," + pos.col, data);
}

function button(dialog, text) {
  const found = dialog.querySelectorAll("button").filter((node) => node.textContent.trim() === text);
  assert(found.length > 0, "button not found: " + text);
  return found[0];
}

function dialogFor(document) {
  const dialogs = document.querySelectorAll(".ss-structured-dialog");
  const found = dialogs.filter((node) => {
    const heading = node.querySelector("h2");
    return heading && heading.textContent === "Scenarios";
  });
  assert(found.length > 0, "scenario dialog not found");
  return found[found.length - 1];
}

function openDialog(env) {
  env.sandbox.SheetStructuredScenarios.open();
  return dialogFor(env.document);
}

function inputs(dialog) {
  return dialog.querySelectorAll(".ss-structured-input");
}

function chips(dialog) {
  return dialog.querySelectorAll(".scenario-cell-chip");
}

function chipTexts(dialog) {
  return chips(dialog).map((node) => node.textContent);
}

function errorText(dialog, className) {
  const node = dialog.querySelector("." + className);
  assert(node, "error node missing: " + className);
  return node.hidden ? "" : node.textContent;
}

function stored(env) {
  const raw = env.localStorage.getItem(STORAGE_KEY);
  return raw ? JSON.parse(raw) : { scenarios: [] };
}

async function flush() {
  await new Promise((resolve) => setTimeout(resolve, 0));
}

async function asksNameDescriptionAndShowsChips() {
  const env = makeEnvironment();
  cell(env, "A1", { value: 0 });
  cell(env, "B1", { value: "20" });
  env.setSelection({ startRow: 0, startCol: 0, endRow: 0, endCol: 1 });

  const dialog = openDialog(env);
  const fields = inputs(dialog);
  assert(fields.length === 3, "expected name, description and add-cells inputs, got " + fields.length);
  const keys = dialog.querySelectorAll("[data-i18n]").map((node) => node.getAttribute("data-i18n"));
  assert(keys.indexOf("sheet-structured-scenario-name") !== -1, "name field missing");
  assert(keys.indexOf("sheet-structured-scenario-description") !== -1, "description field missing");
  assert(keys.indexOf("sheet-structured-scenario-add-cells") !== -1, "cell-set field missing");

  const texts = chipTexts(dialog);
  assert(texts.length === 2, "selection did not become two chips: " + texts.join(" | "));
  assert(texts[0].indexOf("A1 · 0") !== -1, "numeric zero chip lost its value: " + texts[0]);
  assert(texts[1].indexOf("B1 · 20") !== -1, "text chip lost its value: " + texts[1]);
  assert(dialog.querySelectorAll(".ss-structured-empty").length === 1,
    "expected exactly one empty state, got " + dialog.querySelectorAll(".ss-structured-empty").length);
}

async function emptySaveExplainsTheScenarioField() {
  const env = makeEnvironment();
  env.setSelection(null);
  const dialog = openDialog(env);
  button(dialog, "Save scenario").click();
  await flush();

  const nameError = errorText(dialog, "ss-structured-scenario-name-error");
  assert(nameError.indexOf("name") !== -1, "missing scenario-specific name error: " + nameError);
  assert(nameError.indexOf("numeric") === -1, "goal-seek error leaked into scenarios: " + nameError);
  const cellsError = errorText(dialog, "ss-structured-scenario-cells-error");
  assert(cellsError.indexOf("at least one cell") !== -1, "missing cell-set error: " + cellsError);
  assert(stored(env).scenarios.length === 0, "invalid save stored a scenario");
}

async function invalidReferencesAreRejectedWithoutPartialStorage() {
  const env = makeEnvironment();
  cell(env, "A1", { value: 0 });
  cell(env, "B1", { value: "20" });
  env.setSelection({ startRow: 0, startCol: 0, endRow: 0, endCol: 0 });
  const dialog = openDialog(env);
  const add = inputs(dialog)[2];
  add.value = "A1,invalid,B1";
  button(dialog, "Add").click();
  await flush();

  const cellsError = errorText(dialog, "ss-structured-scenario-cells-error");
  assert(cellsError.indexOf("invalid") !== -1, "invalid reference was not explained: " + cellsError);
  assert(cellsError.indexOf("not found") !== -1, "invalid reference reason missing: " + cellsError);
  assert(chips(dialog).length === 1, "invalid paste partially changed the cell set: " + chipTexts(dialog).join(" | "));
  assert(stored(env).scenarios.length === 0, "invalid paste stored a scenario");

  add.value = "B1";
  button(dialog, "Add").click();
  await flush();
  assert(chips(dialog).length === 2, "valid paste was not added: " + chipTexts(dialog).join(" | "));
  assert(errorText(dialog, "ss-structured-scenario-cells-error") === "", "error survived a valid add");

  add.value = "B1";
  button(dialog, "Add").click();
  await flush();
  assert(errorText(dialog, "ss-structured-scenario-cells-error").indexOf("already in the list") !== -1,
    "duplicate reference was not explained");
  assert(chips(dialog).length === 2, "duplicate reference changed the cell set");
  assert(chips(dialog).length === 2, "duplicate reference changed the cell set");

  const remove = chips(dialog)[1];
  remove.click();
  await flush();
  assert(chips(dialog).length === 1, "removing a chip did not update the cell set");
  assert(chipTexts(dialog)[0].indexOf("A1") !== -1, "removed the wrong chip: " + chipTexts(dialog)[0]);
}

async function duplicateNamesAreRejected() {
  const env = makeEnvironment();
  cell(env, "A1", { value: "55" });
  env.setSelection({ startRow: 0, startCol: 0, endRow: 0, endCol: 0 });
  let dialog = openDialog(env);
  inputs(dialog)[0].value = "Budget";
  inputs(dialog)[1].value = "Base case";
  button(dialog, "Save scenario").click();
  await flush();
  assert(stored(env).scenarios.length === 1, "first scenario was not stored");
  assert(stored(env).scenarios[0].description === "Base case", "description was not stored");
  assert(dialog.querySelectorAll(".ss-structured-empty").length === 0, "empty state survived a save");

  inputs(dialog)[0].value = "budget";
  button(dialog, "Save scenario").click();
  await flush();
  const nameError = errorText(dialog, "ss-structured-scenario-name-error");
  assert(nameError.indexOf("already exists") !== -1, "duplicate name was not explained: " + nameError);
  assert(stored(env).scenarios.length === 1, "duplicate name stored another scenario");
  assert(inputs(dialog)[0].value === "budget", "duplicate save cleared the name");
}

async function valuesRoundTrip() {
  const env = makeEnvironment();
  const S = env.sandbox.SheetStructured;
  const Scenarios = env.sandbox.SheetStructuredScenarios;
  cell(env, "A1", { value: 0 });
  cell(env, "B1", { value: "" });
  cell(env, "C1", { value: false });
  cell(env, "D1", { value: -1.5 });
  cell(env, "E1", { value: 2.25 });
  cell(env, "F1", { value: "20" });

  const captured = Scenarios.capture(["A1", "B1", "C1", "D1", "E1", "F1"]);
  const values = captured.map((item) => item.value);
  assert(values.join("|") === "0||false|-1.5|2.25|20", "capture lost values: " + values.join("|"));

  let thrown = null;
  try {
    Scenarios.capture(["A1", "invalid"]);
  } catch (error) {
    thrown = error;
  }
  assert(thrown && thrown.ref === "invalid", "capture silently accepted an invalid reference");

  cell(env, "A1", { value: 0 });
  cell(env, "B1", { value: "20" });
  env.setSelection({ startRow: 0, startCol: 0, endRow: 0, endCol: 1 });
  const dialog = openDialog(env);
  inputs(dialog)[0].value = "Zero budget";
  button(dialog, "Save scenario").click();
  await flush();
  const saved = stored(env).scenarios[0];
  assert(saved.values.length === 2, "not every cell was stored");
  assert(saved.values[0].value === "0", "zero was stored as an empty string: " + JSON.stringify(saved.values[0]));
  assert(saved.values[1].value === "20", "text value was not stored");
  assert(S.state().scenarios[0].values[1].value === "20", "reopened state lost the value");
}

async function storageFailureKeepsTheForm() {
  const env = makeEnvironment();
  cell(env, "A1", { value: 0 });
  env.setSelection({ startRow: 0, startCol: 0, endRow: 0, endCol: 0 });
  const dialog = openDialog(env);
  inputs(dialog)[0].value = "Retry me";
  inputs(dialog)[1].value = "Keep this description";
  env.localStorage.failed = true;

  button(dialog, "Save scenario").click();
  await flush();
  env.localStorage.failed = false;

  const status = dialog.querySelector(".ss-structured-status").textContent;
  assert(status.indexOf("Could not save") !== -1, "storage failure was reported as success: " + status);
  assert(status.indexOf("saved.") === -1, "storage failure still claimed the scenario was saved: " + status);
  assert(inputs(dialog)[0].value === "Retry me", "storage failure cleared the name");
  assert(inputs(dialog)[1].value === "Keep this description", "storage failure cleared the description");
  assert(chips(dialog).length === 1, "storage failure cleared the cell set");
  assert(stored(env).scenarios.length === 0, "storage failure persisted a scenario");

  button(dialog, "Save scenario").click();
  await flush();
  assert(stored(env).scenarios.length === 1, "retry after a storage failure did not save");
  assert(dialog.querySelector(".ss-structured-status").textContent.indexOf("Retry me saved") !== -1,
    "retry did not report success");
}

async function main() {
  await step("save asks for a name and description and starts from the selection", asksNameDescriptionAndShowsChips);
  await step("an empty save explains the scenario fields, not goal seek", emptySaveExplainsTheScenarioField);
  await step("invalid and duplicate references are rejected without partial storage", invalidReferencesAreRejectedWithoutPartialStorage);
  await step("duplicate scenario names are rejected and keep the form", duplicateNamesAreRejected);
  await step("zero, blank, false, negative and decimal values round-trip", valuesRoundTrip);
  await step("a failed browser write keeps every form value and reports the failure", storageFailureKeepsTheForm);

  console.log("");
  console.log("TOTAL: " + (passed + failed) + " | PASS: " + passed + " | FAIL: " + failed);
  if (failures.length) console.log("FAILURES: " + failures.join("; "));
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error("FATAL " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
