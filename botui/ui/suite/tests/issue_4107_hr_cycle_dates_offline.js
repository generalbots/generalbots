#!/usr/bin/env node
"use strict";

/*
 * #4107 — starting a quarterly review must send the reviewed date boundaries,
 * not leave them to the server's "today" fallback. #4096's suggestion is the
 * same draft, so this also pins Q1..Q4 and the fiscal-year boundary.
 *
 * Loads the shipped HR state and recruitment modules in a Node vm with a
 * fixed clock and a prompt stub. No browser, server, database or network.
 *
 * Run: node botui/ui/suite/tests/issue_4107_hr_cycle_dates_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const MODULES = path.resolve(__dirname, "../hr/modules");

function boot(now, timeZone) {
  const requests = [];
  const prompts = [];
  const elements = {};
  const document = {
    cookie: "",
    getElementById(id) {
      return elements[id] || (elements[id] = {
        id,
        style: {},
        classList: { add() {}, remove() {}, toggle() {}, contains() { return false; } },
        addEventListener() {},
        appendChild() {},
        querySelector() { return null; },
        textContent: "",
        hidden: true,
      });
    },
    createElement(tag) {
      return {
        tagName: String(tag).toUpperCase(),
        style: {},
        classList: { add() {}, remove() {} },
        addEventListener() {},
        appendChild() {},
        textContent: "",
        click() {},
        remove() {},
      };
    },
    body: { appendChild() {} },
    querySelector() { return null; },
    addEventListener() {},
  };
  const window = {
    __gbHr: null,
    localStorage: { getItem() { return null; }, setItem() {} },
    location: { href: "http://localhost/suite/desktop.html" },
    gbT(key, fallback) { return fallback; },
  };
  const sandbox = {
    window,
    document,
    console,
    Date,
    Intl,
    JSON,
    Object,
    Array,
    String,
    Number,
    Math,
    RegExp,
    Promise,
    setTimeout,
    clearTimeout,
    fetch() { throw new Error("network is forbidden in this test"); },
    GBModal: {
      prompt(label, value, callback) {
        prompts.push({ label, value });
        callback(value);
      },
    },
  };
  window.__gbHr = sandbox;
  sandbox.cycleNow = () => new Date(now);
  sandbox.cycleSettings = { timeZone };
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(path.join(MODULES, "01_state_utils.js"), "utf8"), sandbox);
  // The shipped state module owns fetch/feedback; replace them with inert stubs
  // before the recruitment module captures them.
  sandbox.fetchApi = async function (url, options) {
    requests.push([url, JSON.parse((options && options.body) || "{}")]);
  };
  sandbox.showFeedback = function () {};
  sandbox.loadStats = function () {};
  sandbox.loadTraining = function () {};
  sandbox.loadPayroll = function () {};
  sandbox.loadPerformance = async function () {};
  vm.runInContext(fs.readFileSync(path.join(MODULES, "04_recruitment.js"), "utf8"), sandbox);
  return { app: sandbox, requests, prompts };
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

(async () => {
  const quarters = [
    [Date.UTC(2026, 0, 15, 12), "Q1 2026 review", "2026-01-01", "2026-03-31"],
    [Date.UTC(2026, 3, 15, 12), "Q2 2026 review", "2026-04-01", "2026-06-30"],
    [Date.UTC(2026, 6, 15, 12), "Q3 2026 review", "2026-07-01", "2026-09-30"],
    [Date.UTC(2026, 11, 15, 12), "Q4 2026 review", "2026-10-01", "2026-12-31"],
  ];
  for (const [now, name, start, end] of quarters) {
    const run = boot(now, "UTC");
    run.app.startReview();
    await flush();
    assert.strictEqual(run.prompts.length, 1, name + ": one name prompt");
    assert.strictEqual(run.prompts[0].value, name, name + ": suggested title");
    assert.deepStrictEqual(run.requests[0], [
      "/review-cycles",
      { name, start_date: start, end_date: end },
    ], name + ": reviewed boundaries are sent");
  }

  // 00:30 UTC on 1 Jan is still 31 Dec in São Paulo; the draft stays Q4 2026.
  const boundary = boot(Date.UTC(2027, 0, 1, 0, 30), "America/Sao_Paulo");
  boundary.app.startReview();
  await flush();
  assert.strictEqual(boundary.prompts[0].value, "Q4 2026 review");
  assert.deepStrictEqual(boundary.requests[0][1], {
    name: "Q4 2026 review",
    start_date: "2026-10-01",
    end_date: "2026-12-31",
  });

  console.log("issue 4107 HR cycle dates: 5 scenarios passed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
