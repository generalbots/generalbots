#!/usr/bin/env node
"use strict";

/*
 * #3464 — offline regression for the monitoring live view and automations.
 *
 * Drives the shipped sources only:
 *   - monitoring/partials/01_live_view.html + js/live-updates.js +
 *     monitoring/live-telemetry.js (+ live-drilldown.js for the selected tile);
 *   - automations/automations.html + automations-state.js +
 *     automations-render.js.
 *
 * Monitoring: pause coalesces a burst into one pending count and one resume
 * apply, the open/selected drilldown tile survives the pause, and the latest
 * status (including an offline->live reconnect) is what resume shows.
 *
 * Automations: a create that fails while the service is down leaves no rule
 * behind, the retry creates exactly one; a failed toggle keeps the previous
 * enabled state and the retry flips it once, with no duplicate lane.
 *
 * Run: node botui/ui/suite/tests/issue_3464_monitoring_automations_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
let passed = 0;
let failed = 0;

function check(condition, label, extra) {
  if (condition) {
    passed += 1;
  } else {
    failed += 1;
    console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
  }
}

function readSuite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function translate(key, fallback, params) {
  let text = fallback == null ? key : String(fallback);
  if (params) {
    Object.keys(params).forEach((name) => {
      text = text.split("{" + name + "}").join(String(params[name]));
      text = text.split("{ $" + name + " }").join(String(params[name]));
    });
  }
  return text;
}

function settle(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 8); i += 1) {
    chain = chain.then(() => new Promise((resolve) => setImmediate(resolve)));
  }
  return chain;
}

/* ------------------------------------------------------------------ monitoring */

function snapshot(sessions, coreStatus) {
  const status = coreStatus || "live";
  return {
    connection: "connected",
    generated_at: "2026-12-14T10:0" + (sessions % 10) + ":00Z",
    freshness_threshold_seconds: 30,
    activity: "12 req/s",
    metrics: [
      { id: "sessions", value: sessions, unit: "count", status: "live", source: "db", scope: "global", observed_at: "2026-12-14T10:00:00Z" },
      { id: "messages", value: sessions * 3, unit: "count", status: "live", source: "db", observed_at: "2026-12-14T10:00:00Z" },
      { id: "response_time", value: 88, unit: "ms", status: "live", source: "http", observed_at: "2026-12-14T10:00:00Z" },
      { id: "cpu", value: 12.5, unit: "%", status: status, source: "host", observed_at: "2026-12-14T10:00:00Z" },
      { id: "memory", value: 33.3, unit: "%", status: "live", source: "host", observed_at: "2026-12-14T10:00:00Z" },
      { id: "disk", value: 51, unit: "%", status: "live", source: "host", observed_at: "2026-12-14T10:00:00Z" },
    ],
    services: [
      { id: "postgresql", text: "running", observed_at: "2026-12-14T10:00:00Z" },
      { id: "valkey", text: "running", observed_at: "2026-12-14T10:00:00Z" },
      { id: "otterio", text: "running", observed_at: "2026-12-14T10:00:00Z" },
      { id: "llm", text: "running", observed_at: "2026-12-14T10:00:00Z" },
    ],
  };
}

function tileData(id) {
  return {
    id,
    label: "Active sessions",
    generated_at: "2026-12-14T10:00:00Z",
    sample: { status: "live", source: "db", observed_at: "2026-12-14T10:00:00Z", value: 42 },
    summary: { reading_count: 3, value_count: 3, live: 3, stale: 0, unknown: 0, offline: 0, sampled: 0, min: 40, max: 42, average: 41 },
    readings: [
      { observed_at: "2026-12-14T09:58:00Z", value: 40, status: "live" },
      { observed_at: "2026-12-14T09:59:00Z", value: 41, status: "live" },
      { observed_at: "2026-12-14T10:00:00Z", value: 42, status: "live" },
    ],
    transitions: [],
    trace: [],
    actions: [],
    window_seconds: 3600,
  };
}

