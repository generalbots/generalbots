#!/usr/bin/env node
"use strict";

/*
 * #3967 — an invalid custom cron left the previous schedule preview and a
 * pending debounce alive; a late response could paint dates for another draft
 * or timezone.
 *
 * Boots the shipped automations-state.js with a tiny DOM, deterministic timers
 * and deferred preview responses. No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3967_automations_cron_preview_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const MODULE = path.join(SUITE, "automations", "automations-state.js");
let passed = 0;

function check(cond, label) {
  assert.ok(cond, label);
  passed += 1;
}

function flush(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 20); i += 1) chain = chain.then(() => Promise.resolve());
  return chain;
}

function makeEl(id) {
  const listeners = {};
  const classes = new Set();
  return {
    id: id,
    value: "",
    textContent: "",
    _innerHTML: "",
    get innerHTML() { return this._innerHTML; },
    set innerHTML(v) { this._innerHTML = String(v || ""); this.children = []; },
    hidden: false,
    disabled: false,
    checked: false,
    options: [],
    children: [],
    dataset: {},
    style: {},
    className: "",
    classList: {
      add: (name) => classes.add(name),
      remove: (name) => classes.delete(name),
      toggle: (name, on) => { if (on === undefined) { if (classes.has(name)) classes.delete(name); else classes.add(name); } else if (on) classes.add(name); else classes.delete(name); },
      contains: (name) => classes.has(name),
    },
    addEventListener: (type, fn) => { (listeners[type] || (listeners[type] = [])).push(fn); },
    dispatch: function (type) { (listeners[type] || []).forEach((fn) => fn.call(this, { type: type, target: this, preventDefault() {} })); },
    appendChild: function (child) {
      this.children.push(child);
      if (child && (this.tagName === "SELECT")) this.options.push(child);
      return child;
    },
    reset: function () { this.resetCalled = true; },
    focus: function () {},
    querySelector: () => null,
    querySelectorAll: () => [],
  };
}

function boot() {
  const ids = {};
  [
    "auto-f-preset", "auto-f-cron", "auto-f-title", "auto-f-goal", "auto-f-every", "auto-f-minute",
    "auto-f-time", "auto-f-weekday", "auto-f-monthday", "auto-f-month", "auto-f-tz",
    "auto-cron-preview", "auto-cron-error", "auto-next-runs", "auto-next-runs-tz", "auto-save",
    "auto-f-runtime-preset", "auto-f-runtime", "auto-modal", "auto-form", "auto-modal-title",
    "auto-delete", "auto-f-email", "auto-f-sms", "auto-cron-field", "auto-preset-fields",
  ].forEach((id) => { ids[id] = makeEl(id); });
  ids["auto-f-preset"].value = "custom";
  ids["auto-f-title"].value = "Nightly audit";
  ids["auto-f-goal"].value = "Audit the ledger";
  ids["auto-f-time"].value = "09:00";
  ids["auto-f-tz"].value = "UTC";
  const document = {
    readyState: "complete",
    documentElement: { lang: "en" },
    getElementById: (id) => ids[id] || null,
    querySelectorAll: () => [],
    querySelector: () => null,
    createElement: (tag) => { const el = makeEl(tag); el.tagName = String(tag).toUpperCase(); return el; },
    addEventListener: () => {},
    dispatchEvent: () => {},
  };
  const timers = [];
  const requests = [];
  const sandbox = {
    console: console,
    document: document,
    Promise: Promise,
    JSON: JSON,
    Math: Math,
    Date: Date,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    RegExp: RegExp,
    setTimeout: (fn) => { timers.push({ fn: fn, cancelled: false }); return timers.length - 1; },
    clearTimeout: (id) => { if (timers[id]) timers[id].cancelled = true; },
    setInterval: () => 1,
    clearInterval: () => {},
    localStorage: { getItem: () => null, setItem: () => {} },
    sessionStorage: { getItem: () => null, setItem: () => {} },
    Intl: {
      DateTimeFormat: function (locale, opts) {
        if (!opts) return { resolvedOptions: () => ({ timeZone: "UTC" }) };
        return {
          format: (date) => (opts.timeZone || "UTC") + "@" + date.toISOString(),
        };
      },
    },
    fetch: (url, options) => {
      const rec = { url: url, options: options || {}, body: options && options.body ? JSON.parse(options.body) : null };
      rec.promise = new Promise((resolve, reject) => {
        rec.resolve = (body) => resolve({ ok: true, status: 200, json: () => Promise.resolve(body) });
        rec.reject = (error) => reject(error);
      });
      requests.push(rec);
      return rec.promise;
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
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(MODULE, "utf8"), sandbox, { filename: "automations-state.js" });
  function runTimers() {
    const snapshot = timers.slice();
    timers.length = 0;
    snapshot.forEach((timer) => { if (!timer.cancelled) timer.fn(); });
  }
  return { sandbox, ids, requests, runTimers };
}

function nextTexts(ids) {
  const next = ids["auto-next-runs"];
  return next.children.map((child) => child.textContent);
}

function setCron(ctx, value) {
  ctx.ids["auto-f-preset"].value = "custom";
  ctx.ids["auto-f-cron"].value = value;
  ctx.sandbox.updateCronPreview();
}

async function main() {
  const ctx = boot();
  const ids = ctx.ids;

  // Rapid valid -> invalid before dispatch: no old preview and no request.
  setCron(ctx, "0 9 * * *");
  ctx.runTimers();
  check(ctx.requests.length === 1, "valid custom cron schedules one preview request");
  ctx.requests[0].resolve({ next_runs: ["2026-12-14T09:00:00Z", "2026-12-15T09:00:00Z"] });
  await flush();
  check(nextTexts(ids).length === 2 && /UTC@2026-12-14T09:00:00\.000Z/.test(nextTexts(ids)[0]),
    "the valid preview shows UTC dates");
  check(ids["auto-next-runs-tz"].textContent === "Timezone: UTC", "the preview names the displayed timezone");

  setCron(ctx, "x");
  check(ids["auto-cron-error"].textContent.length > 0, "the invalid cron explains the failure inline");
  check(ids["auto-next-runs"].children.length === 0, "invalid input clears the previous next runs");
  check(ids["auto-next-runs-tz"].textContent === "", "invalid input clears the timezone label");
  ctx.runTimers();
  await flush();
  check(ctx.requests.length === 1, "an invalid draft never dispatches a preview");

  // A valid request dispatched before the invalid edit can still answer late.
  setCron(ctx, "0 9 * * *");
  ctx.runTimers();
  const staleBeforeInvalid = ctx.requests[1];
  setCron(ctx, "x");
  staleBeforeInvalid.resolve({ next_runs: ["2026-12-14T09:00:00Z"] });
  await flush();
  check(ids["auto-next-runs"].children.length === 0, "a late answer after an invalid edit cannot repaint dates");
  check(ids["auto-cron-error"].textContent.length > 0, "the invalid message remains after the late answer");

  // Valid -> different valid, responses in reverse order.
  setCron(ctx, "0 9 * * *");
  ctx.runTimers();
  const firstValid = ctx.requests[2];
  setCron(ctx, "0 10 * * *");
  ctx.runTimers();
  const secondValid = ctx.requests[3];
  secondValid.resolve({ next_runs: ["2026-12-15T10:00:00Z"] });
  await flush();
  firstValid.resolve({ next_runs: ["2026-12-14T09:00:00Z", "2026-12-15T09:00:00Z"] });
  await flush();
  check(nextTexts(ids).length === 1 && /UTC@2026-12-15T10:00:00\.000Z/.test(nextTexts(ids)[0]),
    "only the latest expression response paints dates");

  // Timezone switch with two requests in flight.
  setCron(ctx, "0 9 * * *");
  ids["auto-f-tz"].value = "UTC";
  ctx.sandbox.updateCronPreview();
  ctx.runTimers();
  const utcRequest = ctx.requests[4];
  ids["auto-f-tz"].value = "America/Sao_Paulo";
  ctx.sandbox.updateCronPreview();
  ctx.runTimers();
  const saoRequest = ctx.requests[5];
  saoRequest.resolve({ next_runs: ["2026-12-15T09:00:00Z"] });
  await flush();
  check(ids["auto-next-runs-tz"].textContent === "Timezone: America/Sao_Paulo",
    "the timezone beside Next runs follows the latest selection");
  check(nextTexts(ids).length === 1 && /America\/Sao_Paulo@2026-12-15T09:00:00\.000Z/.test(nextTexts(ids)[0]),
    "the latest timezone formats the latest response");
  utcRequest.resolve({ next_runs: ["2026-12-14T09:00:00Z"] });
  await flush();
  check(nextTexts(ids).length === 1 && /America\/Sao_Paulo@/.test(nextTexts(ids)[0]),
    "the older timezone response cannot overwrite the newer preview");

  // Close and reopen a different draft while the first request is in flight.
  ctx.sandbox.openScheduleModal("draft-a");
  ctx.runTimers();
  const draftARequest = ctx.requests[ctx.requests.length - 1];
  check(draftARequest.url === "/api/automations/preview", "opening a draft asks only for a preview");
  ctx.sandbox.closeScheduleModal();
  ctx.sandbox.openScheduleModal("draft-b");
  ctx.runTimers();
  const draftBRequest = ctx.requests[ctx.requests.length - 1];
  draftARequest.resolve({ next_runs: ["2026-12-14T09:00:00Z"] });
  await flush();
  check(ids["auto-next-runs"].children.length === 0, "the closed draft response cannot paint the new draft");
  draftBRequest.resolve({ next_runs: ["2026-12-16T09:00:00Z"] });
  await flush();
  check(nextTexts(ids).length === 1 && /2026-12-16/.test(nextTexts(ids)[0]),
    "the current draft paints its own preview after an older response");

  check(ctx.requests.every((req) => req.url === "/api/automations/preview"),
    "previewing never executes or creates a schedule");
  check(ctx.requests.every((req) => req.body && typeof req.body.cron_expr === "string" && req.body.count === 3),
    "every preview request carries a cron snapshot and count");
  check(ids["auto-save"].disabled === false, "the save action stays tied to the valid draft");

  console.log("issue_3967_automations_cron_preview: " + passed + " checks passed");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
