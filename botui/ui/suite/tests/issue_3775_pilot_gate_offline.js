#!/usr/bin/env node
"use strict";

/*
 * #3775 — the January 2027 pilot must stay invite-only: a hard 20-account
 * ceiling, per-feature gates backed by a PASS proof on the exact build, and a
 * rehearsed rollback that preserves every acknowledged write.
 *
 * This is an offline contract regression across the shipped decision record,
 * the executable gate (scripts/pilot_cohort.py), the server middleware
 * (botserver/src/main_module/server/pilot_admission.rs), the shared slot lock
 * (pilot_slots.rs), the localized refusal codes and the rollback runbook. It
 * does not claim a browser or live-server PASS.
 *
 * Run: node botui/ui/suite/tests/issue_3775_pilot_gate_offline.js
 */

const fs = require("fs");
const path = require("path");
const { spawnSync } = require("child_process");
const assert = require("assert");

const ROOT = path.resolve(__dirname, "../../../..");
const NOW = "2026-12-14T23:00:00Z";
const CONFIG = "ops/pilot-cohort.yaml";
const STATE = "ops/pilot-state.example.json";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const PROOFS = ["writes_recovery", "drive_desktop", "office", "mobile", "enterprise_ops", "security"];
const LANES = {
  docs: "office", sheets: "office", slides: "office", project: "office", mail: "office",
  drive: "drive_desktop", desktop: "drive_desktop",
  mobile_android: "mobile", mobile_ios: "mobile", xrm: "enterprise_ops",
};
const REFUSALS = ["error-http-429", "error-http-503", "error-permission-denied"];
let passed = 0;
let failed = 0;

