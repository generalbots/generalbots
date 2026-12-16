#!/usr/bin/env node
"use strict";

/*
 * #3972 — compare the paused Monitoring dashboard with the latest sample.
 *
 * Boots the shipped live-updates, telemetry-compare and live-telemetry modules
 * against a tiny telemetry DOM and controlled snapshot responses. Covers:
 *   - pause at sample 1, deliver samples 2 and 3, compare sample 1 vs 3 while
 *     the frozen tile keeps sample 1;
 *   - missing data, changed units and a vanishing service stay unavailable
 *     with no fabricated zero or trend;
 *   - offline while paused marks the comparison unavailable;
 *   - resume clears the comparison once and keeps pause-button focus.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3972_monitoring_paused_compare_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
let passed = 0;

function check(cond, label) {
  assert.ok(cond, label);
  passed += 1;
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function flush(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 20); i += 1) chain = chain.then(() => Promise.resolve());
  return chain;
}

class Node {
  constructor(name) {
    this.name = name || "";
    this.textContent = "";
    this.innerHTML = "";
    this.attrs = {};
    this.dataset = {};
    this.style = {};
    this.hidden = false;
    this.disabled = false;
    this.classList = {
      _set: new Set(),
      add: (name) => this.classList._set.add(name),
      remove: (...names) => names.forEach((name) => this.classList._set.delete(name)),
      contains: (name) => this.classList._set.has(name),
    };
    this.children = {};
    this.focused = false;
    this.listeners = {};
  }
  setAttribute(name, value) { this.attrs[name] = String(value); }
  getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null; }
  removeAttribute(name) { delete this.attrs[name]; }
  addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); }
  dispatch(type) { (this.listeners[type] || []).forEach((fn) => fn.call(this, { type, preventDefault() {} })); }
  click() { this.dispatch("click"); }
  focus() { this.focused = true; }
  querySelector(selector) {
    if (selector === "svg") return this.svg || (this.svg = new Node("svg"));
    if (!this.children[selector]) this.children[selector] = new Node(selector);
    return this.children[selector];
  }
  querySelectorAll() { return []; }
  appendChild(child) { this.children[child.name || "child"] = child; return child; }
  removeChild() {}
  pauseAnimations() { this.pausedAnim = true; }
  unpauseAnimations() { this.pausedAnim = false; }
}

function boot() {
  const ids = {};
  const root = new Node("live-view");
  root.isConnected = true;
  root.closest = () => null;
  ids["live-view"] = root;
  const pause = new Node("pause");
  const pending = new Node("pending");
  pending.hidden = true;
  const strip = new Node("telemetry-status");
  const compareOpen = new Node("telemetry-compare-open");
  compareOpen.hidden = true;
  const comparePanel = new Node("telemetry-compare");
  comparePanel.hidden = true;
  const compareTimes = new Node("telemetry-compare-times");
  const compareBody = new Node("telemetry-compare-body");
  const compareClose = new Node("telemetry-compare-close");
  ids["telemetry-compare-open"] = compareOpen;
  ids["telemetry-compare"] = comparePanel;
  ids["telemetry-compare-times"] = compareTimes;
  ids["telemetry-compare-body"] = compareBody;
  ids["telemetry-compare-close"] = compareClose;
  const body = new Node("body");
  let announcer = null;
  const document = {
    hidden: false,
    activeElement: null,
    body: body,
    readyState: "complete",
    getElementById(id) {
      if (ids[id]) return ids[id];
      if (id === "gb-aria-live" || id === "gb-live-announcer") return announcer;
      return null;
    },
    querySelector(selector) {
      if (selector === "#telemetry-status") return strip;
      if (selector === "#monitoring-pause-updates") return pause;
      if (selector === "#monitoring-pending") return pending;
      if (selector === ".monitoring-header [data-telemetry-header-stamp]") return new Node("header-stamp");
      if (selector.indexOf("[data-telemetry-retry]") !== -1) return strip.querySelector("[data-telemetry-retry]");
      return null;
    },
    querySelectorAll() { return []; },
    createElement() { return announcer = new Node("announcer"); },
    addEventListener() {},
  };
  const timers = [];
  const pendingFetches = [];
  let intervals = [];
  const sandbox = {
    window: null,
    document: document,
    console: console,
    Promise, JSON, Math, Date, Object, Array, String, Number, RegExp, isNaN, isFinite,
    AbortController: function AbortController() {
      this.signal = {};
      this.abort = function () { this.aborted = true; };
    },
    setTimeout(fn) { timers.push(fn); return timers.length; },
    clearTimeout() {},
    setInterval(fn) { intervals.push(fn); return intervals.length; },
    clearInterval() {},
    fetch(url, options) {
      let resolve, reject;
      const promise = new Promise((res, rej) => { resolve = res; reject = rej; });
      pendingFetches.push({
        url: url,
        options: options,
        resolve(body) { resolve({ ok: true, status: 200, json: () => Promise.resolve(body) }); },
        reject(error) { reject(error); },
      });
      return promise;
    },
  };
  sandbox.window = sandbox;
  sandbox.gbT = (key, fallback, params) => {
    let text = fallback === undefined ? key : String(fallback);
    Object.keys(params || {}).forEach((name) => {
      text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
    });
    return text;
  };
  sandbox.window.addEventListener = () => {};
  vm.createContext(sandbox);
  [
    "botui/ui/suite/js/live-updates.js",
    "botui/ui/suite/monitoring/telemetry-compare.js",
    "botui/ui/suite/monitoring/live-telemetry.js",
  ].forEach((file) => vm.runInContext(read(file), sandbox, { filename: path.basename(file) }));

  function latestFetch() {
    return pendingFetches.filter((entry) => !entry.settled).pop();
  }
  return {
    sandbox, root, document, pause, pending, strip, compareOpen, comparePanel,
    compareTimes, compareBody, compareClose,
    pendingFetches,
    async deliver(snapshot) {
      const rec = latestFetch();
      assert(rec, "a telemetry poll is pending");
      rec.settled = true;
      rec.resolve(snapshot);
      await flush();
    },
    async reject(error) {
      const rec = latestFetch();
      assert(rec, "a telemetry poll is pending");
      rec.settled = true;
      rec.reject(error || new Error("offline"));
      await flush();
    },
    poll() { sandbox.__gbLiveTelemetry.poll(); },
  };
}

const T1 = "2026-12-15T10:00:00Z";
const T2 = "2026-12-15T10:00:05Z";
const T3 = "2026-12-15T10:00:10Z";

function snapshot(time, metrics, services) {
  return {
    connection: "connected",
    generated_at: time,
    freshness_threshold_seconds: 30,
    activity: "3 sessions active",
    metrics: metrics,
    services: services,
  };
}

const sample1 = snapshot(T1, [
  { id: "cpu", value: 42, unit: "%", status: "live", observed_at: T1, source: "host" },
  { id: "memory", value: 55, unit: "%", status: "live", observed_at: T1, source: "host" },
  { id: "disk", value: 70, unit: "%", status: "live", observed_at: T1, source: "host" },
  { id: "sessions", value: 10, unit: "count", status: "live", observed_at: T1, source: "app" },
], [
  { id: "postgresql", text: "running", observed_at: T1 },
  { id: "cache", text: "running", observed_at: T1 },
]);

const sample2 = snapshot(T2, [
  { id: "cpu", value: 88, unit: "%", status: "live", observed_at: T2, source: "host" },
  { id: "memory", value: 60, unit: "%", status: "live", observed_at: T2, source: "host" },
  { id: "disk", value: 71, unit: "%", status: "live", observed_at: T2, source: "host" },
  { id: "sessions", value: 20, unit: "count", status: "live", observed_at: T2, source: "app" },
], [
  { id: "postgresql", text: "running", observed_at: T2 },
  { id: "cache", text: "running", observed_at: T2 },
]);

const sample3 = snapshot(T3, [
  { id: "cpu", value: 45, unit: "%", status: "live", observed_at: T3, source: "host" },
  { id: "memory", value: 0.62, unit: "ratio", status: "live", observed_at: T3, source: "host" },
  { id: "sessions", value: 12, unit: "count", status: "live", observed_at: T3, source: "app" },
], [
  { id: "postgresql", text: "stopped", observed_at: T3 },
  { id: "botmodels", text: "running", observed_at: T3 },
]);

function rowOf(html, key) {
  const marker = 'data-compare-key="' + key + '"';
  const index = html.indexOf(marker);
  if (index === -1) return "";
  const start = html.lastIndexOf('<div class="telemetry-compare-row"', index);
  const next = html.indexOf('<div class="telemetry-compare-row"', index + marker.length);
  return html.slice(start, next === -1 ? html.length : next);
}

function cell(row, name) {
  const match = row.match(new RegExp("data-compare-" + name + ">([^<]*)<"));
  return match ? match[1] : "";
}

function main() {
  // All catalogs carry the new copy.
  const keys = ["monitoring-compare-open", "monitoring-compare-title", "monitoring-compare-times",
    "monitoring-compare-before", "monitoring-compare-latest", "monitoring-compare-change",
    "monitoring-compare-empty", "monitoring-compare-missing", "monitoring-compare-new",
    "monitoring-compare-unit-changed", "monitoring-compare-unavailable",
    "monitoring-compare-unchanged", "monitoring-compare-changed", "monitoring-compare-offline"];
  ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"].forEach((locale) => {
    const ftl = read("botlib/locales/" + locale + "/suite-system.ftl");
    keys.forEach((key) => {
      check(ftl.indexOf(key + " =") !== -1, locale + " carries " + key);
    });
  });

  return (async () => {
    const env = boot();
    await env.deliver(sample1);
    const cpuValue = env.root.querySelector('[data-telemetry-value="cpu"]');
    check(cpuValue.textContent === "42.0%", "the live dashboard shows sample 1");
    check(env.compareOpen.hidden === true && env.comparePanel.hidden === true,
      "the comparison is not offered before pausing");

    // Pause at sample 1 and keep its tile value frozen.
    env.pause.focused = true;
    env.pause.click();
    check(env.root.getAttribute("data-telemetry-state") === "paused", "pause freezes the dashboard state");
    check(env.compareOpen.hidden === true, "no comparison is offered until a newer sample arrives");

    // Deliver sample 2, then sample 3 while paused.
    env.poll();
    await env.deliver(sample2);
    check(cpuValue.textContent === "42.0%", "sample 2 does not overwrite the frozen tile");
    check(env.compareOpen.hidden === false, "a newer paused sample offers Compare updates");

    env.poll();
    await env.deliver(sample3);
    check(cpuValue.textContent === "42.0%", "sample 3 still leaves the frozen reading intact");
    check(env.root.getAttribute("data-telemetry-state") === "paused", "paused state stays frozen");
    check(env.compareOpen.hidden === false && env.comparePanel.hidden === true,
      "the comparison is offered as an explicit panel");
    check(env.compareOpen.getAttribute("aria-expanded") === "false", "the compare control is collapsed");

    // Open the comparison: baseline sample 1 vs newest sample 3.
    env.compareOpen.focused = true;
    env.compareOpen.click();
    check(env.comparePanel.hidden === false && env.compareOpen.getAttribute("aria-expanded") === "true",
      "Compare updates opens the comparison panel");
    function stamp(iso) {
      return new Date(iso).toLocaleString([], {
        year: "numeric", month: "2-digit", day: "2-digit",
        hour: "2-digit", minute: "2-digit", second: "2-digit",
      });
    }
    check(env.compareTimes.textContent.indexOf(stamp(T1)) !== -1,
      "the comparison shows the paused sample time");
    check(env.compareTimes.textContent.indexOf(stamp(T3)) !== -1,
      "the comparison shows the latest sample time");
    check(env.compareTimes.textContent.indexOf(stamp(T2)) === -1,
      "the comparison ignores the intermediate sample");

    const html = env.compareBody.innerHTML;
    const cpuRow = rowOf(html, "metric:cpu");
    check(cell(cpuRow, "before") === "42.0%" && cell(cpuRow, "latest") === "45.0%" &&
      cell(cpuRow, "change") === "+3.0%", "CPU pairs sample 1 and sample 3 with its change");
    check(cpuRow.indexOf('data-compare-state="ok"') !== -1, "CPU is a comparable measurement");

    const memoryRow = rowOf(html, "metric:memory");
    check(memoryRow.indexOf('data-compare-state="unavailable"') !== -1 &&
      cell(memoryRow, "change") === "—" &&
      memoryRow.indexOf("Units changed") !== -1,
      "a unit change is unavailable with no fabricated change value");

    const diskRow = rowOf(html, "metric:disk");
    check(diskRow.indexOf('data-compare-state="unavailable"') !== -1 &&
      cell(diskRow, "latest") === "—" &&
      diskRow.indexOf("Missing in latest sample") !== -1,
      "missing data in the latest sample stays unavailable");

    const sessionsRow = rowOf(html, "metric:sessions");
    check(cell(sessionsRow, "change") === "+2", "count changes show the numeric delta");

    const pgRow = rowOf(html, "service:postgresql");
    check(pgRow.indexOf('data-compare-state="ok"') !== -1 &&
      cell(pgRow, "change") === "Changed", "a service status change is reported");

    const cacheRow = rowOf(html, "service:cache");
    check(cacheRow.indexOf('data-compare-state="unavailable"') !== -1 &&
      cacheRow.indexOf("Missing in latest sample") !== -1,
      "a service that disappeared is unavailable");

    const newRow = rowOf(html, "service:botmodels");
    check(newRow.indexOf('data-compare-state="unavailable"') !== -1 &&
      newRow.indexOf("Not in paused sample") !== -1,
      "a service only in the latest sample has no invented before value");

    // Close returns focus to the compare control and hides the panel.
    env.compareClose.click();
    check(env.comparePanel.hidden === true && env.compareOpen.getAttribute("aria-expanded") === "false",
      "Close hides the comparison panel");
    check(env.compareOpen.focused === true, "Close returns focus to Compare updates");

    // Offline while paused marks the comparison unavailable.
    env.compareOpen.click();
    env.poll();
    await env.reject(new Error("offline"));
    check(env.compareBody.innerHTML.indexOf("telemetry is offline") !== -1,
      "an offline poll marks the paused comparison unavailable");
    check(env.compareBody.innerHTML.indexOf("+") === -1,
      "no stale change values survive the offline state");
    check(cpuValue.textContent === "42.0%", "the frozen reading survives the offline poll");

    // Resume once: comparison clears and the pause control keeps focus.
    env.pause.focused = true;
    env.pause.click();
    check(env.comparePanel.hidden === true && env.compareOpen.hidden === true,
      "resume clears the comparison panel and control");
    check(env.pause.focused === true, "resume preserves focus on the pause control");
    check(env.root.getAttribute("data-live-paused") === "false", "resume leaves the paused state");

    console.log("issue_3972_monitoring_paused_compare: " + passed + " checks passed");
  })();
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
