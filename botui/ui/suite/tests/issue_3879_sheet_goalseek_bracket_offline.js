#!/usr/bin/env node
"use strict";

/*
 * #3879 (P1) — Goal Seek bracketed by expanding one unit per step from the
 * starting value for at most 50 steps, so 2×A1 = 102 and 2000 from A1 = 0 were
 * refused while 100 happened to land exactly on the last step. The endpoints
 * that reached the target returned before being recorded, so even a successful
 * solve never showed its own solution in the iteration table.
 *
 * This regression loads the shipped local formula evaluator plus the Goal Seek
 * solver/dialog and proves:
 *   1. targets at and beyond the old boundary (100, 102, 2000) converge;
 *   2. a negative target and a nonzero seed converge to the same root;
 *   3. the iteration trace ends with the winning candidate and residual 0;
 *   4. an unsolvable constant formula still reports non-convergence with its
 *      probe trace, and the dialog keeps Apply disabled;
 *   5. Solve performs no cell mutation and no workbook write.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3879_sheet_goalseek_bracket_offline.js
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
  "botui/ui/suite/sheet/js/modules-sheet-advanced/26_audit_eval.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/26a_audit_engine.js",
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

function makeEnvironment(seed) {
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
  sandbox.SheetVirtualGrid = { cells, lastRenderedRange: null, requestRange: () => {} };
  vm.createContext(sandbox);
  for (const rel of MODULES) {
    vm.runInContext(read(rel), sandbox, { filename: path.basename(rel) });
  }
  const pos = sandbox.SheetStructured.parseRef("A1");
  cells.set(pos.row + "," + pos.col, { value: String(seed) });
  const goalPos = sandbox.SheetStructured.parseRef("B1");
  cells.set(goalPos.row + "," + goalPos.col, { formula: "=A1*2", value: String(seed * 2) });
  const constantPos = sandbox.SheetStructured.parseRef("C1");
  cells.set(constantPos.row + "," + constantPos.col, { formula: "=5", value: "5" });

  const counters = { mutations: 0, writes: 0 };
  const originalSet = cells.set.bind(cells);
  cells.set = (key, value) => {
    counters.mutations += 1;
    return originalSet(key, value);
  };
  sandbox.SheetAPI = {
    updateCell(ref, value) {
      counters.writes += 1;
      return Promise.resolve({ ok: true, success: true, seq: counters.writes, id: "sheet-1" });
    },
  };
  return { sandbox, cells, counters, document, Goal: sandbox.SheetStructuredGoalSeek, S: sandbox.SheetStructured };
}

function closeTo(actual, expected, tolerance) {
  return Number.isFinite(actual) && Math.abs(actual - expected) <= tolerance;
}

function assertTrace(result, expectedRoot, label) {
  const trace = result.iterations;
  assert(Array.isArray(trace) && trace.length >= 2, label + ": iteration trace is too short");
  trace.forEach((item, at) => {
    assert(item.index === at, label + ": iteration index " + item.index + " at position " + at);
    assert(Number.isFinite(item.value), label + ": non-finite value at iteration " + at);
    assert(Number.isFinite(item.residual), label + ": non-finite residual at iteration " + at);
  });
  const last = trace[trace.length - 1];
  assert(closeTo(last.value, expectedRoot, 1e-6), label + ": last iteration value " + last.value + " != " + expectedRoot);
  assert(closeTo(last.residual, 0, 1e-6), label + ": last iteration residual " + last.residual);
  assert(trace.some((item) => closeTo(item.value, expectedRoot, 1e-6) && closeTo(item.residual, 0, 1e-6)),
    label + ": the winning candidate is absent from the trace");
}

function solveCase(seed, goal, expectedRoot) {
  const env = makeEnvironment(seed);
  env.counters.mutations = 0;
  env.counters.writes = 0;
  const result = env.Goal.solve("B1", String(goal), "A1");
  assert(result.converged === true, "target " + goal + " from " + seed + " did not converge: " + result.reason);
  assert(result.reason === "ok", "target " + goal + " from " + seed + " reason: " + result.reason);
  assert(result.engine === "local", "expected the local evaluator, got " + result.engine);
  assert(closeTo(result.value, expectedRoot, 1e-6),
    "target " + goal + " from " + seed + " solved to " + result.value + ", expected " + expectedRoot);
  assert(closeTo(result.residual, 0, 1e-6), "target " + goal + " residual " + result.residual);
  assertTrace(result, expectedRoot, "target " + goal + " from " + seed);
  assert(env.counters.mutations === 0, "Solve mutated " + env.counters.mutations + " cell(s)");
  assert(env.counters.writes === 0, "Solve wrote " + env.counters.writes + " workbook cell(s)");
}

async function boundaryTargetsConverge() {
  solveCase(0, 100, 50);
  solveCase(0, 102, 51);
  solveCase(0, 2000, 1000);
}

async function signsAndSeedsConverge() {
  solveCase(0, -102, -51);
  solveCase(1, 102, 51);
}

async function unsolvableFormulaReportsItsProbes() {
  const env = makeEnvironment(0);
  env.counters.mutations = 0;
  const result = env.Goal.solve("C1", "100", "A1");
  assert(result.converged === false, "a constant formula reported convergence");
  assert(result.reason === "nobacket", "unexpected reason: " + result.reason);
  assert(result.iterations.length > 1, "the failed solve kept no probe trace");
  assert(closeTo(result.iterations[0].value, 0, 1e-9), "the failed trace lost its starting point");
  assert(closeTo(result.iterations[0].residual, -95, 1e-6), "the failed trace lost its first residual");
  assert(result.iterations.every((item) => closeTo(item.residual, -95, 1e-6)),
    "the constant formula produced a changing residual");
  assert(env.counters.mutations === 0 && env.counters.writes === 0, "the failed Solve mutated the workbook");
}

function button(dialog, text) {
  const found = dialog.querySelectorAll("button").filter((node) => node.textContent.trim() === text);
  assert(found.length > 0, "button not found: " + text);
  return found[0];
}

function dialogFor(document, title) {
  const found = document.querySelectorAll(".ss-structured-dialog").filter((node) => {
    const heading = node.querySelector("h2");
    return heading && heading.textContent === title;
  });
  assert(found.length > 0, "dialog not found: " + title);
  return found[found.length - 1];
}

function previewText(dialog) {
  return dialog.querySelector(".ss-structured-goalseek-result").textContent;
}

function iterationRows(dialog) {
  const table = dialog.querySelector(".ss-structured-iterations");
  assert(table, "iteration table missing");
  return table.querySelectorAll("tr").slice(1).map((row) => row.querySelectorAll("td").map((cellNode) => cellNode.textContent));
}

async function dialogShowsTheWinningIteration() {
  const env = makeEnvironment(0);
  env.counters.mutations = 0;
  env.counters.writes = 0;
  env.Goal.open();
  const dialog = dialogFor(env.document, "Goal Seek");
  const inputs = dialog.querySelectorAll(".ss-structured-input");
  assert(inputs.length >= 3, "goal seek inputs missing");
  inputs[0].value = "B1";
  inputs[1].value = "102";
  inputs[2].value = "A1";

  button(dialog, "Solve").click();
  await flush();
  const apply = button(dialog, "Apply");
  assert(!apply.disabled, "the 102-from-zero solve did not offer Apply");
  assert(previewText(dialog).indexOf("51") !== -1, "the preview did not show 51: " + previewText(dialog));
  const rows = iterationRows(dialog);
  assert(rows.length >= 2, "the dialog rendered " + rows.length + " iteration row(s)");
  const last = rows[rows.length - 1];
  assert(last[1] === "51", "the last rendered iteration value is " + last[1]);
  assert(last[2] === "0", "the last rendered iteration residual is " + last[2]);
  assert(env.counters.mutations === 0, "Solve mutated " + env.counters.mutations + " cell(s)");
  assert(env.counters.writes === 0, "Solve wrote " + env.counters.writes + " workbook cell(s)");

  // The constant formula cannot reach 100: the trace is shown, Apply stays off.
  inputs[0].value = "C1";
  inputs[1].value = "100";
  button(dialog, "Solve").click();
  await flush();
  assert(apply.disabled, "a failed solve left Apply enabled");
  assert(previewText(dialog).indexOf("Solution") === -1,
    "a failed solve still announced a solution: " + previewText(dialog));
  const failedRows = iterationRows(dialog);
  assert(failedRows.length > 1, "the failed solve rendered no iteration rows");
}

async function main() {
  await step("targets at and beyond the old bracket boundary converge", boundaryTargetsConverge);
  await step("negative targets and a nonzero seed converge to the same root", signsAndSeedsConverge);
  await step("an unsolvable constant formula reports its probes", unsolvableFormulaReportsItsProbes);
  await step("the dialog shows the winning iteration and keeps Apply off on failure", dialogShowsTheWinningIteration);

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
