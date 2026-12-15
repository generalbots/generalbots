#!/usr/bin/env node
"use strict";

/*
 * #3797 (P0) — Goal Seek kept the title-block solution in module state and read
 * the destination from the live input at Apply time. After Solve, switching
 * "By changing cell" sent the old result to the new cell, and an invalid Solve
 * left Apply enabled.
 *
 * This regression loads the shipped structured core and Goal Seek module and
 * proves:
 *   1. editing the destination after Solve blocks Apply, announces the re-solve
 *      state and writes nothing, even when the disabled button is clicked;
 *   2. a fresh Solve of the new destination enables Apply and writes the new
 *      result to the reviewed cell only;
 *   3. an invalid Solve clears the old result and disables Apply;
 *   4. changing the target formula or worksheet invalidates the preview.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3797_sheet_goalseek_stale_offline.js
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
  "botui/ui/suite/sheet/js/modules-sheet-advanced/41a_structured_goalseek_solver.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/41_structured_goalseek.js",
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

function makeEnvironment() {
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
    gbT: (key, fallback) => fallback,
    sheetNotify: () => {},
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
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
  const writes = [];
  const counters = { mutations: 0 };
  const originalSet = cells.set.bind(cells);
  cells.set = (key, value) => {
    counters.mutations += 1;
    return originalSet(key, value);
  };
  sandbox.SheetAPI = {
    updateCell(ref, value) {
      writes.push({ ref: String(ref), value: String(value) });
      return Promise.resolve({ ok: true, success: true, seq: writes.length, id: "sheet-1" });
    },
  };
  return { sandbox, cells, grid, writes, counters, document, originalSet };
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

function type(input, text) {
  input.value = text;
  input.dispatchEvent({ type: "input", target: input, preventDefault() {}, stopPropagation() {} });
}

function status(dialog) {
  return dialog.querySelector(".ss-structured-status").textContent;
}

function previewText(dialog) {
  return dialog.querySelector(".ss-structured-goalseek-result").textContent;
}

function openGoalSeek(env, target, goal, changing) {
  env.sandbox.SheetStructuredGoalSeek.open();
  const dialog = dialogFor(env.document, "Goal Seek");
  const inputs = dialog.querySelectorAll(".ss-structured-input");
  assert(inputs.length >= 3, "goal seek inputs missing");
  inputs[0].value = target;
  inputs[1].value = goal;
  inputs[2].value = changing;
  return { dialog, inputs };
}

async function destinationEditAfterSolveIsBlocked() {
  const env = makeEnvironment();
  cell(env, "A1", { value: "3" });
  cell(env, "B1", { formula: "=A1*2", value: "6" });
  cell(env, "C1", { value: "0" });
  cell(env, "D1", { formula: "=C1/2", value: "0" });
  env.counters.mutations = 0;

  const { dialog, inputs } = openGoalSeek(env, "B1", "20", "A1");
  const apply = button(dialog, "Apply");
  button(dialog, "Solve").click();
  await flush();

  assert(!apply.disabled, "a converged solve must offer Apply");
  assert(previewText(dialog).indexOf("10") !== -1, "preview did not show the B1 solution: " + previewText(dialog));
  assert(env.writes.length === 0, "Solve performed " + env.writes.length + " write(s)");

  // Step 3 of the reproduction: change the last field ("By changing cell")
  // after Solve. The old B1 solution must not move to C1.
  type(inputs[2], "C1");
  assert(apply.disabled, "editing By changing cell left Apply enabled");
  assert(status(dialog).indexOf("Solve again") !== -1,
    "the status region did not announce the re-solve state: " + status(dialog));
  assert(previewText(dialog).indexOf("Solve again") !== -1,
    "the preview did not show the re-solve state: " + previewText(dialog));
  assert(previewText(dialog).indexOf("10") === -1,
    "the old solution is still visible after editing By changing cell: " + previewText(dialog));

  // A stale result must never be submitted, even if the guard is bypassed.
  apply.click();
  await flush();
  await flush();
  assert(env.writes.length === 0, "a stale Apply wrote " + JSON.stringify(env.writes));
  assert(env.counters.mutations === 0, "a stale Apply mutated " + env.counters.mutations + " cell(s)");
  assert(value(env, "A1") === "3" && value(env, "C1") === "0",
    "a stale Apply changed the grid: A1=" + value(env, "A1") + " C1=" + value(env, "C1"));

  // Re-solve with the edited destination (D1 = C1/2, goal 6 → C1 = 12).
  inputs[0].value = "D1";
  inputs[1].value = "6";
  button(dialog, "Solve").click();
  await flush();
  assert(!apply.disabled, "a fresh solve of the edited destination did not enable Apply");
  assert(previewText(dialog).indexOf("12") !== -1, "the new solution is not shown: " + previewText(dialog));

  button(dialog, "Apply").click();
  await flush();
  await flush();
  assert(env.writes.length === 1, "expected exactly one reviewed write, got " + env.writes.length);
  assert(env.writes[0].ref === "C1" && env.writes[0].value === "12",
    "Apply used the wrong destination/value: " + JSON.stringify(env.writes[0]));
  assert(value(env, "A1") === "3", "Apply changed the source cell A1 to " + value(env, "A1"));
  assert(value(env, "B1") === "6", "Apply changed the unrelated B1 to " + value(env, "B1"));
  assert(value(env, "C1") === "12", "Apply did not write C1=12 (got " + value(env, "C1") + ")");
  assert(status(dialog).indexOf("Wrote") !== -1, "Apply did not report the acknowledged write");

  // Editing "Set cell" after Solve must invalidate just like the other field.
  const again = dialog.querySelectorAll(".ss-structured-input");
  again[0].value = "B1";
  again[1].value = "20";
  again[2].value = "A1";
  button(dialog, "Solve").click();
  await flush();
  const writesBefore = env.writes.length;
  type(again[0], "D1");
  assert(apply.disabled, "editing Set cell left Apply enabled");
  apply.click();
  await flush();
  await flush();
  assert(env.writes.length === writesBefore, "a stale Set-cell Apply wrote " + JSON.stringify(env.writes));
}

async function invalidSolveClearsTheOldResult() {
  const env = makeEnvironment();
  cell(env, "A1", { value: "3" });
  cell(env, "B1", { formula: "=A1*2", value: "6" });

  const { dialog } = openGoalSeek(env, "B1", "20", "A1");
  button(dialog, "Solve").click();
  await flush();
  const apply = button(dialog, "Apply");
  assert(!apply.disabled, "the first solve did not offer Apply");

  // Step 5 of the reproduction: clear the numeric goal and Solve again.
  const inputs = dialog.querySelectorAll(".ss-structured-input");
  inputs[1].value = "";
  button(dialog, "Solve").click();
  await flush();

  assert(apply.disabled, "an invalid Solve left Apply enabled");
  assert(previewText(dialog).indexOf("10") === -1,
    "an invalid Solve kept the old solution visible: " + previewText(dialog));
  assert(status(dialog).indexOf("Enter numeric values") !== -1,
    "an invalid Solve did not explain the error: " + status(dialog));

  apply.click();
  await flush();
  await flush();
  assert(env.writes.length === 0, "an invalid Solve still wrote " + JSON.stringify(env.writes));
  assert(value(env, "A1") === "3", "an invalid Solve changed A1 to " + value(env, "A1"));
}

async function revisionChangeInvalidatesThePreview() {
  const env = makeEnvironment();
  cell(env, "A1", { value: "3" });
  cell(env, "B1", { formula: "=A1*2", value: "6" });

  const run = openGoalSeek(env, "B1", "20", "A1");
  button(run.dialog, "Solve").click();
  await flush();
  const apply = button(run.dialog, "Apply");
  assert(!apply.disabled, "the solve did not offer Apply");

  // The sheet kept changing after Solve: the target formula is now different.
  cell(env, "B1", { formula: "=A1*4", value: "12" });
  apply.click();
  await flush();
  await flush();

  assert(env.writes.length === 0, "a revision-changed Apply wrote " + JSON.stringify(env.writes));
  assert(apply.disabled, "Apply stayed enabled after the target formula changed");
  assert(status(run.dialog).indexOf("Solve again") !== -1,
    "a revision change was not announced: " + status(run.dialog));

  // Switching worksheet must invalidate too, even if the input text is intact.
  button(run.dialog, "Solve").click();
  await flush();
  assert(!apply.disabled, "re-solving after a revision change did not enable Apply");
  env.sandbox.sessionStorage.setItem("sheet_active_index", "1");
  apply.click();
  await flush();
  await flush();
  assert(env.writes.length === 0, "an Apply after switching worksheets wrote " + JSON.stringify(env.writes));
  assert(apply.disabled, "Apply stayed enabled after switching worksheets");
}

async function main() {
  await step("editing the destination after Solve blocks Apply and writes nothing", destinationEditAfterSolveIsBlocked);
  await step("an invalid Solve clears the old result and disables Apply", invalidSolveClearsTheOldResult);
  await step("a changed target formula or worksheet invalidates the preview", revisionChangeInvalidatesThePreview);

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
