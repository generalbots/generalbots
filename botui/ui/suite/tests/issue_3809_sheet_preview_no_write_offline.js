#!/usr/bin/env node
"use strict";

/*
 * #3809 — Goal Seek and Scenarios claimed "Local only" while Apply wrote
 * workbook cells and reported success even when the adapter refused the edit.
 * This regression loads the shipped structured modules plus the real undo and
 * clipboard modules and proves:
 *   - preview (solve / open / save scenario) performs zero cell mutations and
 *     zero save requests;
 *   - Apply commits through SheetAPI.updateCell only after acknowledgement;
 *   - refusal, one-of-two rejection, stale revision and timeout never claim a
 *     success, and a refused/uncertain save keeps Retry available;
 *   - a timeout after acceptance reconciles the grid instead of writing twice;
 *   - an accepted commit survives reopen and undo restores value + formatting;
 *   - every dialog names workbook, worksheet and affected cell count;
 *   - without a workbook writer the dialog stays local-only.
 *
 * Run: node botui/ui/suite/tests/issue_3809_sheet_preview_no_write_offline.js
 */
const assert = require("assert");
const {
  makeEnvironment, cell, value, button, dialogFor, status, scope, solve, saveScenario, flush, sleep,
} = require("./lib/issue_3809_fixture.js");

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

async function goalSeekPreviewThenApply() {
  const env = makeEnvironment();
  const dialog = solve(env, "B1", "20", "A1");
  const note = dialog.querySelector(".ss-structured-local-note").textContent;
  assert(note.indexOf("Preview stays") !== -1, "dialog did not announce the workbook apply: " + note);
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
  assert(status(dialog).indexOf("Wrote") !== -1, "apply did not report the acknowledged write");
}

async function scenarioPreviewThenApply() {
  const env = makeEnvironment();
  cell(env, "A1", { value: "55", bold: true });
  env.counters.mutations = 0;
  env.counters.saves = 0;
  const dialog = saveScenario(env, "Base", "A1");
  await flush();
  assert(env.counters.saves === 0, "scenario preview sent " + env.counters.saves + " save request(s)");
  assert(env.counters.mutations === 0, "scenario preview mutated " + env.counters.mutations + " cell(s)");

  env.originalSet("0,0", { value: "99", bold: true });
  env.counters.mutations = 0;
  env.counters.saves = 0;
  const apply = button(dialog, "Apply");
  assert(apply && !apply.disabled, "scenario apply was not offered");
  apply.click();
  await flush();
  await flush();
  assert(env.counters.saves === 1, "expected one save request, got " + env.counters.saves);
  assert(env.counters.mutations === 1, "expected one cell mutation, got " + env.counters.mutations);
  assert(value(env, "A1") === "55", "apply wrote " + value(env, "A1") + " instead of 55");
  assert(env.cells.get("0,0").bold === true, "apply dropped cell metadata");
  assert(status(dialog).indexOf("applied") !== -1, "apply did not report the acknowledged write");
}

async function partialRejectionThenRetryOnlyTheRest() {
  const env = makeEnvironment();
  cell(env, "A1", { value: "55" });
  cell(env, "B1", { value: "60" });
  const dialog = saveScenario(env, "Budget", "A1,B1");
  await flush();
  env.originalSet("0,0", { value: "10" });
  env.originalSet("0,1", { value: "20" });
  env.counters.mutations = 0;
  env.counters.saves = 0;
  env.counters.partial = true;
  button(dialog, "Apply").click();
  await flush();
  await flush();
  assert(env.counters.saves === 2, "expected both saves once, got " + env.counters.saves);
  assert(env.counters.mutations === 1, "partial commit mutated " + env.counters.mutations + " cell(s)");
  assert(value(env, "A1") === "55", "accepted A1 was not reconciled: " + value(env, "A1"));
  assert(value(env, "B1") === "20", "rejected B1 was rolled back: " + value(env, "B1"));
  assert(status(dialog).indexOf("Applied 1 of 2") !== -1, "partial commit was not reported: " + status(dialog));
  const apply = button(dialog, "Apply");
  assert(!apply.disabled, "partial commit did not keep Retry available");

  env.counters.partial = false;
  apply.click();
  await flush();
  await flush();
  assert(env.counters.saves === 3, "retry sent " + (env.counters.saves - 2) + " request(s) instead of only the rejected cell");
  assert(env.counters.refs[2] === "B1", "retry re-sent the accepted cell: " + env.counters.refs[2]);
  assert(env.counters.mutations === 2, "retry mutated " + env.counters.mutations + " cell(s)");
  assert(value(env, "B1") === "60", "retry did not write B1: " + value(env, "B1"));
  assert(status(dialog).indexOf("applied") !== -1, "retry did not report the acknowledged batch");
}

