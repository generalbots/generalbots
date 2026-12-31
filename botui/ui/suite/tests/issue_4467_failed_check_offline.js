#!/usr/bin/env node
"use strict";

/* #4467 — failed runs retain the useful check when rendering tool results. */
const assert = require("assert");
const h = require("./shared_ui_harness");

function addId(doc, id) {
  const el = doc.createElement("div");
  el.id = id;
  doc._ids[id] = el;
  return el;
}

function boot(run) {
  const doc = h.makeDocument();
  ["vibeRunCard", "vibeRunId", "vibeRunIntent", "vibeRunToolCalls", "vibeRunOutcome",
    "vibeRunState", "vibeRunPhase", "vibeRunProgress", "vibeRunCurrentOperation",
    "vibeRunLastResult", "vibeRunElapsed", "vibeRunDockState", "vibeRibbonStatus",
    "vibeRunBtn", "vibePauseBtn", "vibeStopBtn", "vibeRunStopBtn", "vibeTodoList"]
    .forEach(function (id) { addId(doc, id); });
  const sb = h.makeSandbox(doc);
  h.load("vibe/run/01_state.js", sb);
  h.load("vibe/run/02_render.js", sb);
  h.load("vibe/run/03_polling.js", sb);
  h.load("vibe/run/04_transport.js", sb);
  sb.context.chipState = function (state) { return "state-" + state; };
  sb.context.freezeElapsed = function () {};
  sb.context.syncHistoryUsage = function () {};
  sb.context.syncRunDock = function () {};
  sb.context.updateRibbonStatus = function () {};
  sb.context.renderPipelineStrip = function () {};
  sb.context.renderTodoBoard = function () {};
  sb.context.state.runId = run.run_id;
  sb.context.state.run = run;
  sb.context.renderRunCard();
  return doc;
}

const noRunError = boot({
  run_id: "run-4467", state: "failed", tool_call_count: 1,
  last_useful_check: "readiness: unavailable",
  last_tool_name: "shell/run", last_tool_success: true,
  last_result_summary: "stale tool data",
});
assert.ok(noRunError._ids.vibeRunOutcome.textContent.includes("failed"),
  "failed run outcome remains visible");
assert.ok(noRunError._ids.vibeRunLastResult.textContent.includes("Last check: readiness: unavailable"),
  "last useful check survives the later resultText write: " + noRunError._ids.vibeRunLastResult.textContent);
assert.ok(!noRunError._ids.vibeRunLastResult.textContent.includes("stale tool data"),
  "stale tool result does not replace the useful check");

const embedded = boot({
  run_id: "run-4467-error", state: "failed", tool_call_count: 1,
  error: "Build failed. Last useful check: readiness: unavailable",
  last_useful_check: "file/read: stale tool data",
  last_tool_name: "shell/run", last_tool_success: true,
  last_result_summary: "stale tool data",
});
const embeddedOutcome = embedded._ids.vibeRunOutcome.textContent;
assert.ok(embeddedOutcome.includes("Last useful check: readiness: unavailable"),
  "embedded useful check remains in error outcome: " + embeddedOutcome);
assert.ok(!embeddedOutcome.includes("Last check: readiness: unavailable"),
  "embedded useful check is not duplicated: " + embeddedOutcome);
assert.ok(!embedded._ids.vibeRunLastResult.textContent.includes("stale tool data"),
  "stale tool result does not reappear beside an embedded check");

assert.ok(!embeddedOutcome.includes("file/read"), "tool fallback never supplants a verification report");
const raw = boot({
  run_id: "run-4467-raw", state: "failed", tool_call_count: 1,
  last_useful_check: 'file/read: {"content":"private fixture"}',
  last_tool_name: "file/read", last_result_summary: "private fixture",
});
assert.equal(raw._ids.vibeRunLastResult.textContent, "🔎 Last check: file/read");
assert.ok(!raw._ids.vibeRunOutcome.textContent.includes("private fixture"));

console.log("issue 4467 failed-run useful-check offline regression: PASS");
