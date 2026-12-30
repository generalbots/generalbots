#!/usr/bin/env node
"use strict";

/*
 * #4342 — failed run polls must surface stale status even though the Vibe api
 * helper normalizes transport/HTTP failures to {success:false}; and the MCP
 * panel must show the active run ID and resolve a bot mapping from that run
 * when the project payload has no bot_id.
 *
 * Offline runtime regression over the shipped JS. No server/browser/cargo.
 * Run: node botui/ui/suite/tests/issue_4342_run_stale_mcp_context_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const h = require("./shared_ui_harness");

const SUITE = path.resolve(__dirname, "..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function read(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function addId(doc, id) {
  const el = doc.createElement("div");
  el.id = id;
  doc._ids[id] = el;
  return el;
}

async function flushJobs(rounds) {
  for (let i = 0; i < (rounds || 12); i += 1) {
    await Promise.resolve();
  }
}

function response(body, ok, status) {
  return {
    ok: ok !== false,
    status: status || (ok === false ? 500 : 200),
    headers: { get: () => "application/json" },
    json: function () { return Promise.resolve(body); },
  };
}

async function runPollStaleScenario() {
  const doc = h.makeDocument();
  [
    "vibeRunCard", "vibeRunId", "vibeRunIntent", "vibeRunToolCalls", "vibeRunOutcome",
    "vibeRunState", "vibeRunPhase", "vibeRunProgress", "vibeRunCurrentOperation",
    "vibeRunLastResult", "vibeRunElapsed", "vibeRunDockState", "vibeRibbonStatus",
    "vibeRunBtn", "vibePauseBtn", "vibeStopBtn", "vibeRunStopBtn", "vibeRunDockState",
    "vibeRunnerLogList", "vibeTodoList"
  ].forEach(function (id) { addId(doc, id); });
  const sb = h.makeSandbox(doc);
  const ctx = sb.context;
  let fetchQueue = [];
  const calls = [];
  ctx.vibeAuthFetch = function (requestPath) {
    const url = String(requestPath);
    calls.push(url);
    if (url.indexOf("/api/vibe/metrics/") === 0) {
      return Promise.resolve(response({ success: true, metrics: {} }));
    }
    if (!fetchQueue.length) return Promise.resolve(response({ success: true, metrics: {} }));
    return fetchQueue.shift()(url);
  };
  ctx.currentProjectId = "proj-1";
  h.load("vibe/run/01_state.js", sb);
  h.load("vibe/run/02_render.js", sb);
  h.load("vibe/run/03_polling.js", sb);
  h.load("vibe/run/04_transport.js", sb);
  h.load("vibe/run/05_sessions.js", sb);

  // The other Run Logger modules are loaded by the browser; stub their
  // network entry points so this regression stays focused on pollRun().
  ctx.loadRuns = function () {};
  ctx.loadSessions = function () {};
  ctx.loadPipeline = function () {};
  ctx.refreshRunEvents = function () {};
  ctx.syncRunPreviewStatus = function () {};
  ctx.announceRunFinished = function () {};
  ctx.showDoneDeeplink = function () {};
  ctx.openProdTab = function () {};
  ctx.observeRunForCancellation = function () {};
  ctx.uiMsg = function () {};

  const runId = "run-4342-active";
  ctx.state.runId = runId;
  ctx.state.viewRevision = 0;
  ctx.state.pollStale = false;
  ctx.state.pollStaleFor = "";
  ctx.state.run = {
    run_id: runId,
    project_id: "proj-1",
    state: "running",
    tool_call_count: 3,
    last_tool_name: "file/list",
    last_tool_success: true,
    last_result_summary: "3 files",
    created_at: "2026-01-01T00:00:00Z",
    updated_at: "2026-01-01T00:00:03Z",
  };
  ctx.renderRunCard();
  assert.strictEqual(doc._ids.vibeRunToolCalls.textContent, "3 tool calls");

  // api() resolves to a failure object on a rejected transport instead of
  // rejecting, so the old .catch-only stale path never ran.
  fetchQueue.push(function () { return Promise.reject(new Error("network error")); });
  ctx.pollRun();
  await flushJobs();
  assert.strictEqual(ctx.state.pollStale, true, "network failure marks the run poll stale");
  assert.strictEqual(ctx.state.pollStaleFor, runId);
  assert.strictEqual(doc._ids.vibeRunToolCalls.textContent, "tool calls stale");
  assert.ok(doc._ids.vibeRunOutcome.textContent.indexOf("Status stale") !== -1,
    "card outcome announces stale status: " + doc._ids.vibeRunOutcome.textContent);
  assert.ok(doc._ids.vibeRibbonStatus.textContent.indexOf("tool calls stale") !== -1,
    "toolbar shows stale count: " + doc._ids.vibeRibbonStatus.textContent);
  assert.strictEqual(ctx.state.run.tool_call_count, 3, "stale keeps the last known count");

  // HTTP error bodies are normalized the same way and must also mark stale.
  fetchQueue.push(function () {
    return Promise.resolve(response({ error: "HTTP 500" }, false, 500));
  });
  ctx.pollRun();
  await flushJobs();
  assert.strictEqual(ctx.state.pollStale, true, "HTTP failure keeps stale status");
  assert.strictEqual(doc._ids.vibeRunToolCalls.textContent, "tool calls stale");

  // A fresh successful poll recovers the real count and clears stale.
  fetchQueue.push(function () {
    return Promise.resolve(response({
      run_id: runId,
      project_id: "proj-1",
      state: "running",
      tool_call_count: 4,
      token_usage: 219330,
      last_tool_name: "file/read",
      last_tool_success: true,
      created_at: "2026-01-01T00:00:00Z",
      updated_at: "2026-01-01T00:00:07Z",
    }));
  });
  ctx.pollRun();
  await flushJobs();
  assert.strictEqual(ctx.state.pollStale, false, "successful poll clears stale");
  assert.strictEqual(ctx.state.pollStaleFor, "");
  assert.strictEqual(ctx.state.run.tool_call_count, 4);
  assert.strictEqual(doc._ids.vibeRunToolCalls.textContent, "4 tool calls · Tokens 219330");
  assert.strictEqual(ctx.historyUsageLabel({ run_id: runId }), "4 calls · Tokens 219330");
  assert.strictEqual(ctx.historyUsageLabel({ run_id: "other", tool_call_count: 1 }), "1 calls");
  assert.strictEqual(ctx.vibeT("vibe-run-failed-chat", "Run failed: { $reason }",
    { reason: "Timeout after file/read $&" }), "Run failed: Timeout after file/read $&");
}

function mcpBoot(options) {
  const opts = options || {};
  const doc = h.makeDocument();
  ["vibeMcpPanel", "vibeMcpRun", "vibeMcpBot", "mcpPanelStatus", "mcpServerList"]
    .forEach(function (id) { addId(doc, id); });
  const calls = [];
  const responses = opts.responses || {};
  const session = {
    fetchCookie: function (requestPath) {
      const key = String(requestPath);
      calls.push(key);
      const hit = responses[key];
      if (typeof hit === "function") return Promise.resolve(hit(key));
      return Promise.resolve(hit || response({ success: true, data: [] }));
    },
  };
  const sb = h.makeSandbox(doc);
  sb.context.GBSession = session;
  if (opts.currentRun) {
    sb.context.VibeRun = { current: function () { return opts.currentRun; } };
  }
  // Load without a project so boot does not race the scenario's own refresh.
  sb.context.currentProjectId = "";
  vm.runInContext(read("js/vibe-mcp.js"), sb.context, { filename: "js/vibe-mcp.js" });
  sb.context.currentProjectId = opts.projectId || "";
  return { doc: doc, calls: calls, context: sb.context, mcp: sb.context.vibeMcp };
}

async function runMcpContextScenario() {
  const projectId = "proj-4342";
  const runId = "9174f57d-f9dc-4c71-935a-dc938383b51f";
  const runBot = "11111111-2222-4333-8444-555555555555";

  const boot = mcpBoot({
    projectId: projectId,
    responses: {
      ["/api/vibe/projects/" + projectId]: response({
        success: true,
        project: { id: projectId, project_type: "website", payload: {} },
      }),
      ["/api/vibe/runs?limit=8&project_id=" + projectId]: response([
        { run_id: runId, project_id: projectId, state: "failed", tool_call_count: 30, bot_id: runBot },
        { run_id: "other-run", project_id: projectId, state: "completed", tool_call_count: 1, bot_id: "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee" },
      ]),
      ["/api/sources/mcp?bot_id=" + runBot]: response({
        success: true,
        data: [{ name: "files", enabled: true, health: "connected", tools: [{ name: "read" }] }],
      }),
    },
  });

  await boot.mcp.refreshServers();
  const sourceCall = boot.calls.find(function (call) {
    return call.indexOf("/api/sources/mcp?bot_id=") === 0;
  });
  assert.ok(sourceCall, "MCP list is scoped to the run's bot when project payload has no bot_id: " + boot.calls.join(", "));
  assert.strictEqual(boot.mcp._state.botId, runBot);
  assert.strictEqual(boot.mcp._state.runId, runId);
  assert.strictEqual(boot.doc._ids.vibeMcpBot.textContent, "Bot: " + runBot);
  assert.strictEqual(boot.doc._ids.vibeMcpBot.getAttribute("data-bot-id"), runBot);
  const runLine = boot.doc._ids.vibeMcpRun.textContent;
  assert.ok(runLine.indexOf(runId) !== -1, "MCP panel shows the run ID: " + runLine);
  assert.ok(runLine.indexOf("failed") !== -1, "MCP panel shows run state: " + runLine);
  assert.ok(runLine.indexOf("30 tool calls") !== -1, "MCP panel shows run calls: " + runLine);
  assert.strictEqual(boot.doc._ids.vibeMcpRun.getAttribute("data-run-id"), runId);
  assert.strictEqual(boot.context.vibeMcpAvailability.runId, runId);
  assert.strictEqual(boot.context.vibeMcpAvailability.botId, runBot);

  // A selected Run Logger run takes precedence over the project's newest run.
  const selectedBot = "99999999-8888-4777-8666-555555555555";
  const selectedRun = {
    run_id: "selected-run-4342",
    project_id: projectId,
    state: "running",
    tool_call_count: 2,
    bot_id: selectedBot,
  };
  const selected = mcpBoot({
    projectId: projectId,
    currentRun: selectedRun,
    responses: {
      ["/api/vibe/projects/" + projectId]: response({
        success: true,
        project: { id: projectId, project_type: "website", payload: {} },
      }),
      ["/api/sources/mcp?bot_id=" + selectedBot]: response({ success: true, data: [] }),
    },
  });
  await selected.mcp.refreshServers();
  assert.ok(!selected.calls.some(function (call) { return call.indexOf("/api/vibe/runs") === 0; }),
    "a selected run does not need the latest-runs fallback");
  assert.strictEqual(selected.mcp._state.runId, "selected-run-4342");
  assert.strictEqual(selected.mcp._state.botId, selectedBot);
  assert.strictEqual(selected.doc._ids.vibeMcpRun.getAttribute("data-run-id"), "selected-run-4342");
  assert.ok(selected.doc._ids.vibeMcpRun.textContent.indexOf("2 tool calls") !== -1);

  // An explicit project -> bot mapping still wins over the run's bot.
  const projectBot = "12345678-1234-4234-8234-123456789012";
  const mapped = mcpBoot({
    projectId: projectId,
    currentRun: selectedRun,
    responses: {
      ["/api/vibe/projects/" + projectId]: response({
        success: true,
        project: { id: projectId, project_type: "bot", payload: { bot_id: projectBot } },
      }),
      ["/api/sources/mcp?bot_id=" + projectBot]: response({ success: true, data: [] }),
    },
  });
  await mapped.mcp.refreshServers();
  assert.strictEqual(mapped.mcp._state.botId, projectBot, "project bot mapping remains authoritative");
  assert.ok(mapped.calls.indexOf("/api/sources/mcp?bot_id=" + projectBot) !== -1);
}

function checkStaticSurface() {
  const shell = read("partials/vibe.html");
  const partial = read("partials/vibe-mcp-panel.html");
  const css = read("vibe/mcp-panel.css");
  const mcp = read("js/vibe-mcp.js");
  const polling = read("vibe/run/03_polling.js");
  assert.ok(shell.indexOf('id="vibeMcpRun"') !== -1, "Vibe shell mounts MCP run context");
  assert.ok(partial.indexOf('id="vibeMcpRun"') !== -1, "standalone MCP partial mounts run context");
  assert.ok(css.indexOf(".mcp-panel-run") !== -1, "MCP panel run context is styled");
  assert.ok(polling.indexOf("pollResponseFailed(data)") !== -1, "pollRun inspects normalized failure bodies");
  assert.ok(mcp.indexOf("gb:vibe-run-context") !== -1, "MCP panel listens for run context changes");
  assert.ok(mcp.indexOf("_fetchRunContext") !== -1, "MCP panel resolves run context");
  for (const locale of LOCALES) {
    const catalog = fs.readFileSync(path.join(SUITE, "..", "..", "..", "botlib", "locales", locale, "apps.ftl"), "utf8");
    for (const key of ["vibe-mcp-run", "vibe-mcp-run-none", "vibe-mcp-run-state", "vibe-mcp-run-calls"]) {
      assert.ok(catalog.indexOf("\n" + key + " = ") !== -1, locale + " defines " + key);
    }
  }
}

(async function () {
  await runPollStaleScenario();
  await runMcpContextScenario();
  checkStaticSurface();
  console.log("issue 4342 run stale + MCP run context offline regression: PASS");
})().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
