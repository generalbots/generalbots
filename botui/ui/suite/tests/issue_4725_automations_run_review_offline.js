#!/usr/bin/env node
"use strict";

/*
 * #4725 — Automations run history must find the lexical `const AutoState`
 * declared by automations-state.js. Reading only `window.AutoState` made every
 * Inspect click report "This run is no longer available".
 * Run: node botui/ui/suite/tests/issue_4725_automations_run_review_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const state = read("botui/ui/suite/automations/automations-state.js");
const runs = read("botui/ui/suite/automations/automations-runs.js");

const panel = {
  hidden: true,
  innerHTML: "",
  querySelector() { return null; },
};
const ctx = {
  console,
  window: null,
  document: {
    readyState: "complete",
    hidden: false,
    documentElement: { lang: "en" },
    activeElement: null,
    addEventListener() {},
    getElementById(id) { return id === "auto-run-inspector" ? panel : null; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
  },
  sessionStorage: { getItem() { return ""; }, setItem() {}, removeItem() {} },
  setInterval() { return 1; },
  clearInterval() {},
  setTimeout,
  clearTimeout,
  Date,
  Promise,
};
ctx.window = ctx;
vm.runInNewContext(state, ctx, { filename: "automations-state.js" });
vm.runInNewContext(`
  AutoState.schedules = [{ id: "sched-1", title: "Weekly review" }];
  AutoState.runs = {
    "sched-1": [{
      id: "run-1",
      schedule_id: "sched-1",
      status: "failed",
      trigger_kind: "manual",
      started_at: "2026-12-31T23:42:10Z",
      finished_at: "2026-12-31T23:42:12Z",
      error: "LLM not wired for automations",
      plan: [{ id: "step-1", name: "Execute goal", kind: "llm" }],
      steps: [{ id: "step-1", name: "Execute goal", kind: "llm", ok: false, error: "LLM not wired for automations" }]
    }]
  };
`, ctx, { filename: "automations-state-fixture.js" });
vm.runInNewContext(runs, ctx, { filename: "automations-runs.js" });

assert.strictEqual(ctx.window.AutoState, undefined, "AutoState stays a lexical global, not a window property");
ctx.GBAutoRuns.show("run-1", { preview: false });
assert.strictEqual(panel.hidden, false, "run inspector opens for the selected run");
assert.ok(panel.innerHTML.includes("Weekly review"), "inspector shows the schedule title");
assert.ok(panel.innerHTML.includes("Execute goal"), "inspector shows the failed plan step");
assert.ok(!panel.innerHTML.includes("no longer available"), "inspector does not claim the run is unavailable");

console.log("issue 4725 Automations run review: PASS");
