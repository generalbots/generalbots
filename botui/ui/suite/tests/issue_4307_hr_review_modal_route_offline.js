#!/usr/bin/env node
"use strict";
/*
 * #4307 — offline regression for the HR review-cycle entry point.
 * Verifies the shared GBModal script is loaded before HR modules, the guarded
 * prompt reports failures instead of throwing ReferenceError, and starting a
 * cycle posts the reviewed dates to /api/hr/review-cycles (GET+POST route).
 * Run: node botui/ui/suite/tests/issue_4307_hr_review_modal_route_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const recruitmentSource = read("botui/ui/suite/hr/modules/04_recruitment.js");
const html = read("botui/ui/suite/hr/hr.html");
const routes = read("botserver/crates/bothr/src/routes.rs");
const handlers = read("botserver/crates/bothr/src/handlers.rs");

function checkSourceContract() {
  const modalAt = html.indexOf('<script src="/suite/js/gb-modal.js?v=5"></script>');
  assert.ok(modalAt >= 0, "HR loads the shared GBModal script");
  assert.ok(modalAt < html.indexOf("02_employees_shell.js"), "GBModal loads before HR shell");
  assert.ok(modalAt < html.indexOf("04_recruitment.js?v=6"), "GBModal loads before recruitment");
  assert.ok(html.includes("04_recruitment.js?v=6"), "recruitment module is cache-busted");
  assert.ok(!recruitmentSource.includes("GBModal.prompt(reviewCyclePromptLabel()"),
    "review start does not rely on an undeclared GBModal global");
  assert.ok(recruitmentSource.includes("typeof window.GBModal.prompt !== 'function'"),
    "recruitment checks the shared modal");
  assert.ok(routes.includes(".route(\"/api/hr/review-cycles\", get(handlers::list_review_cycles).post(handlers::start_review_cycle))"),
    "review cycles route accepts GET and POST");
  assert.ok(handlers.includes("pub async fn list_review_cycles(headers: HeaderMap)"),
    "GET handler exists");
  assert.ok(handlers.includes("FROM hr_review_cycles WHERE branch_id = $1"),
    "cycle listing is tenant scoped");
}

function loadModule(modal) {
  const calls = { prompts: [], fetches: [], feedback: [], rosterReloads: 0, performance: 0 };
  const app = {
    fetchApi: async (url, options) => { calls.fetches.push([url, options]); return {}; },
    esc: (value) => String(value == null ? "" : value),
    escAttr: (value) => String(value == null ? "" : value),
    createModal: () => ({ overlay: {}, close() {} }),
    showFeedback: (message, type) => calls.feedback.push([message, type]),
    loadStats: () => {},
    loadTraining: async () => {},
    loadPayroll: () => {},
    reviewCycleDraft: () => ({
      name: "Q4 2026 review",
      startDate: "2026-10-01",
      endDate: "2026-12-31",
    }),
    reviewCyclePromptLabel: () => "Review cycle name:",
    reviewCycleStartedMessage: () => "Review cycle started.",
    reviewCycleStartFailedMessage: () => "Could not start review cycle.",
    loadPerformance: async () => { calls.performance += 1; },
    loadReviewRoster: async () => { calls.rosterReloads += 1; },
  };
  const sandbox = {
    console, Promise, setTimeout, clearTimeout, Date, Math, JSON, String, Object, Array, RegExp, Number, isFinite,
    __gbHr: app,
    gbT: (key, fallback) => fallback,
    document: { getElementById: () => null, querySelectorAll: () => [] },
  };
  if (modal !== undefined) sandbox.GBModal = modal;
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(recruitmentSource, sandbox, { filename: "04_recruitment.js" });
  return { app, calls };
}

async function testStartReviewUsesSharedPrompt() {
  let promptArgs = null;
  let completion = Promise.resolve();
  const modal = {
    prompt(message, defaultValue, onOk) {
      promptArgs = [message, defaultValue];
      completion = Promise.resolve(onOk("Q4 2026 review"));
      return completion;
    },
  };
  const { app, calls } = loadModule(modal);
  app.startReview();
  await completion;
  await new Promise((resolve) => setImmediate(resolve));

  assert.deepStrictEqual(promptArgs, ["Review cycle name:", "Q4 2026 review"]);
  assert.strictEqual(calls.fetches.length, 1);
  const [url, options] = calls.fetches[0];
  assert.strictEqual(url, "/review-cycles");
  assert.strictEqual(options.method, "POST");
  assert.strictEqual(options.headers["Content-Type"], "application/json");
  assert.deepStrictEqual(JSON.parse(options.body), {
    name: "Q4 2026 review",
    start_date: "2026-10-01",
    end_date: "2026-12-31",
  });
  assert.strictEqual(calls.performance, 1);
  assert.strictEqual(calls.rosterReloads, 1);
  assert.deepStrictEqual(calls.feedback, [["Review cycle started.", "success"]]);
}

async function testMissingModalReportsInsteadOfThrowing() {
  const guard = loadModule(undefined);
  assert.doesNotThrow(() => guard.app.startReview());
  assert.deepStrictEqual(guard.calls.feedback, [["Could not start review cycle.", "error"]]);
  assert.strictEqual(guard.calls.fetches.length, 0);

  assert.doesNotThrow(() => guard.app.addCourse());
  assert.deepStrictEqual(guard.calls.feedback[1], ["Failed to add course", "error"]);
}

(async () => {
  checkSourceContract();
  await testStartReviewUsesSharedPrompt();
  await testMissingModalReportsInsteadOfThrowing();
  console.log("issue_4307_hr_review_modal_route_offline: ok");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