async function refusedWriteKeepsPreview() {
  const env = makeEnvironment();
  const dialog = solve(env, "B1", "20", "A1");
  await flush();
  env.counters.offline = true;
  button(dialog, "Apply").click();
  await flush();
  await flush();
  assert(env.counters.saves === 1, "expected the rejected attempt once, got " + env.counters.saves);
  assert(env.counters.mutations === 0, "refused save mutated " + env.counters.mutations + " cell(s)");
  assert(value(env, "A1") === "3", "refused save changed A1 to " + value(env, "A1"));
  assert(status(dialog).indexOf("Not applied") !== -1, "refused save was reported as success: " + status(dialog));
  assert(!button(dialog, "Apply").disabled, "refused save did not keep Retry available");
}

async function staleRevisionKeepsPreview() {
  const env = makeEnvironment();
  const dialog = solve(env, "B1", "20", "A1");
  await flush();
  env.counters.stale = true;
  button(dialog, "Apply").click();
  await flush();
  await flush();
  assert(env.counters.saves === 1, "expected the stale attempt once, got " + env.counters.saves);
  assert(env.counters.mutations === 0, "stale save mutated " + env.counters.mutations + " cell(s)");
  assert(value(env, "A1") === "3", "stale save changed A1 to " + value(env, "A1"));
  assert(status(dialog).indexOf("workbook changed") !== -1, "stale revision was not explained: " + status(dialog));
  assert(!button(dialog, "Apply").disabled, "stale save did not keep Retry available");
}

async function scenarioRejectedBatchRollsBack() {
  const env = makeEnvironment();
  cell(env, "A1", { value: "55" });
  cell(env, "B1", { value: "60" });
  const dialog = saveScenario(env, "Budget", "A1,B1");
  await flush();
  env.originalSet("0,0", { value: "99" });
  env.originalSet("0,1", { value: "88" });
  env.counters.mutations = 0;
  env.counters.saves = 0;
  env.counters.offline = true;
  button(dialog, "Apply").click();
  await flush();
  await flush();
  assert(env.counters.saves === 2, "expected both saves attempted once, got " + env.counters.saves);
  assert(env.counters.mutations === 0, "refused batch mutated " + env.counters.mutations + " cell(s)");
  assert(value(env, "A1") === "99" && value(env, "B1") === "88", "refused batch changed the grid");
  assert(status(dialog).indexOf("Not applied") !== -1, "refused batch was reported as success: " + status(dialog));
  assert(status(dialog).indexOf("offline") !== -1, "refused batch did not explain the failure: " + status(dialog));
  assert(!button(dialog, "Apply").disabled, "refused batch did not keep Retry available");
}

