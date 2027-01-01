#!/usr/bin/env node
"use strict";

/*
 * #4342/#4344 — run identity + status rendering offline contract.
 * Covers: focusing a new run immediately clears the previous run's DOM/state,
 * events from other runs never bleed into totals, a 404/expired run clears
 * selection state and stops polling, and consent -> run -> Run Logger share
 * the same run and bot identity.
 * Run: node botui/ui/suite/tests/issue_4342_4344_run_identity_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const h = require("./shared_ui_harness");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const read = function (rel) { return fs.readFileSync(path.join(SUITE, rel), "utf8"); };
const readRoot = function (rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); };

function addId(doc, id) {
  const el = doc.createElement("div");
  el.id = id;
  doc._ids[id] = el;
  return el;
}

async function flushJobs(rounds) {
  for (let i = 0; i < (rounds || 16); i += 1) await Promise.resolve();
}

function response(body, ok, status) {
  return {
    ok: ok !== false,
    status: status || (ok === false ? 500 : 200),
    headers: { get: () => "application/json" },
    json: function () { return Promise.resolve(body); },
  };
}

function buildSandbox() {
  const doc = h.makeDocument();
  [
    "vibeRunCard", "vibeRunId", "vibeRunIntent", "vibeRunToolCalls", "vibeRunOutcome",
    "vibeRunState", "vibeRunPhase", "vibeRunProgress", "vibeRunCurrentOperation",
    "vibeRunLastResult", "vibeRunElapsed", "vibeRunDockState", "vibeRibbonStatus",
    "vibeRunBtn", "vibePauseBtn", "vibeStopBtn", "vibeRunStopBtn", "vibeRunnerLogList",
    "vibeTodoList", "vibeSourcesSection", "vibeSourcesList", "vibePipelineSection",
    "vibePipelineStrip", "vibeLastMilestone"
  ].forEach(function (id) { addId(doc, id); });
  const sb = h.makeSandbox(doc);
  const ctx = sb.context;
  const calls = [];
  const messages = [];
  let handler = function () { return Promise.resolve(response({ success: true })); };
  ctx.vibeAuthFetch = function (requestPath) {
    const url = String(requestPath);
    calls.push(url);
    return Promise.resolve(handler(url));
  };
  ctx.currentProjectId = "proj-4342";
  ctx.gbFormatTime = function () { return "now"; };
  ctx.sessionStorage = { getItem: function () { return null; }, setItem: function () {} };
  h.load("vibe/run/01_state.js", sb);
  h.load("vibe/run/02_render.js", sb);
  h.load("vibe/run/03_polling.js", sb);
  h.load("vibe/run/04_transport.js", sb);
  ctx.loadRuns = function () {};
  ctx.loadSessions = function () {};
  ctx.loadPipeline = function () {};
  ctx.showDoneDeeplink = function () {};
  ctx.openProdTab = function () {};
  ctx.observeRunForCancellation = function () {};
  ctx.announceRunFinished = function () {};
  ctx.uiMsg = function (text) { messages.push(String(text)); };
  return {
    ctx: ctx, doc: doc, calls: calls, messages: messages,
    setHandler: function (fn) { handler = fn; }
  };
}

async function runStaleSelectionAndMissingRunScenario() {
  const box = buildSandbox();
  const ctx = box.ctx;
  const doc = box.doc;

  // Previous run fully rendered in the dock.
  ctx.state.runId = "old-run-4342";
  ctx.state.run = {
    run_id: "old-run-4342",
    project_id: "proj-4342",
    state: "failed",
    tool_call_count: 30,
    failed_tool_call_count: 9,
    last_tool_name: "git/status",
    last_tool_success: true,
    intent: "Old intent from previous run",
    error: "old failure",
    created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:06:00Z",
  };
  ctx.state.events = [{ event_id: "old-ev", run_id: "old-run-4342", event_type: "tool_call_completed", tool_name: "git/status", timestamp: "2026-01-01T00:05:00Z" }];
  ctx.renderRunCard();
  assert.strictEqual(doc._ids.vibeRunIntent.textContent, "Old intent from previous run");
  assert.ok(doc._ids.vibeRunToolCalls.textContent.indexOf("30 tool calls") !== -1);
  assert.ok(doc._ids.vibeRunOutcome.textContent.indexOf("old failure") !== -1);

  // Focusing a newly created run must not leave the previous card behind.
  const newId = "new-run-4342";
  ctx.runFocus(newId, { skipLists: true });
  assert.strictEqual(ctx.state.runId, newId);
  assert.strictEqual(ctx.state.run, null, "new selection starts without the old run snapshot");
  assert.strictEqual(ctx.state.events.length, 0, "new selection starts with no events");
  assert.ok(doc._ids.vibeRunId.textContent.indexOf("#new-") !== -1, "header shows the new run id");
  assert.ok(doc._ids.vibeRunIntent.textContent !== "Old intent from previous run", "old intent cleared");
  assert.strictEqual(doc._ids.vibeRunToolCalls.textContent, "tool calls —", "old count cleared");
  assert.strictEqual(doc._ids.vibeRunOutcome.textContent, "", "old failure cleared");
  assert.strictEqual(doc._ids.vibeRunLastResult.textContent, "", "old last result cleared");
  assert.strictEqual(doc._ids.vibeRunCurrentOperation.textContent, "", "old operation cleared");

  // First poll resolves the new run; events endpoint includes decoys from the
  // old run and an unscoped frame which must never contribute to the total.
  const newRun = {
    run_id: newId,
    project_id: "proj-4342",
    state: "running",
    tool_call_count: 1,
    last_tool_name: "file/write",
    last_tool_success: true,
    intent: "New run intent",
    created_at: "2026-01-01T00:00:10Z",
    updated_at: "2026-01-01T00:00:11Z",
  };
  box.setHandler(function (url) {
    if (url === "/api/vibe/run/" + newId) return response(newRun);
    if (url === "/api/vibe/events/" + newId) {
      return response([
        { event_id: "old-ev", run_id: "old-run-4342", event_type: "tool_call_completed", tool_name: "file/read", timestamp: "2026-01-01T00:00:01Z" },
        { event_id: "new-ev", run_id: newId, event_type: "tool_call_completed", tool_name: "file/write", timestamp: "2026-01-01T00:00:12Z", success: true },
        { event_id: "unscoped-ev", event_type: "tool_call_completed", tool_name: "file/list", timestamp: "2026-01-01T00:00:13Z", success: true },
      ]);
    }
    if (url === "/api/vibe/run/" + newId + "/grounding") return response({ success: true, sources: [] });
    if (url.indexOf("/api/vibe/metrics/") === 0) return response({ success: true, metrics: {} });
    return response({ success: true });
  });
  ctx.pollRun();
  await flushJobs();
  assert.strictEqual(ctx.state.run.run_id, newId);
  assert.strictEqual(ctx.state.run.intent, "New run intent");
  assert.strictEqual(ctx.state.events.length, 1, "only the active run event remains");
  assert.strictEqual(ctx.state.events[0].event_id, "new-ev");
  assert.strictEqual(ctx.state.run.tool_call_count, 1, "old/unscoped events do not change the count");
  assert.strictEqual(doc._ids.vibeRunToolCalls.textContent, "1 tool calls");
  assert.strictEqual(doc._ids.vibeRunIntent.textContent, "New run intent");
  assert.ok(doc._ids.vibeRunOutcome.textContent.indexOf("old failure") === -1);

}

async function runMissingExpiredScenario() {
  const missingBox = buildSandbox();
  const missingCtx = missingBox.ctx;
  const missingDoc = missingBox.doc;
  missingCtx.runFocus("missing-run-4342", { skipLists: true });
  missingBox.setHandler(function (url) {
    if (url === "/api/vibe/run/missing-run-4342") {
      return response({ success: false, error: "Run not found" }, false, 404);
    }
    return response({ success: true, metrics: {} });
  });
  missingCtx.pollRun();
  await flushJobs();
  assert.strictEqual(missingCtx.state.runId, null, "404 clears the selected run id");
  assert.strictEqual(missingCtx.state.run, null, "404 clears the run snapshot");
  assert.strictEqual(missingCtx.state.events.length, 0, "404 clears events");
  assert.strictEqual(missingCtx.state.pollTimer, null, "404 stops polling");
  assert.strictEqual(missingCtx.state.tickTimer, null, "404 stops elapsed ticker");
  assert.ok(!missingDoc._ids.vibeRunCard.classList.contains("visible"), "404 hides the stale run card");
  assert.strictEqual(missingDoc._ids.vibeRunId.textContent, "—");
  assert.strictEqual(missingDoc._ids.vibeRunToolCalls.textContent, "tool calls —");
  assert.strictEqual(missingDoc._ids.vibeRunDockState.textContent, "IDLE");
  assert.ok(missingBox.messages.some(function (text) { return /not found or expired/i.test(text); }),
    "404 reports that the selection was cleared: " + missingBox.messages.join(" | "));

  const expiredBox = buildSandbox();
  const expiredCtx = expiredBox.ctx;
  expiredCtx.runFocus("expired-run-4342", { skipLists: true });
  expiredBox.setHandler(function (url) {
    if (url === "/api/vibe/run/expired-run-4342") {
      return response({ success: false, error: "Run expired" }, false, 410);
    }
    return response({ success: true, metrics: {} });
  });
  expiredCtx.pollRun();
  await flushJobs();
  assert.strictEqual(expiredCtx.state.runId, null, "expired run clears selection");
  assert.strictEqual(expiredCtx.state.run, null, "expired run clears snapshot");
}

function applyEventsBleedScenario() {
  const box = buildSandbox();
  const ctx = box.ctx;
  ctx.state.runId = "run-b";
  ctx.state.run = {
    run_id: "run-b",
    project_id: "proj-4342",
    state: "running",
    tool_call_count: 0,
    last_tool_name: null,
    updated_at: "2026-01-01T00:00:02Z",
  };
  ctx.applyEventsToState([
    { event_id: "a", run_id: "run-a", event_type: "tool_call_completed", tool_name: "file/read", timestamp: "2026-01-01T00:00:01Z", success: true },
    { event_id: "unscoped", event_type: "tool_call_completed", tool_name: "file/list", timestamp: "2026-01-01T00:00:01Z", success: true },
  ]);
  assert.strictEqual(ctx.state.events.length, 0, "other/unscoped run events are dropped");
  assert.strictEqual(ctx.state.run.tool_call_count, 0, "other run events never inflate the total");
  ctx.applyEventsToState([
    { event_id: "b", run_id: "run-b", event_type: "tool_call_completed", tool_name: "file/write", timestamp: "2026-01-01T00:00:03Z", success: true },
  ]);
  assert.strictEqual(ctx.state.events.length, 1);
  assert.strictEqual(ctx.state.events[0].event_id, "b");
  assert.strictEqual(ctx.state.run.tool_call_count, 1);
}

function checkConsentAndRunStatusStaticContract() {
  const consent = read("chat/modules/41_consent_cards_vibe.js");
  const route = readRoot("botserver/src/core/bot/pipeline/vibe_route.rs");
  const projectResolution = readRoot("botserver/src/core/bot/api_catalog/branch_scope.rs");
  const metrics = readRoot("botserver/crates/botvibe/src/api/metrics.rs");
  const ownership = readRoot("botserver/crates/botvibe/src/api/run_ownership.rs");
  const polling = read("vibe/run/03_polling.js");
  const transport = read("vibe/run/04_transport.js");

  assert.ok(consent.indexOf('var MARKER = "GB-VIBE-RUN:"') !== -1, "consent marker carries real run id");
  assert.ok(consent.indexOf('fetch("/api/vibe/run/" + encodeURIComponent(runId)') !== -1, "consent status polls the same run id");
  assert.ok(consent.indexOf("data.success === false || !data.run_id || String(data.run_id) !== String(runId)") !== -1, "consent status rejects a different run id");
  assert.ok(consent.indexOf("httpError.status = r.status") !== -1, "consent status keeps HTTP status for 404");
  assert.ok(/status === 404 \|\| status === 410/.test(consent), "consent observer stops retrying missing/expired runs");
  assert.ok(consent.indexOf("VibeRun.focus(id)") !== -1, "Run Logger link focuses the real run id");
  assert.ok(consent.indexOf('link.setAttribute("data-gb-open-vibe-run", String(runId))') !== -1);
  assert.ok(consent.indexOf('box.setAttribute("data-run-id", String(runId))') !== -1);

  assert.ok(route.indexOf('"bot_id": bot_uuid.to_string()') !== -1, "consent detail carries the session bot");
  assert.ok(route.indexOf('run_params.insert(\n            "bot_id".to_string(),') !== -1, "approved run POST carries the same session bot");
  assert.ok(route.indexOf("exec_endpoint_trusted(") !== -1);
  assert.ok(route.indexOf('format!("/api/vibe/run/{run_id}")') !== -1, "chat poller reads the same run id");
  assert.ok(/branch_id = \$2 AND lower\(name\) = \$1/.test(projectResolution),
    "typed @project handoff resolves only in the active bot branch");
  assert.ok(!/WHERE lower\(name\) = \$1 OR/.test(projectResolution),
    "typed @project lookup cannot bypass branch scope by matching a foreign name");
  assert.ok(projectResolution.includes("let branch = branch_scope(state, bot_uuid)?;"),
    "branch lookup failure stops project handoff instead of using a shared fallback");
  assert.ok(metrics.indexOf("preferred_run_bot_id(req.bot_id, user.current_bot_id)") !== -1,
    "create_run prefers the authenticated session bot");
  assert.ok(ownership.indexOf("orphan_run_owned_by(candidate.user_id, caller.user_id)") !== -1,
    "missing bot scope falls back only to the recorded owner");

  assert.ok(polling.indexOf("pollResponseMissing(data)") !== -1, "polling distinguishes missing runs from transient failures");
  assert.ok(polling.indexOf("clearMissingRunSelection(") !== -1, "404/expired clears state");
  assert.ok(transport.indexOf("clearRunCardDisplay();") !== -1, "focus clears the previous run DOM");
}

(async function () {
  await runStaleSelectionAndMissingRunScenario();
  await runMissingExpiredScenario();
  applyEventsBleedScenario();
  checkConsentAndRunStatusStaticContract();
  console.log("issue 4342/4344 run identity, event isolation and stale-clear offline regression: PASS");
})().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
