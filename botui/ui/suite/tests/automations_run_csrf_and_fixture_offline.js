#!/usr/bin/env node
"use strict";
/* #4725 — Automations Run now recovers from a stale shared-session CSRF nonce
 * through the suite fetch interceptor, sends the CSRF header on its own API
 * helper, and the deterministic sample fixture stays wired through both seed
 * paths without any outbound/paid effect.
 */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

async function csrfRetryCalls(pathname, options = {}) {
  const calls = [];
  let nonce = "stale";
  const auth = { user_id: "alice", organization_id: "sample" };
  const gb = {
    getCsrfToken: () => nonce,
    isPublicEndpoint: () => false,
    isSameOrigin: (url) => new URL(url).origin === "https://example.test",
    buildAuthHeaders: (headers) => headers.set("X-CSRF-Token", nonce),
  };
  const window = {
    setTimeout: (callback) => { nonce = "fresh"; callback(); },
    location: new URL("https://example.test/suite"),
    GBSession: { auth, isAuthenticated: () => true },
    GBSecurity: gb,
    async fetch(url, init) {
      calls.push({ url, init });
      if (url === "/api/auth/me") {
        if (options.changed) window.GBSession.auth = null;
        nonce = "fresh";
        return Response.json({ id: "alice", organization_id: "sample" });
      }
      if (calls.length > 1) {
        assert.equal(init.headers.get("X-CSRF-Token"), "fresh", "retry uses the refreshed nonce");
        assert.equal(init.body, "{}", "retry preserves the Run now body");
      }
      if (options.success && calls.length > 1) {
        return Response.json({ run_id: "run-1" });
      }
      return Response.json({
        error: options.error || "csrf_validation_failed",
        message: "CSRF token invalid",
      }, { status: 403 });
    },
  };
  const document = { __gb_mod_security_bootstrap: { s: {}, GBSecurity: gb } };
  vm.runInNewContext(read("botui/ui/suite/js/security-bootstrap/02_interceptors.js"), {
    window, document, Headers, Request, URL, gbLog: { debug() {} },
  });
  gb.initFetchInterceptor();
  const result = await window.fetch(pathname, { method: "POST", body: "{}" });
  return { calls: calls.length, status: result.status };
}

(async () => {
  const interceptor = read("botui/ui/suite/js/security-bootstrap/02_interceptors.js");
  assert.match(interceptor, /sessionWritePath[\s\S]*automations|automations[\s\S]*conversation-autotasks/,
    "sessionWritePath covers Automations writes");

  const runNow = await csrfRetryCalls("/api/automations/schedules/sched-1/run", { success: true });
  assert.equal(runNow.calls, 3, "Run now refreshes CSRF once and retries once");
  assert.equal(runNow.status, 200, "Run now retry succeeds");

  const retry = await csrfRetryCalls("/api/automations/runs/run-1/retry", { success: true });
  assert.equal(retry.calls, 3, "Targeted retry recovers from a stale nonce too");
  assert.equal(retry.status, 200);

  const denied = await csrfRetryCalls("/api/automations/schedules/sched-1/run", {
    error: "access_denied",
  });
  assert.equal(denied.calls, 1, "a permission 403 is not retried");
  assert.equal(denied.status, 403);

  const changed = await csrfRetryCalls("/api/automations/schedules/sched-1/run", {
    changed: true,
  });
  assert.equal(changed.calls, 2, "a session owner change stops before resending");
  assert.equal(changed.status, 403);

  const jobCancel = await csrfRetryCalls("/api/conversation-autotasks/job-1/cancel", {
    success: true,
  });
  assert.equal(jobCancel.calls, 3, "Automations conversation-job writes retry as well");

  // The Automations API helper sends X-CSRF-Token and posts to Run now.
  const captured = [];
  const stateContext = {
    console,
    document: {
      readyState: "complete",
      hidden: false,
      cookie: "csrf_token=cookie-nonce",
      documentElement: { lang: "en" },
      getElementById() { return null; },
      querySelector() { return null; },
      querySelectorAll() { return []; },
      addEventListener() {},
    },
    window: null,
    GBSession: {
      fetch(endpoint, init) {
        captured.push({ endpoint, init });
        return Promise.resolve({ ok: true, json: () => Promise.resolve({ run_id: "run-1" }) });
      },
    },
    Intl, Date, Set, Map, Promise, setTimeout, clearTimeout,
  };
  stateContext.window = stateContext;
  vm.runInNewContext(read("botui/ui/suite/automations/automations-state.js"), stateContext, {
    filename: "automations-state.js",
  });
  await stateContext.autoApi("/api/automations/schedules/sched-1/run", {
    method: "POST",
    body: "{}",
  });
  assert.equal(captured.length, 1, "Run now calls the Automations API helper once");
  assert.equal(captured[0].endpoint, "/api/automations/schedules/sched-1/run");
  const headers = captured[0].init.headers;
  assert.equal(headers["X-CSRF-Token"], "cookie-nonce", "write carries the CSRF header");

  // Deterministic sample fixture wiring and verification.
  const fixture = read("botserver/crates/botsampledata/src/fixtures/automations.rs");
  for (const marker of [
    "PLANNED_ROWS: usize = 10",
    'row_id(branch, "automations", SCHEDULE_WEEKLY_DIGEST)',
    'row_id(branch, "automations", RUN_WEEKLY_FAILED)',
    "enabled = FALSE",
    "ON CONFLICT (id) DO NOTHING",
    "\"status\": \"skipped\"",
  ]) {
    assert.ok(fixture.includes(marker), `Automations fixture misses ${marker}`);
  }
  for (const forbidden of ["reqwest", "smtp", "Command::new", "Uuid::new_v4"]) {
    assert.ok(!fixture.includes(forbidden), `Automations fixture must not use ${forbidden}`);
  }
  assert.ok(read("botserver/crates/botsampledata/src/seed_all_apps/count.rs")
    .includes('("automations", seed_automations)'), "boot seed wires the Automations fixture");
  assert.ok(read("botserver/crates/botsampledata/src/branch/common/mod.rs")
    .includes('"automations" => automations::seed'), "branch pack wires the Automations fixture");
  assert.ok(read("botserver/crates/botsampledata/src/branch/common/automations.rs")
    .includes("record("), "branch fixture records every row in the sample ledger");
  assert.ok(read("security/assurance/suite-data-scope.toml")
    .includes("[fixture.evidence.automations]"), "fixture evidence manifest exists");
  assert.ok(read("issues/app-contracts/apps.toml")
    .includes("qa_fixture_issue = 4725"), "app contract points at the Automations fixture issue");

  console.log("Automations Run now CSRF recovery and sample fixture wiring: PASS");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