function test(name, fn) {
  try {
    fn();
    passed += 1;
    console.log("[PASS] " + name);
  } catch (error) {
    failed += 1;
    console.log("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
  }
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function python(args) {
  return spawnSync("python3", ["scripts/pilot_cohort.py"].concat(args), {
    cwd: ROOT,
    encoding: "utf8",
  });
}

function dotted(text) {
  const values = {};
  text.split(/\r?\n/).forEach((line) => {
    if (!line || /^\s*#/.test(line) || /^\s/.test(line)) return;
    const match = /^([A-Za-z0-9_.-]+):\s*(.*?)\s*$/.exec(line);
    if (!match) return;
    const raw = match[2];
    if (raw === "true" || raw === "false") values[match[1]] = raw === "true";
    else if (/^-?\d+$/.test(raw)) values[match[1]] = Number(raw);
    else values[match[1]] = raw.replace(/^"(.*)"$/, "$1");
  });
  return values;
}

function features(text) {
  const map = {};
  text.split(/\r?\n/).forEach((line) => {
    const match = /^feature\.([a-z_]+)\.(requested|enabled|lane):\s*(\S+)\s*$/.exec(line);
    if (!match) return;
    map[match[1]] = map[match[1]] || {};
    map[match[1]][match[2]] = match[3] === "true" ? true : match[3] === "false" ? false : match[3];
  });
  return map;
}

const configText = read(CONFIG);
const config = dotted(configText);
const gates = features(configText);
const accounts = (configText.match(/^\s+- (pilot-account-\d+)\s*$/gm) || [])
  .map((line) => line.trim().slice(2));
const proofState = {};
configText.split(/\r?\n/).forEach((line) => {
  const match = /^proof\.([a-z_]+)\.(state|build):\s*(\S+)\s*$/.exec(line);
  if (match) {
    proofState[match[1]] = proofState[match[1]] || {};
    proofState[match[1]][match[2]] = match[3];
  }
});

// 1 — the shipped record is proposed and cannot admit anyone -----------------

test("shipped record is proposed, closed and capped at 20", () => {
  assert.strictEqual(config.version, 1);
  assert.strictEqual(config.issue, 3775);
  assert.strictEqual(config.status, "proposed");
  assert.strictEqual(config["cohort.admissions_open"], false);
  assert.strictEqual(config["cohort.admitted"], 0);
  assert.strictEqual(config["cohort.max_accounts"], 20);
  assert.strictEqual(accounts.length, config["cohort.max_accounts"]);
  assert.strictEqual(new Set(accounts).size, accounts.length);
  assert.ok(accounts.every((id) => /^pilot-account-\d{2}$/.test(id)));
});

test("every feature gate is off and Project stays explicitly excluded", () => {
  assert.deepStrictEqual(Object.keys(gates).sort(), Object.keys(LANES).sort());
  Object.keys(gates).forEach((name) => {
    assert.strictEqual(gates[name].enabled, false, name + " must start disabled");
    assert.strictEqual(typeof gates[name].requested, "boolean", name + " requested flag");
    assert.strictEqual(gates[name].lane, LANES[name], name + " lane");
  });
  assert.strictEqual(gates.project.enabled, false,
    "Project is untested in production and must stay gated (#3775 comment)");
});

test("mandatory proof lanes are missing and pinned to the candidate build", () => {
  assert.deepStrictEqual(Object.keys(proofState).sort(), PROOFS.slice().sort());
  PROOFS.forEach((lane) => {
    assert.strictEqual(proofState[lane].state, "missing", lane + " must not claim PASS");
    assert.strictEqual(proofState[lane].build, config["build.sha"], lane + " build pin");
  });
});

test("separate concurrency ceilings are ordered below the cohort", () => {
  const sessions = config["cohort.max_concurrent_sessions"];
  const editors = config["cohort.max_concurrent_editors"];
  const turns = config["cohort.max_ai_turns"];
  assert.ok(sessions <= config["cohort.max_accounts"]);
  assert.ok(editors < sessions, "editors must be a lower ceiling than sessions");
  assert.ok(turns < editors, "AI turns must be a lower ceiling than editors");
  assert.ok(config.approval_interval_hours < config.observation_window_hours * 24);
});

test("the Python and Rust hard caps agree on 20", () => {
  const py = /MAX_COHORT_ACCOUNTS = (\d+)/.exec(read("scripts/pilot_cohort.py"));
  const rust = /const MAX_ACCOUNTS: usize = (\d+);/.exec(
    read("botserver/src/main_module/server/pilot_admission.rs"));
  assert.ok(py && rust, "both caps must be readable");
  assert.strictEqual(Number(py[1]), 20);
  assert.strictEqual(rust[1], py[1]);
  assert.ok(config["cohort.max_accounts"] <= Number(py[1]));
});

// 2 — the executable gate fails closed ---------------------------------------

test("validate and self-test pass against the fixed rehearsal clock", () => {
  let run = python(["--now", NOW, "validate"]);
  assert.strictEqual(run.status, 0, run.stderr);
  assert.match(run.stdout, /^pilot cohort: PASS/m);
  run = python(["--self-test"]);
  assert.strictEqual(run.status, 0, run.stderr);
  assert.match(run.stdout, /fail closed/);
});

test("an admission or a feature gate on the proposed record is denied", () => {
  let run = python(["--now", NOW, "admit", "--build", config["build.sha"], "--fresh",
    "--within-limits", "--json"]);
  assert.strictEqual(run.status, 1, run.stderr);
  assert.deepStrictEqual(JSON.parse(run.stdout.trim().split(/\r?\n/)[0]), {
    allowed: false, reason: "decision-not-active",
  });
  run = python(["--now", NOW, "gate", "--feature", "docs", "--json"]);
  assert.strictEqual(run.status, 1, run.stderr);
  assert.deepStrictEqual(JSON.parse(run.stdout.trim().split(/\r?\n/)[0]), {
    feature: "docs", allowed: false, reason: "decision-not-active",
  });
});

// 3 — rollback is dry-run only and preserves acknowledged work ---------------

test("the documented rehearsal closes admissions, drains, preserves writes", () => {
  const before = read(STATE);
  const run = python(["--now", NOW, "rollback", "--dry-run", "--json", "--state", STATE]);
  assert.strictEqual(run.status, 0, run.stderr);
  assert.strictEqual(read(STATE), before, "the dry run must never rewrite state");
  const plan = JSON.parse(run.stdout);
  assert.strictEqual(plan.dry_run, true);
  assert.strictEqual(plan.ready, true);
  assert.strictEqual(plan.cutoff_sequence, 42);
  assert.deepStrictEqual(plan.reconcile_gaps, []);
  assert.deepStrictEqual(plan.preserved_writes,
    ["rehearsal-write-1", "rehearsal-write-2"]);
  const actions = plan.steps.map((step) => step.action);
  assert.ok(actions.includes("close-admissions"));
  assert.ok(actions.includes("drain-session"));
  assert.ok(actions.includes("pause-feature"));
  assert.ok(actions.includes("rollback-build"));
  assert.ok(actions.includes("verify-write"));
  assert.ok(!/delete|overwrite|drop|truncate/.test(actions.join(" ")),
    "a rollback must never contain a destructive action");
  const build = plan.steps.find((step) => step.action === "rollback-build");
  assert.strictEqual(build.target_build, config["rollback.last_known_good_sha"]);
});

test("rollback without --dry-run is refused", () => {
  const run = python(["--now", NOW, "rollback", "--state", STATE]);
  assert.strictEqual(run.status, 2);
  assert.match(run.stderr, /dry-run only/);
});

test("the rehearsal state is synthetic and pinned to the candidate build", () => {
  const state = JSON.parse(read(STATE));
  assert.strictEqual(state.admissions_open, true);
  assert.ok(state.active_sessions.length > 0);
  assert.ok(state.accepted_writes.length > 0);
  assert.strictEqual(state.build_sha, config["build.sha"]);
  state.accepted_writes.forEach((write) => {
    assert.match(write.id, /^rehearsal-/);
    assert.strictEqual(write.durable, true);
  });
  assert.ok(!/@/.test(JSON.stringify(state)), "no customer identifiers in the fixture");
});

test("build and rollback pins are exact and the runbooks exist", () => {
  assert.match(config["build.sha"], /^[0-9a-f]{40}$/);
  assert.match(config["build.image_digest"], /^sha256:[0-9a-f]{64}$/);
  assert.ok(config["build.config_revision"]);
  assert.match(config["rollback.last_known_good_sha"], /^[0-9a-f]{40}$/);
  assert.notStrictEqual(config["rollback.last_known_good_sha"], config["build.sha"]);
  assert.ok(fs.existsSync(path.join(ROOT, config["rollback.runbook"])));
  assert.ok(fs.existsSync(path.join(ROOT, config["rollback.drain_runbook"])));
  assert.match(config["rollback.rehearsal_command"], /rollback/);
  assert.match(config["rollback.rehearsal_command"], /--dry-run/);
  assert.strictEqual(config["rollback.rehearsal_state"], "pass");
  assert.match(config["rollback.rehearsal_evidence"], /^(private|restricted):/);
});

// 4 — the server enforces the policy, not the caller -------------------------

test("HTTP admission middleware fails closed on policy, build and quota", () => {
  const source = read("botserver/src/main_module/server/pilot_admission.rs");
  [
    "const MAX_ACCOUNTS: usize = 20;",
    "const MAX_POLICY_LIFETIME_SECONDS: i64 = 60;",
    "deny_unknown_fields",
    "policy.build != self.build",
    "policy.accounts.contains(&user_id)",
    "policy.accounts.len() > policy.max_accounts",
    "request.headers().contains_key(axum::http::header::UPGRADE)",
    "path.is_absolute()",
    "self.load_policy(path).await.as_ref() != Some(&policy)",
    "max_inflight_handlers_per_replica > policy.max_inflight_handlers_deployment as usize",
    "StatusCode::FORBIDDEN",
    "StatusCode::SERVICE_UNAVAILABLE",
    "StatusCode::TOO_MANY_REQUESTS",
    "locale_from_headers",
    "\"error-permission-denied\"",
    "\"error-http-503\"",
    "\"error-http-429\"",
  ].forEach((needle) => assert.ok(source.includes(needle), "missing: " + needle));
});

test("deployment-wide handler slots use transaction-scoped database locks", () => {
  const source = read("botserver/src/main_module/server/pilot_slots.rs");
  [
    "pg_try_advisory_xact_lock",
    "LOCK_NAMESPACE",
    "read_only()",
    "get_timeout(ACQUIRE_TIMEOUT)",
    "_release",
    "ClaimError::Full",
    "ClaimError::Unavailable",
  ].forEach((needle) => assert.ok(source.includes(needle), "missing: " + needle));
});

test("every refusal code is localized in all ten catalogs", () => {
  LOCALES.forEach((locale) => {
    const catalog = read("botlib/locales/" + locale + "/errors.ftl");
    REFUSALS.forEach((key) => {
      assert.match(catalog, new RegExp("^" + key + " = ", "m"), locale + " " + key);
    });
  });
});

test("the rollback runbook documents pause, drain and offline verification", () => {
  const runbook = read(config["rollback.runbook"]);
  [
    "GB_PILOT_POLICY",
    "To pause",
    "Drain",
    "WebSocket upgrades are refused",
    "scripts/pilot_cohort.py runtime-policy",
    "gb_pilot_handlers_in_flight",
    "issue_3775_pilot_gate_offline.js",
  ].forEach((needle) => assert.ok(runbook.includes(needle), "missing: " + needle));
});

console.log("");
console.log("issue 3775 pilot gate: " + passed + " passed, " + failed + " failed");
process.exit(failed === 0 ? 0 : 1);
