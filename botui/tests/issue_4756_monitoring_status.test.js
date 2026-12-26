"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const source = fs.readFileSync(path.join(__dirname, "../ui/suite/monitoring/live-telemetry.js"), "utf8");
const gridSource = fs.readFileSync(path.join(__dirname, "../ui/suite/monitoring/monitoring.js"), "utf8");
const liveUpdates = fs.readFileSync(path.join(__dirname, "../ui/suite/js/live-updates.js"), "utf8");
const colors = ["running", "stopped", "warning", "unknown"];
const time = "2026-01-01T00:00:00Z";
const latest = "2026-01-01T00:01:00Z";
function node(initial = []) {
  const attrs = new Map(), classes = new Set(initial), children = new Map();
  return { isConnected: true, attrs, classes, children, dataset: {}, textContent: "", classList: { add: (...names) => names.forEach(n => classes.add(n)), remove: (...names) => names.forEach(n => classes.delete(n)) }, getAttribute: k => attrs.get(k), setAttribute: (k,v) => attrs.set(k,String(v)), removeAttribute: k => attrs.delete(k), querySelector: q => children.get(q) || null, addEventListener() {}, removeEventListener() {} };
}
function sample(id, text, status, observed_at = time) { return { id, text, status, observed_at, value: null, source: "Synthetic probe", scope: "fixture" }; }
function snapshot(services, activity = "Synthetic activity", generated_at = time) {
  return { connection: "connected", generated_at, freshness_threshold_seconds: 90, services, activity, metrics: [ { id: "sessions", value: 0, unit: "count", status: "live", observed_at: time, source: "fixture", scope: "synthetic" }, ...["cpu", "memory", "disk"].map(id => ({ id, value: 0, unit: "%", status: "live", observed_at: time, source: "fixture", scope: "synthetic" })) ] };
}
async function harness(responses) {
  const root = node(), strip = node(), activity = node(), activityDot = node(), core = node(), metric = node(), grid = node(), gridDot = node(["status-dot", "unknown"]), announcer = node();
  grid.children.set('[data-status="postgresql"]', gridDot);
  const targets = ["postgresql", "cache", "drive", "botmodels", "qdrant", "vault"];
  for (const id of targets) {
    root.children.set(`[data-status="${id}"]`, node(["status-dot", "unknown"]));
    root.children.set(`[data-telemetry-service-meta="${id}"]`, node());
  }
  root.children.set("[data-telemetry-activity]", activity);
  root.children.set("[data-telemetry-activity-dot]", activityDot);
  root.children.set("[data-telemetry-core-status]", core);
  root.children.set('[data-telemetry-value="sessions"]', metric);
  const calls = [];
  const listeners = [];
  const document = { hidden: false, readyState: "complete", body: { addEventListener: (event, fn) => { if (event === "htmx:afterSwap") listeners.push(fn); } }, querySelectorAll: q => q === "#live-view" ? [root] : [], querySelector: q => q === "#telemetry-status" ? strip : root.querySelector(q), getElementById: id => id === "live-view" ? root : (id === "gb-aria-live" ? announcer : null), addEventListener() {}, removeEventListener() {} };
  const window = { addEventListener() {}, removeEventListener() {}, setTimeout: () => 3, clearTimeout() {} };
  const sandbox = { window, document, localStorage: { getItem: () => null }, AbortController, setTimeout: () => 1, clearTimeout() {}, setInterval: () => 2, clearInterval() {}, fetch(url, options) { assert.equal(url, "/api/monitoring/live/snapshot"); assert.equal(options.method, undefined); calls.push(url); const next = responses.shift(); assert.ok(next); return Promise.resolve(next === "fail" ? { ok: false, status: 503 } : { ok: true, json: () => Promise.resolve(next) }); } };
  vm.createContext(sandbox);
  vm.runInContext(liveUpdates, sandbox);
  vm.runInContext(source, sandbox);
  vm.runInContext(gridSource, sandbox);
  const settle = () => new Promise(resolve => setImmediate(resolve));
  await settle();
  return { root, activity, activityDot, metric, calls, targets, gridDot, settle, pause() { window.__gbLiveTelemetryRegistry.owners[0].state.live.pause(); }, resume() { window.__gbLiveTelemetryRegistry.owners[0].state.live.resume(); }, gridUpdate(status) {
    const target = { id: "service-status-container", textContent: JSON.stringify({ postgresql: status }), closest: selector => selector === ".monitoring-grid" ? grid : null };
    listeners.forEach(fn => fn({ target, detail: { target } }));
  }, async poll() { window.__gbLiveTelemetry.poll(); await settle(); }, color(id) { return colors.find(c => root.children.get(`[data-status="${id}"]`).classes.has(c)); }, meta(id) { return root.children.get(`[data-telemetry-service-meta="${id}"]`).textContent; } };
}
(async () => {
  const fixture = await harness([snapshot([sample("postgresql", "running", "live"), sample("valkey", "stopped", "offline"), sample("llm", "running", "live")]), "fail", snapshot([sample("postgresql", "stopped", "offline", latest), sample("valkey", "running", "live", latest), sample("otterio", null, "unknown", null), sample("llm", "running", "stale")], null, latest), snapshot([])]);
  assert.equal(fixture.color("postgresql"), "running");
  assert.equal(fixture.color("cache"), "stopped");
  assert.equal(fixture.color("qdrant"), "unknown");
  assert.equal(fixture.metric.textContent, "0");
  const probe = fixture.meta("postgresql");
  await fixture.poll();
  assert.equal(fixture.root.getAttribute("data-telemetry-state"), "offline");
  assert.equal(fixture.color("postgresql"), "warning", "old running status must not appear current after a failed poll");
  assert.equal(fixture.color("cache"), "warning");
  assert.match(fixture.meta("postgresql"), /Running/);
  assert.match(fixture.meta("postgresql"), /Stale/);
  assert.ok(fixture.meta("postgresql").includes(probe), "last observed probe time retained");
  assert.match(fixture.meta("cache"), /Stopped/);
  assert.notEqual(fixture.activityDot.getAttribute("fill"), "var(--id-success)");
  assert.equal(fixture.metric.textContent, "0");
  fixture.gridUpdate("running");
  assert.equal(fixture.color("postgresql"), "warning", "independent grid poll must not relabel historical live-view probe");
  assert.ok(fixture.gridDot.classes.has("running"), "grid retains its own status updates");
  await fixture.poll();
  assert.equal(fixture.color("postgresql"), "stopped");
  assert.equal(fixture.color("cache"), "running");
  assert.equal(fixture.color("drive"), "unknown");
  assert.equal(fixture.color("botmodels"), "warning");
  assert.match(fixture.meta("botmodels"), /Stale/);
  await fixture.poll();
  assert.equal(fixture.color("postgresql"), "unknown");
  assert.equal(fixture.color("cache"), "unknown");
  assert.equal(fixture.calls.length, 4);
  const noData = await harness(["fail"]);
  assert.equal(noData.color("postgresql"), "unknown");
  assert.equal(noData.color("qdrant"), "unknown");
  assert.match(noData.meta("qdrant"), /not probed/);
  const paused = await harness([snapshot([sample("postgresql", "running", "live")]), "fail", snapshot([sample("postgresql", "stopped", "offline", latest)])]);
  paused.pause();
  await paused.poll();
  paused.gridUpdate("stopped");
  assert.equal(paused.root.getAttribute("data-telemetry-state"), "paused");
  assert.equal(paused.color("postgresql"), "running");
  paused.resume();
  assert.equal(paused.root.getAttribute("data-telemetry-state"), "offline");
  assert.equal(paused.color("postgresql"), "warning");
  await paused.settle();
  assert.equal(paused.color("postgresql"), "stopped");
  assert.equal(paused.calls.length, 3);
  console.log("PASS Monitoring passive live/stopped, offline last-known, recovery, unknown/stale/missing/unprobed, grid isolation, pause/resume; zero preserved; synthetic GET only");
})().catch(error => { console.error(error); process.exitCode = 1; });