async function monitoring() {
  const document = createDocument();
  const partial = readSuite("monitoring/partials/01_live_view.html");
  const page = readSuite("monitoring/monitoring.html");
  const controlsStart = page.indexOf('<div class="gb-live-controls">');
  const controlsEnd = page.indexOf("</div>", controlsStart) + "</div>".length;
  document.body.innerHTML = partial + page.slice(controlsStart, controlsEnd);

  const timers = [];
  let timerId = 0;
  let snapshotQueue = [];
  const requests = [];
  const sandbox = {
    window: null, document, console, Date, JSON, Object, Array, String, Number,
    Math, RegExp, Promise, AbortController, isNaN, parseInt, Set,
    setTimeout(fn) { timerId += 1; timers.push({ id: timerId, fn }); return timerId; },
    clearTimeout(id) { const at = timers.findIndex((t) => t.id === id); if (at !== -1) timers.splice(at, 1); },
    setInterval(fn) { timerId += 1; timers.push({ id: timerId, fn, interval: true }); return timerId; },
    clearInterval(id) { const at = timers.findIndex((t) => t.id === id); if (at !== -1) timers.splice(at, 1); },
    matchMedia() { return { matches: false }; },
    addEventListener() {},
    removeEventListener() {},
    fetch(url) {
      requests.push(url);
      if (url.indexOf("/api/monitoring/live/tile/") === 0) {
        return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(tileData("sessions")) });
      }
      const plan = snapshotQueue.length ? snapshotQueue.shift() : { kind: "snapshot", value: snapshot(42) };
      if (plan.kind === "offline") {
        return Promise.resolve({ ok: false, status: 503, json: () => Promise.resolve({}) });
      }
      return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(plan.value) });
    },
  };
  sandbox.window = sandbox;
  sandbox.gbT = translate;
  vm.createContext(sandbox);
  ["js/live-updates.js", "monitoring/live-telemetry.js", "monitoring/live-drilldown.js"].forEach((rel) => {
    vm.runInContext(readSuite(rel), sandbox, { filename: rel });
  });
  await settle();

  const root = document.getElementById("live-view");
  const pause = document.getElementById("monitoring-pause-updates");
  const pending = document.getElementById("monitoring-pending");
  const sessionsNode = root.querySelector('[data-telemetry-value="sessions"]');
  check(root.getAttribute("data-telemetry-state") === "live", "the first snapshot makes the live view live", root.getAttribute("data-telemetry-state"));
  check(sessionsNode.textContent === "42", "the first snapshot renders its value", sessionsNode.textContent);
  check(pause.getAttribute("aria-pressed") === "false", "the pause control starts unpressed");

  root.querySelector('[data-telemetry-tile="sessions"]').click();
  await settle();
  const panel = document.getElementById("telemetry-drilldown");
  check(panel.hidden === false, "clicking a tile opens its drilldown");
  check(sandbox.__gbLiveDrilldown.current === "sessions", "the opened tile is the selected item");
  check(panel.querySelector("[data-drilldown-title]").textContent === "Active sessions",
    "the selected item is the sessions tile");

  let writes = 0;
  let shown = sessionsNode.textContent;
  Object.defineProperty(sessionsNode, "textContent", {
    configurable: true,
    get() { return shown; },
    set(value) { writes += 1; shown = String(value); },
  });

  pause.click();
  check(pause.getAttribute("aria-pressed") === "true", "clicking pause sets aria-pressed");
  check(root.getAttribute("data-telemetry-state") === "paused", "the view reports the paused state");
  check(pending.hidden === true, "nothing is pending before new data arrives");
  check(panel.hidden === false && sandbox.__gbLiveDrilldown.current === "sessions",
    "pausing keeps the selected tile and its drilldown open");

  snapshotQueue.push({ kind: "snapshot", value: snapshot(50) });
  sandbox.__gbLiveTelemetry.poll();
  await settle();
  snapshotQueue.push({ kind: "snapshot", value: snapshot(61) });
  sandbox.__gbLiveTelemetry.poll();
  await settle();
  snapshotQueue.push({ kind: "snapshot", value: snapshot(77, "stale") });
  sandbox.__gbLiveTelemetry.poll();
  await settle();

  check(writes === 0 && shown === "42", "paused offers never repaint the selected reading", shown);
  check(pending.hidden === false, "paused offers raise the pending indicator");
  check(pending.textContent === "3 updates pending", "the burst coalesces into one pending count", pending.textContent);
  check(panel.hidden === false && sandbox.__gbLiveDrilldown.current === "sessions",
    "the selected item survives the whole paused burst");

  // Resume also restarts the feed, so its fresh sample must already be queued.
  snapshotQueue.push({ kind: "snapshot", value: snapshot(80) });
  pause.click();
  check(writes === 1 && shown === "77", "resume applies exactly one coalesced payload (the latest)", shown);
  check(pending.hidden === true, "the pending indicator clears on resume");
  check(root.getAttribute("data-telemetry-state") === "stale", "resume shows the latest status (stale)", root.getAttribute("data-telemetry-state"));
  check(document.querySelector("#telemetry-status [data-telemetry-status-text]").textContent === "Stale — showing the last sample",
    "the latest status text is the one applied");
  check(panel.hidden === false && sandbox.__gbLiveDrilldown.current === "sessions",
    "the selected item is still open after resume");
  await settle();
  check(shown === "80" && root.getAttribute("data-telemetry-state") === "live",
    "the resumed feed applies its own fresh sample once", shown);

  // Paused failure: a failed poll must not change the frozen view. The offline
  // transition is held as one pending critical state and applied on resume.
  pause.click();
  const statusNode = document.querySelector("#telemetry-status [data-telemetry-status-text]");
  const frozenStatus = statusNode.textContent;
  const frozenWrites = writes;
  snapshotQueue.push({ kind: "offline", value: null });
  sandbox.__gbLiveTelemetry.poll();
  await settle();
  check(root.getAttribute("data-telemetry-state") === "paused",
    "a failed poll while paused does not change the status", root.getAttribute("data-telemetry-state"));
  check(statusNode.textContent === frozenStatus,
    "a failed poll while paused leaves the status text frozen", statusNode.textContent);
  check(writes === frozenWrites && shown === "80",
    "a failed poll while paused does not repaint", shown);
  check(pending.hidden === false && pending.textContent === "1 updates pending",
    "the offline transition is held as one pending critical state", pending.textContent);
  check(panel.hidden === false && sandbox.__gbLiveDrilldown.current === "sessions",
    "the selected item stays open during the paused failure");

  // Resume applies the held offline state exactly once, then the restarted feed
  // can recover. The critical warning is preserved rather than swallowed.
  snapshotQueue.push({ kind: "snapshot", value: snapshot(81) });
  pause.click();
  check(root.getAttribute("data-telemetry-state") === "offline",
    "resume applies the held offline state instead of dropping it", root.getAttribute("data-telemetry-state"));
  check(statusNode.textContent.indexOf("Telemetry unavailable") === 0,
    "the critical warning is preserved on resume", statusNode.textContent);
  check(pending.hidden === true, "the pending indicator clears when the held failure applies");
  check(panel.hidden === false && sandbox.__gbLiveDrilldown.current === "sessions",
    "the selection survives the paused failure and resume");
  await settle();
  check(root.getAttribute("data-telemetry-state") === "live" && shown === "81",
    "the resumed feed recovers to live after the held failure", shown);

  pause.click();
  snapshotQueue.push({ kind: "offline", value: null });
  sandbox.__gbLiveTelemetry.poll();
  await settle();
  check(root.getAttribute("data-telemetry-state") === "paused",
    "a second failed feed while paused still stays frozen", root.getAttribute("data-telemetry-state"));
  snapshotQueue.push({ kind: "snapshot", value: snapshot(90, "stale") });
  sandbox.__gbLiveTelemetry.poll();
  await settle();
  check(pending.textContent === "2 updates pending" && shown === "81",
    "the reconnect sample waits in the same coalesced batch", pending.textContent + " / " + shown);
  snapshotQueue.push({ kind: "snapshot", value: snapshot(95) });
  const beforeReconnect = writes;
  pause.click();
  check(writes - beforeReconnect === 1 && shown === "90",
    "reconnect applies one pending batch (the latest), not the whole backlog", shown);
  check(root.getAttribute("data-telemetry-state") === "stale",
    "the applied batch is the latest successful state, not the superseded offline warning",
    root.getAttribute("data-telemetry-state"));
  await settle();
  check(root.getAttribute("data-telemetry-state") === "live" && shown === "95",
    "the reconnected feed continues live after the batch", shown);
  check(panel.hidden === false && sandbox.__gbLiveDrilldown.current === "sessions",
    "the selected item remains selected through the reconnect");
}

