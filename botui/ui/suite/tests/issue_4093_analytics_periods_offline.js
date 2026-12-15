#!/usr/bin/env node
"use strict";

/* #4093 — a deferred HTMX transport can complete in any order. Load the
 * production period controller and history in a small DOM with no server. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const document = createDocument();
const requests = [];
const listeners = new Map();
const entries = [];
function emit(target, type, detail) {
  const event = { type, detail, preventDefault() { this.defaultPrevented = true; } };
  target.dispatchEvent(event);
  return event;
}

function request(panel) {
  const parameters = {};
  const xhr = {};
  emit(panel, "htmx:configRequest", { elt: panel, parameters });
  emit(panel, "htmx:beforeRequest", { elt: panel, xhr, requestConfig: { parameters } });
  const pending = { panel, xhr, range: parameters.range, type: parameters.chart_type };
  requests.push(pending);
  return pending;
}

function finish(pending, fixture, failed = false) {
  const { panel, xhr } = pending;
  const detail = { elt: panel, xhr, target: panel, failed, shouldSwap: !failed };
  const event = emit(panel, "htmx:beforeSwap", detail);
  if (detail.shouldSwap && !event.defaultPrevented) {
    panel.textContent = fixture;
    emit(panel, "htmx:afterSwap", detail);
  }
  emit(panel, "htmx:afterRequest", detail);
}

function element(host, tag, attrs) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
  return host.appendChild(node);
}

function dashboard(id) {
  const win = element(document.body, "div", { id: "window-body-" + id, "data-gb-window-app": "analytics" });
  const root = element(win, "div", { "data-gb-app": "analytics" });
  const select = element(root, "select", { "data-analytics-range": "" });
  select.value = "24h";
  const refresh = element(root, "button", { "data-analytics-refresh": "" });
  const cards = ["line", "area"].map((type) => {
    const card = element(root, "div", { class: "chart-panel" });
    const panel = element(card, "div", { "data-period-panel": "", "data-chart-type": type });
    const status = element(card, "p", { "data-period-status": "", role: "status" });
    const retry = element(card, "button", { "data-period-retry": "", hidden: "" });
    return { panel, status, retry };
  });
  const untouched = element(root, "div", { "hx-get": "/unrelated" });
  return { root, select, refresh, cards, untouched };
}

const first = dashboard("analytics");
const second = dashboard("analytics-2");
const sandbox = {
  document,
  location: { href: "https://example.invalid" },
  addEventListener(type, fn) {
    if (!listeners.has(type)) listeners.set(type, []);
    listeners.get(type).push(fn);
  },
  history: {
    state: null,
    replaceState(state) { this.state = state; entries[entries.length - 1] = state; },
    pushState(state) { this.state = state; entries.push(state); },
  },
  htmx: { process() {}, trigger(panel, event) {
    assert.equal(event, "analytics-refresh");
    request(panel);
  } },
};
sandbox.window = sandbox;
vm.createContext(sandbox);
function load(file) {
  const filename = path.resolve(__dirname, "../analytics/", file);
  vm.runInContext(fs.readFileSync(filename, "utf8"), sandbox, { filename });
}
load("analytics-brush-history.js");
sandbox.GBBrushHistory.wire(() => {});
load("analytics-periods.js");
assert.equal(requests.length, 4, "each window requests its two panels at mount");
assert(requests.every((item) => item.range === "24h"));
sandbox.GBAnalyticsPeriods.mount();
assert.equal(requests.length, 4, "reprocessing does not duplicate initial requests");

requests.forEach((item) => finish(item, "Fixture 24h"));
first.select.value = "1h";
emit(first.select, "change", {});
const recent = requests.slice(-2);
assert.equal(requests.length, 6);
assert(recent.every((item) => item.range === "1h"));
assert.equal(second.select.value, "24h");
first.select.value = "30d";
emit(first.select, "change", {});
assert.equal(requests.length, 8);
const monthly = requests.slice(-2);
assert(monthly.every((item) => item.range === "30d"));
monthly.forEach((item) => finish(item, "Fixture 30d"));
recent.forEach((item) => finish(item, "Outdated Fixture 1h"));
assert.equal(first.cards[0].panel.textContent, "Fixture 30d");
assert.equal(first.cards[0].status.textContent, "Showing Last 30 Days data.");

emit(first.refresh, "click", {});
assert.equal(requests.length, 10, "manual refresh requests each series once");
assert(requests.slice(-2).every((item) => item.range === "30d"));
finish(requests[8], "", true);
assert.equal(first.cards[0].panel.textContent, "Fixture 30d", "failure retains the previous data");
assert.equal(first.cards[0].status.textContent, "Refresh failed. Showing Last 30 Days data.");
assert.equal(first.cards[0].retry.hidden, false);
emit(first.cards[0].retry, "click", {});
assert.equal(requests.length, 11, "retry refreshes only the affected series");
finish(requests[10], "Empty 30d");
assert.equal(first.cards[0].retry.hidden, true);
const poll = request(first.cards[0].panel);
assert.equal(poll.range, "30d", "poll reads the selected range after an empty success");

for (const back of listeners.get("popstate")) back({ state: entries[0] });
assert.equal(first.select.value, "1h");
assert.equal(second.select.value, "24h");
assert.deepEqual(requests.slice(-2).map((item) => item.range), ["1h", "1h"]);
for (const forward of listeners.get("popstate")) forward({ state: entries[1] });
assert.equal(first.select.value, "30d");
assert(requests.every((item) => item.panel !== first.untouched && item.panel !== second.untouched));

/* The page must keep the controller wired: one refresh event per panel, the
 * scoped period on every read, and the status/retry region under each chart. */
const page = fs.readFileSync(path.join(__dirname, "../analytics/analytics.html"), "utf8");
const panels = page.match(/data-period-panel/g) || [];
assert.equal(panels.length, 2, "both timeseries charts participate");
assert.equal((page.match(/hx-trigger="analytics-refresh, every 60s"/g) || []).length, 2);
assert.equal((page.match(/hx-sync="this:replace"/g) || []).length, 2);
assert.equal((page.match(/data-period-status/g) || []).length, 2);
assert.equal((page.match(/data-period-retry/g) || []).length, 2);
assert.ok(/data-analytics-range/.test(page), "the selector is scoped");
assert.ok(/data-analytics-refresh/.test(page), "the refresh button uses the named event");
assert.ok(page.indexOf("analytics-periods.js") > page.indexOf("analytics-brush-history.js"),
  "the controller loads after history so mount can restore the saved period");
assert.ok(!/data-period-panel[\s\S]{0,300}?hx-trigger="load/.test(page),
  "the period charts no longer fire an unscoped plain load");

const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const keys = [
  "analytics-period-label",
  "analytics-period-showing",
  "analytics-period-failed-previous",
  "analytics-period-failed",
  "analytics-period-empty",
  "analytics-brush-records-reduce-range",
];
for (const locale of locales) {
  const catalog = fs.readFileSync(
    path.resolve(__dirname, "../../../../botlib/locales", locale, "analytics.ftl"), "utf8");
  for (const key of keys) {
    assert.ok(new RegExp("^" + key + " = .+", "m").test(catalog),
      locale + " catalogs " + key);
  }
}
const ptBR = fs.readFileSync(
  path.resolve(__dirname, "../../../../botlib/locales/pt-BR/analytics.ftl"), "utf8");
assert.ok(/analytics-period-showing = Dados exibidos: \{ \$period \}\./.test(ptBR),
  "pt-BR keeps a long label around the period placeholder");

console.log("issue 4093 period refresh: " + requests.length + " requests, all guards passed");
