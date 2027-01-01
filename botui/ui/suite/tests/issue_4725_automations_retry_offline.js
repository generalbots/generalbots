#!/usr/bin/env node
"use strict";

/* #4725 — targeted retry endpoint/UI and inactive Automations fixture contract.
 * Offline only: no browser, database, network, VM or model call.
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const api = read("botserver/crates/botautomation/src/api.rs");
const engine = read("botserver/crates/botautomation/src/engine/mod.rs");
for (const marker of [
  "pub async fn retry_run(",
  ".route(\"/api/automations/runs/:id/retry\", post(retry_run))",
  "assert_owned_run_for_user",
  "assert_owned_run(",
  "parent_run_id.eq(run_id)",
  "for_update()",
  "targeted_retry_plan(&parent)",
  "\"idempotent\": true",
  "Only failed or timed-out runs can retry a failed step",
  "execute_targeted_retry",
]) {
  assert.ok(api.includes(marker), "retry endpoint is missing " + marker);
}
for (const marker of [
  "pub async fn execute_targeted_retry",
  "pub targeted_retry: bool",
  "!ctx.targeted_retry",
  "targeted_retry: true",
]) {
  assert.ok(engine.includes(marker), "targeted retry engine is missing " + marker);
}
assert.ok(!api.includes("unwrap_or_else(|_| unreachable!("));
assert.ok(
  /parent\.status != engine::STATUS_FAILED && parent\.status != engine::STATUS_TIMEOUT/.test(api),
  "retry rejects runs that are not failed or timed out"
);
assert.ok(
  api.includes("failed_step_ids") && api.includes("targeted_retry_plan"),
  "retry keeps only failed step ids"
);

const fixture = read("botserver/crates/botsampledata/src/fixtures/automations.rs");
for (const marker of [
  "enabled = FALSE",
  "FALSE, 900",
  "next_run_at",
  "delivery_status",
  "no outbound message is sent",
  "agent_schedules",
  "agent_runs",
  "agent_spans",
  "ON CONFLICT (id) DO NOTHING",
  "PLANNED_ROWS: usize = 14",
  "schedule-local-webhook",
  "run-local-webhook",
  "webhook",
  "simulated",
  "non_email_delivery_outcome",
]) {
  assert.ok(fixture.includes(marker), "automations fixture misses " + marker);
}
for (const forbidden of ["reqwest", "http://", "https://", "smtp", "Command::new", "Uuid::new_v4"]) {
  assert.ok(!fixture.includes(forbidden), "automations fixture must stay local/deterministic: " + forbidden);
}
const boot = read("botserver/crates/botsampledata/src/seed_all_apps/count.rs");
const branch = read("botserver/crates/botsampledata/src/branch/common/automations.rs");
assert.ok(boot.includes("(\"automations\", seed_automations)"));
assert.ok(branch.includes("crate::fixtures::automations::seed"));
assert.ok(branch.includes("record("));
const inventory = read("botserver/crates/botsampledata/src/branch/inventory.rs");
const layers = read("botserver/crates/botsampledata/src/branch/layers.rs");
assert.ok(/name: "automations"[\s\S]*planned_rows: 14/.test(inventory));
assert.ok(layers.includes('layer!("automations", Common, "automations"'));
assert.ok(!layers.includes('layer!("automations", Blocked'));
const manifest = read("security/assurance/suite-data-scope.toml");
assert.ok(manifest.includes("[fixture.evidence.automations]"));
assert.ok(manifest.includes("tracking_issue = 4725"));
const contract = read("issues/app-contracts/apps.toml");
const appBlock = contract.slice(contract.indexOf("[app.automations]"), contract.indexOf("[app.banking]"));
assert.ok(appBlock.includes('qa_fixture = "authored"'));
assert.ok(appBlock.includes("qa_fixture_issue = 4725"));

const stateSource = read("botui/ui/suite/automations/automations-state.js");
const runsSource = read("botui/ui/suite/automations/automations-runs.js");

const panel = { hidden: true, innerHTML: "", querySelector() { return null; } };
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
vm.runInNewContext(stateSource, ctx, { filename: "automations-state.js" });
vm.runInNewContext(`
  AutoState.schedules = [{ id: "sched-1", title: "Weekly review" }];
  AutoState.runs = {
    "sched-1": [{
      id: "run-failed",
      schedule_id: "sched-1",
      status: "failed",
      trigger_kind: "manual",
      started_at: "2026-12-31T23:42:10Z",
      finished_at: "2026-12-31T23:42:12Z",
      error: "Sample fixture: planned failure",
      plan: [
        { id: "step-1", name: "Collect updates", kind: "llm" },
        { id: "step-2", name: "Compose digest", kind: "llm" }
      ],
      steps: [
        { id: "step-1", name: "Collect updates", kind: "llm", ok: true },
        { id: "step-2", name: "Compose digest", kind: "llm", ok: false, error: "Sample fixture: planned failure" }
      ]
    }, {
      id: "run-done",
      schedule_id: "sched-1",
      status: "completed",
      trigger_kind: "schedule",
      plan: [{ id: "step-1", name: "Done", kind: "llm" }],
      steps: [{ id: "step-1", name: "Done", kind: "llm", ok: true }]
    }]
  };
`, ctx, { filename: "automations-state-fixture.js" });
vm.runInNewContext(runsSource, ctx, { filename: "automations-runs.js" });

ctx.GBAutoRuns.show("run-failed", { preview: false });
assert.ok(/data-auto-run-retry="1"/.test(panel.innerHTML), "failed run renders retry button");
assert.ok(
  /data-auto-run-retry="1" title=/.test(panel.innerHTML),
  "failed run retry button is enabled"
);
assert.ok(panel.innerHTML.includes("Only the failed step runs again"));
assert.ok(panel.innerHTML.includes("Sample fixture: planned failure"));

const calls = [];
let resolveCall;
ctx.autoApi = (url, options) => {
  calls.push({ url, options });
  return new Promise((resolve) => { resolveCall = resolve; });
};
const first = ctx.GBAutoRuns.retry("run-failed");
const duplicate = ctx.GBAutoRuns.retry("run-failed");
assert.equal(calls.length, 1, "a second click while in flight does not repeat the request");
assert.equal(calls[0].url, "/api/automations/runs/run-failed/retry");
assert.equal(calls[0].options.method, "POST");
resolveCall({ idempotent: true, run_id: "retry-child" });
Promise.all([first, duplicate]).then(() => {
  assert.equal(calls.length, 1);
  assert.ok(panel.innerHTML.includes("A retry is already running."));

  ctx.GBAutoRuns.show("run-done", { preview: false });
  assert.ok(
    panel.innerHTML.includes('data-auto-run-retry="1" disabled aria-disabled="true"'),
    "completed run keeps the disabled retry control"
  );
  assert.ok(panel.innerHTML.includes("automations-retry-unsupported") ||
    panel.innerHTML.includes("Targeted retry is not available for this run"),
    "completed run explains why retry is unavailable");

  ctx.GBAutoRuns.show("run-failed", { preview: false });
  ctx.autoApi = () => Promise.reject(Object.assign(new Error("forbidden"), { status: 403 }));
  return ctx.GBAutoRuns.retry("run-failed");
}).then(() => {
  assert.ok(
    panel.innerHTML.includes("You do not have permission to retry this run."),
    "permission-denied retry response is localized"
  );

  const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  for (const locale of locales) {
    const catalog = read(`botlib/locales/${locale}/ui-productivity.ftl`);
    for (const key of [
      "automations-retry-hint",
      "automations-retry-started",
      "automations-retry-failed",
      "automations-retry-denied",
      "automations-retry-not-failed",
      "automations-permission-denied",
      "automations-not-found",
    ]) {
      assert.ok(new RegExp(`^${key}\\s*=`, "m").test(catalog), `${locale} misses ${key}`);
    }
  }
  console.log("issue 4725 automations targeted retry and fixture: PASS");
}).catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