/* ----------------------------------------------------------------- automations */

async function automations() {
  const document = createDocument();
  document.readyState = "complete";
  document.body.innerHTML = readSuite("automations/automations.html");
  document.getElementById("auto-form").reset = function () {};
  ["auto-f-weekday", "auto-f-month", "auto-f-tz", "auto-f-runtime-preset"].forEach((id) => {
    const select = document.getElementById(id);
    Object.defineProperty(select, "options", {
      configurable: true,
      get() { return this.children.filter((child) => child.tagName === "OPTION"); },
    });
  });

  const server = { schedules: [], runs: [], autotasks: [] };
  const calls = { create: 0, toggle: 0 };
  let createFail = 1;
  let toggleFail = 1;
  const timers = [];
  let timerId = 0;

  function reply(data, ok, status) {
    return Promise.resolve({ ok: ok !== false, status: status || 200, json: () => Promise.resolve(data) });
  }

  const sandbox = {
    window: null, document, console, Date, JSON, Object, Array, String, Number,
    Math, RegExp, Promise, Set, isNaN, parseInt,
    localStorage: { getItem() { return null; } },
    sessionStorage: { getItem() { return null; } },
    setInterval(fn) { timerId += 1; timers.push({ id: timerId, fn }); return timerId; },
    clearInterval() {},
    setTimeout(fn) { fn(); return 0; },
    clearTimeout() {},
    fetch(url, options) {
      const method = (options && options.method) || "GET";
      const body = options && options.body ? JSON.parse(options.body) : {};
      if (url.indexOf("/api/automations/schedules") === 0) {
        if (method === "POST") {
          calls.create += 1;
          if (createFail > 0) {
            createFail -= 1;
            return reply({ error: "automation service unavailable" }, false, 503);
          }
          const rule = Object.assign({
            id: "s1",
            enabled: true,
            next_run_at: "2026-12-15T09:00:00Z",
          }, body);
          server.schedules.push(rule);
          return reply(rule, true, 201);
        }
        if (method === "PUT") {
          calls.toggle += 1;
          if (toggleFail > 0) {
            toggleFail -= 1;
            return reply({ error: "automation service unavailable" }, false, 502);
          }
          const id = decodeURIComponent(url.split("/").pop());
          const rule = server.schedules.filter((item) => item.id === id)[0];
          if (rule) Object.assign(rule, body);
          return reply(rule || {});
        }
        return reply({ items: server.schedules });
      }
      if (url.indexOf("/api/automations/runs") === 0) return reply({ runs: server.runs });
      if (url.indexOf("/api/automations/preview") === 0) return reply({ next_runs: [] });
      if (url.indexOf("/api/conversation-autotasks") === 0) return reply({ autotasks: server.autotasks });
      return reply({ error: "unexpected " + url }, false, 404);
    },
  };
  sandbox.window = sandbox;
  sandbox.gbT = translate;
  sandbox.gbFormatDateTime = (value) => new Date(value).toISOString();
  vm.createContext(sandbox);
  vm.runInContext(readSuite("automations/automations-state.js"), sandbox, { filename: "automations-state.js" });
  vm.runInContext(readSuite("automations/automations-render.js"), sandbox, { filename: "automations-render.js" });
  await settle();

  sandbox.openScheduleModal(null);
  document.getElementById("auto-f-title").value = "Nightly audit";
  document.getElementById("auto-f-goal").value = "Audit the ledger";
  document.getElementById("auto-f-preset").value = "daily";
  document.getElementById("auto-f-time").value = "09:00";
  document.getElementById("auto-f-tz").value = "UTC";
  document.getElementById("auto-f-runtime-preset").value = "900";
  sandbox.autoSyncCron();
  const save = document.getElementById("auto-save");
  const state = document.getElementById("auto-state");
  const modal = document.getElementById("auto-modal");

  await sandbox.saveSchedule({ preventDefault() {} });
  await settle();
  check(calls.create === 1 && server.schedules.length === 0,
    "a failed create leaves no rule behind (no optimistic duplicate)", "calls=" + calls.create + " rules=" + server.schedules.length);
  check(modal.classList.contains("open"), "the failed create keeps the form open for a retry");
  check(save.disabled === false, "the save control is re-enabled after the failure");
  check(state.classList.contains("error") && state.textContent === "Save failed: automation service unavailable",
    "the failed create surfaces the service error", state.textContent);
  check(document.querySelectorAll("#auto-board .auto-lane").length === 0,
    "the failed create renders no phantom lane");

  await sandbox.saveSchedule({ preventDefault() {} });
  await settle(12);
  check(calls.create === 2 && server.schedules.length === 1,
    "the retry creates exactly one rule after two attempts", "calls=" + calls.create + " rules=" + server.schedules.length);
  check(!modal.classList.contains("open"), "the successful retry closes the form");
  const lanes = document.querySelectorAll("#auto-board .auto-lane");
  check(lanes.length === 1, "the recovered create renders one lane", "lanes=" + lanes.length);
  check(lanes[0].querySelector(".auto-lane-name").textContent === "Nightly audit",
    "the recovered lane is the rule that was created");
  check(document.getElementById("auto-count").textContent === "1 schedules",
    "the count reports one schedule, not two", document.getElementById("auto-count").textContent);
  check(new Set(server.schedules.map((item) => item.id)).size === 1,
    "the retry produced no duplicate rule id");

  const rule = server.schedules[0];
  await sandbox.toggleScheduleEnabled(rule.id);
  await settle();
  check(rule.enabled === true, "a failed toggle keeps the previous enabled state", String(rule.enabled));
  check(state.classList.contains("error") && state.textContent === "Update failed: automation service unavailable",
    "the failed toggle surfaces the service error", state.textContent);
  check(document.querySelectorAll("#auto-board .auto-lane").length === 1,
    "the failed toggle does not duplicate the lane");
  check(document.querySelector('[data-auto-toggle-enable="' + rule.id + '"]').textContent === "Pause",
    "the lane still offers Pause, matching the unchanged state");

  await sandbox.toggleScheduleEnabled(rule.id);
  await settle(12);
  check(calls.toggle === 2 && rule.enabled === false,
    "the retry flips the rule once after two attempts", "calls=" + calls.toggle + " enabled=" + rule.enabled);
  const after = document.querySelectorAll("#auto-board .auto-lane");
  check(after.length === 1, "the recovered toggle still renders one lane", "lanes=" + after.length);
  check(after[0].querySelector(".auto-enabled-badge").textContent === "Paused",
    "the recovered toggle renders the paused badge once");
  check(after[0].querySelector('[data-auto-toggle-enable="' + rule.id + '"]').textContent === "Resume",
    "the recovered toggle offers Resume");
  check(server.schedules.length === 1 && server.schedules[0].id === rule.id,
    "create and toggle left exactly one rule in the store");
}