async function timeoutAfterAcceptanceReconcilesWithoutDuplicate() {
  const env = makeEnvironment();
  const dialog = solve(env, "B1", "20", "A1");
  await flush();
  env.counters.hang = true;
  button(dialog, "Apply").click();
  await sleep(40);
  assert(env.counters.saves === 1, "expected the hung attempt once, got " + env.counters.saves);
  assert(env.counters.mutations === 0, "timed-out save mutated " + env.counters.mutations + " cell(s)");
  assert(value(env, "A1") === "3", "timed-out save changed A1 to " + value(env, "A1"));
  assert(status(dialog).indexOf("Not confirmed") !== -1, "timeout was reported as success: " + status(dialog));
  assert(status(dialog).indexOf("Wrote") === -1, "timeout still claimed a write: " + status(dialog));
  const apply = button(dialog, "Apply");
  assert(!apply.disabled, "timeout did not keep Retry available");

  // The server had accepted the edit: the authoritative grid now shows 10.
  env.counters.hang = false;
  env.originalSet("0,0", { value: "10", bold: true });
  apply.click();
  await flush();
  await flush();
  assert(env.counters.saves === 1, "reconciled retry sent the same edit again");
  assert(status(dialog).indexOf("already accepted") !== -1, "reconciled retry was not explained: " + status(dialog));
  assert(status(dialog).indexOf("Wrote") === -1, "reconciled retry claimed a second write: " + status(dialog));
}

async function acceptedCommitSurvivesReopenAndUndo() {
  const env = makeEnvironment();
  const dialog = solve(env, "B1", "20", "A1");
  await flush();
  button(dialog, "Apply").click();
  await flush();
  await flush();
  assert(value(env, "A1") === "10", "accepted commit did not write A1: " + value(env, "A1"));
  assert(env.cells.get("0,0").bold === true, "accepted commit dropped formatting");
  assert(status(dialog).indexOf("undo is available") !== -1, "accepted commit did not offer undo");
  assert(env.sandbox.SheetUndo.canUndo(), "accepted commit produced no undo entry");

  dialog.querySelector(".ss-structured-close").click();
  env.sandbox.SheetStructuredGoalSeek.open();
  const reopened = dialogFor(env.document, "Goal Seek");
  assert(value(env, "A1") === "10", "reopen lost the accepted value");
  assert(reopened.querySelector(".ss-structured-goalseek-result").textContent === "",
    "reopen showed a stale solution");
  assert(env.counters.saves === 1, "reopen sent a save request");

  env.sandbox.SheetUndo.undo();
  await flush();
  await flush();
  assert(value(env, "A1") === "3", "undo restored A1 to " + value(env, "A1") + " instead of 3");
  assert(env.cells.get("0,0").bold === true, "undo dropped the cell formatting");
  assert(env.counters.saves === 2, "undo did not persist the restored value");
}

async function scopeNamesWorkbookSheetAndCount() {
  const env = makeEnvironment();
  cell(env, "A1", { value: "3" });
  cell(env, "B1", { formula: "=A1*2", value: "6" });
  env.counters.mutations = 0;
  env.counters.saves = 0;
  env.sandbox.SheetStructuredGoalSeek.open();
  const goal = dialogFor(env.document, "Goal Seek");
  const goalScope = scope(goal);
  assert(goalScope.indexOf("Budget 2027") !== -1, "goal seek scope lost the workbook: " + goalScope);
  assert(goalScope.indexOf("Q1") !== -1, "goal seek scope lost the worksheet: " + goalScope);
  assert(goalScope.indexOf("1 cell") !== -1, "goal seek scope lost the count: " + goalScope);
  goal.querySelector(".ss-structured-close").click();

  env.sandbox.SheetStructuredScenarios.open();
  const scenarios = dialogFor(env.document, "Scenarios");
  assert(scope(scenarios).indexOf("1 cell") !== -1, "scenario scope should start at the selection: " + scope(scenarios));
  const inputs = scenarios.querySelectorAll(".ss-structured-input");
  inputs[2].value = "B1";
  button(scenarios, "Add").click();
  const afterAdd = scope(scenarios);
  assert(afterAdd.indexOf("Budget 2027") !== -1 && afterAdd.indexOf("Q1") !== -1,
    "scenario scope lost workbook/sheet: " + afterAdd);
  assert(afterAdd.indexOf("2 cell") !== -1, "scenario scope did not follow the affected cells: " + afterAdd);
  scenarios.querySelector(".ss-structured-close").click();
  assert(env.counters.saves === 0, "closing the dialogs sent a save request");
  assert(env.counters.mutations === 0, "closing the dialogs mutated " + env.counters.mutations + " cell(s)");
}

async function goalSeekLocalOnlyNeverClaimsSaved() {
  const env = makeEnvironment({ writer: false });
  const dialog = solve(env, "B1", "20", "A1");
  const note = dialog.querySelector(".ss-structured-local-note").textContent;
  assert(note.indexOf("Local only") !== -1, "local-only dialog promised a workbook save: " + note);
  await flush();
  button(dialog, "Apply").click();
  await flush();
  await flush();
  assert(env.counters.saves === 0, "local-only apply attempted a save");
  assert(value(env, "A1") === "10", "local-only apply did not update the grid: " + value(env, "A1"));
  assert(status(dialog).indexOf("browser only") !== -1, "local-only apply did not say it stayed local: " + status(dialog));
  assert(status(dialog).indexOf("workbook was not changed") !== -1, "local-only apply claimed a save: " + status(dialog));
  assert(status(dialog).indexOf("Wrote") === -1, "local-only apply still claimed a write: " + status(dialog));
}

async function scenarioLocalOnlyNeverClaimsSaved() {
  const env = makeEnvironment({ writer: false });
  cell(env, "A1", { value: "55" });
  const dialog = saveScenario(env, "Base", "A1");
  await flush();
  const note = dialog.querySelector(".ss-structured-local-note").textContent;
  assert(note.indexOf("Local only") !== -1, "local-only dialog promised a workbook save: " + note);
  env.originalSet("0,0", { value: "99" });
  env.counters.mutations = 0;
  env.counters.saves = 0;
  button(dialog, "Apply").click();
  await flush();
  await flush();
  assert(env.counters.saves === 0, "local-only scenario attempted a save");
  assert(value(env, "A1") === "55", "local-only scenario did not update the grid: " + value(env, "A1"));
  assert(status(dialog).indexOf("browser only") !== -1, "local-only scenario did not say it stayed local: " + status(dialog));
  assert(status(dialog).indexOf("workbook was not changed") !== -1, "local-only scenario claimed a save: " + status(dialog));
}

async function main() {
  await step("goal seek preview has zero writes and apply commits once", goalSeekPreviewThenApply);
  await step("scenario preview has zero writes and apply commits once", scenarioPreviewThenApply);
  await step("one-of-two rejection reports a partial commit and retries only the rest", partialRejectionThenRetryOnlyTheRest);
  await step("a refused save leaves the preview intact and is not reported as success", refusedWriteKeepsPreview);
  await step("a stale revision leaves the preview intact and is not reported as success", staleRevisionKeepsPreview);
  await step("a refused scenario batch leaves every local cell unchanged", scenarioRejectedBatchRollsBack);
  await step("a timeout after acceptance reconciles instead of writing twice", timeoutAfterAcceptanceReconcilesWithoutDuplicate);
  await step("an accepted commit survives reopen and undo restores value and formatting", acceptedCommitSurvivesReopenAndUndo);
  await step("the scope line names the workbook, worksheet and affected count", scopeNamesWorkbookSheetAndCount);
  await step("goal seek without a writer stays local and never claims a save", goalSeekLocalOnlyNeverClaimsSaved);
  await step("scenarios without a writer stay local and never claim a save", scenarioLocalOnlyNeverClaimsSaved);

  console.log("");
  console.log("TOTAL: " + (passed + failed) + " | PASS: " + passed + " | FAIL: " + failed);
  if (failures.length) console.log("FAILURES: " + failures.join("; "));
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error("FATAL " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