(async function main() {
  try {
    await monitoring();
    await automations();
  } catch (error) {
    failed += 1;
    console.error("FAIL harness: " + (error && error.stack ? error.stack : error));
  }
  console.log(passed + " passed, " + failed + " failed");
  const partial = readSuite("monitoring/partials/01_live_view.html");
  const telemetry = readSuite("monitoring/live-telemetry.js");
  const stateSource = readSuite("automations/automations-state.js");
  if (!/id="monitoring-pause-updates"/.test(partial) || !/id="monitoring-pending"/.test(partial)) {
    console.log("RESIDUAL: 01_live_view.html has no pause/pending controls; they live in monitoring.html (test composes the real header).");
  }
  if (!/GBLiveUpdates\.create\(\{[\s\S]{0,220}\blist:/.test(telemetry)) {
    console.log("RESIDUAL: live-telemetry.js creates LiveView without a list, so GBLiveUpdates.withList focus/anchor restore is not wired into monitoring.");
  }
  if (/\.catch\(function \(error\)[\s\S]{0,500}markOffline\(\)/.test(telemetry) &&
      !/\.catch\(function \(error\)[\s\S]{0,500}live\.isPaused\(\)[\s\S]{0,120}live\.offer\(/.test(telemetry)) {
    console.log("RESIDUAL: a failed poll calls markOffline() outside offer(), so status changes to offline even while paused (critical warning bypasses pause).");
  }
  if (!/fetchTile|__gbLiveDrilldown/.test(telemetry)) {
    console.log("RESIDUAL: resume repaints tiles but never refreshes an open drilldown; its readings stay from the last explicit open/retry.");
  }
  if (/disabled = true;[\s\S]{0,80}try \{/.test(stateSource) && !/if \(saveBtn\.disabled\) return/.test(stateSource)) {
    console.log("RESIDUAL: saveSchedule guards with the button only; a second submit event (Enter) during the request can POST twice.");
  }
  if (!/toggling|toggleInFlight|disabled = true/.test(stateSource.slice(stateSource.indexOf("async function toggleScheduleEnabled"), stateSource.indexOf("function tickElapsedTimers")))) {
    console.log("RESIDUAL: toggleScheduleEnabled has no in-flight guard; a double click can send two PUTs.");
  }
  if (failed) process.exitCode = 1;
})();
