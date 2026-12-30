#!/usr/bin/env node
"use strict";
/*
 * Offline schema/behavior guard for scripts/uat_office_collab_fixture.py
 * (#3705 five-editor UAT fixture + #3716 reconnect/resync scenarios).
 *
 * No server, browser, production API or cargo is touched: the helper is run
 * only in --plan/--dry-run mode and guards that reject --provision before any
 * network call. Provisioning itself is covered with a mock API in
 * scripts/tests/issue_3705_office_collab_fixture_offline.py.
 *
 * Run: node scripts/tests/issue_3705_office_collab_fixture_offline.js
 */
const assert = require("assert");
const crypto = require("crypto");
const fs = require("fs");
const os = require("os");
const path = require("path");
const { spawnSync } = require("child_process");

const ROOT = path.resolve(__dirname, "../..");
const HELPER = path.join(ROOT, "scripts/uat_office_collab_fixture.py");
const CONFIG = path.join(ROOT, "scripts/tests/fixtures/issue_3705_office_collab_config.json");
const GOLDEN = path.join(ROOT, "scripts/tests/fixtures/issue_3705_office_collab_fixture.json");
const read = (file) => fs.readFileSync(file, "utf8");
const python = process.env.PYTHON || "python3";

function run(args, env) {
  return spawnSync(python, [HELPER, ...args], {
    cwd: ROOT,
    encoding: "utf8",
    timeout: 15000,
    env: Object.assign({}, process.env, env || {}),
  });
}

function canonical(value) {
  if (Array.isArray(value)) return "[" + value.map(canonical).join(",") + "]";
  if (value && typeof value === "object") {
    return "{" + Object.keys(value).sort()
      .map((key) => JSON.stringify(key) + ":" + canonical(value[key])).join(",") + "}";
  }
  return JSON.stringify(value);
}

function findSecretLeaks(value, at, out) {
  const here = at || "$";
  const leaks = out || [];
  if (Array.isArray(value)) {
    value.forEach((item, index) => findSecretLeaks(item, `${here}[${index}]`, leaks));
    return leaks;
  }
  if (value && typeof value === "object") {
    for (const key of Object.keys(value)) {
      const low = key.toLowerCase();
      const fragments = ["password", "passwd", "secret", "token", "authorization",
        "cookie", "credential", "private_key", "api_key", "apikey", "bearer"];
      if (fragments.some((fragment) => low.includes(fragment))) leaks.push(`${here}.${key}`);
      findSecretLeaks(value[key], `${here}.${key}`, leaks);
    }
    return leaks;
  }
  if (typeof value === "string") {
    const patterns = [
      /-----BEGIN [A-Z ]+PRIVATE KEY-----/,
      /\bBearer\s+[A-Za-z0-9._~+/-]{8,}/,
      /\b(?:gh[pousr]|glpat)_[A-Za-z0-9_-]{12,}/,
      /\bsk-[A-Za-z0-9_-]{12,}/,
      /\beyJ[A-Za-z0-9_-]{12,}\.[A-Za-z0-9_-]{8,}/,
      /[a-z][a-z0-9+.-]*:\/\/[^/\s:@]+:[^/\s@]+@/i,
      /(?:password|passwd|token|secret|api[_-]?key|authorization)\s*[:=]\s*\S+/i,
    ];
    if (patterns.some((pattern) => pattern.test(value))) leaks.push(`${here}: secret-like value`);
  }
  return leaks;
}

/* ---- Plan mode is deterministic, offline and matches the checked-in golden ---- */
const config = JSON.parse(read(CONFIG));
const goldenText = read(GOLDEN);
const golden = JSON.parse(goldenText);
const first = run(["--plan", "--config", CONFIG]);
assert.strictEqual(first.status, 0, first.stderr);
const second = run(["--dry-run", "--config", CONFIG]);
assert.strictEqual(second.status, 0, second.stderr);
assert.strictEqual(first.stdout, second.stdout, "helper plan output is deterministic");
assert.strictEqual(first.stdout, goldenText, "helper output matches the checked-in manifest fixture");
assert.strictEqual(first.stderr, "", "plan mode writes no diagnostics on success");

assert.strictEqual(golden.schema, "gb-office-collab-fixture/v1");
assert.strictEqual(golden.issue, 3705);
assert.deepStrictEqual(golden.issues, [3705, 3716]);
assert.strictEqual(golden.kind, "five-editor-office-collab-uat-fixture");
assert.strictEqual(golden.live_uat_claimed, false, "offline fixture never claims live UAT");
assert.strictEqual(golden.mode, "dry-run");
assert.strictEqual(golden.network_used, false);
assert.strictEqual(golden.provisioning_result.applied, false);
assert.strictEqual(golden.provisioning_result.requests, 0);
assert.strictEqual(golden.provisioning.api_base, null, "dry-run plan carries no endpoint");
assert.strictEqual(config.latency_profile, "local");
assert(config.max_requests >= golden.provisioning.plan.length);
assert(config.max_requests <= 64);
assert(config.timeout_s >= 1 && config.timeout_s <= 15);

/* ---- Five editors plus the sixth read-only observer ---- */
assert.strictEqual(golden.identities.length, 6, "five editors + one observer");
const editors = golden.identities.filter((person) => person.can_edit);
const observers = golden.identities.filter((person) => person.read_only);
assert.strictEqual(editors.length, 5, "five editable identities");
assert.strictEqual(observers.length, 1, "exactly one read-only observer");
assert.deepStrictEqual(golden.identity_summary, {
  total: 6,
  editors: 5,
  observers: 1,
  read_only_profiles: ["observer-3705"],
});
assert.strictEqual(new Set(golden.identities.map((person) => person.profile)).size, 6);
assert.strictEqual(new Set(golden.identities.map((person) => person.email)).size, 6);
assert.strictEqual(new Set(golden.identities.map((person) => person.fixture_user_id)).size, 6);
for (const person of golden.identities) {
  assert(/^[a-z0-9-]+@example\.test$/.test(person.email), `synthetic .test email ${person.email}`);
  assert(!(person.read_only && person.can_edit), `${person.profile} cannot be both reader and writer`);
}
const observer = observers[0];
assert.strictEqual(observer.key, "observer");
assert.strictEqual(observer.profile, "observer-3705");
assert.strictEqual(observer.role, "observer");
assert.strictEqual(observer.workbook_acl, "view");
assert.strictEqual(observer.can_edit, false);
assert.deepStrictEqual(observer.scopes, ["sheet:read"], "observer only has read scope");
for (const scope of ["sheet:write", "sheet:comment", "sheet:share", "collab:connect", "collab:presence"]) {
  assert(!observer.scopes.includes(scope), `observer lacks ${scope}`);
}
for (const editor of editors) {
  assert.strictEqual(editor.read_only, false);
  assert(editor.scopes.includes("sheet:read") && editor.scopes.includes("sheet:write"));
  assert(["owner", "edit"].includes(editor.workbook_acl));
}
const alice = golden.identities.find((person) => person.key === "alice");
assert.strictEqual(alice.role, "owner");
assert(alice.scopes.includes("sheet:share"));
for (const key of ["bob", "carol", "dave", "erin"]) {
  const person = golden.identities.find((item) => item.key === key);
  assert.strictEqual(person.role, "editor");
  assert.strictEqual(person.workbook_acl, "edit");
}
assert.deepStrictEqual(golden.workbook.acl, {
  "alice-3705": "owner",
  "bob-3705": "edit",
  "carol-3705": "edit",
  "dave-3705": "edit",
  "erin-3705": "edit",
  "observer-3705": "view",
});

/* ---- Shared saved workbook has seeded cells, formulas, styles and comments ---- */
const book = golden.workbook;
assert.strictEqual(book.schema, "gb-sheet-workbook-fixture/v1");
assert.strictEqual(book.id, "wb-3705-five-editors");
assert.strictEqual(book.name, "Five editors");
assert.strictEqual(book.owner, "alice-3705");
assert.strictEqual(book.saved.saved, true);
assert.strictEqual(book.saved.revision, 1);
assert.strictEqual(book.saved.saved_at, "2026-01-01T00:00:00Z");
assert(/^[0-9a-f-]{36}$/.test(book.saved.drive_id));
assert.deepStrictEqual(book.worksheets.map((sheet) => sheet.name), ["Inputs", "Summary"]);
const input = book.worksheets[0].data;
const summary = book.worksheets[1].data;
assert.strictEqual(input["0,0"].value, "1");
assert.strictEqual(input["0,1"].value, "2");
assert.strictEqual(input["1,0"].value, "3");
assert.strictEqual(input["1,1"].value, "4");
assert.strictEqual(input["2,0"].value, "seed-a");
assert.deepStrictEqual(input["0,0"].style, { bold: true });
assert.strictEqual(summary["0,0"].value, "10");
assert.strictEqual(summary["0,1"].formula, "=A1*2");
assert.strictEqual(summary["0,1"].value, "20");
assert.deepStrictEqual(summary["0,1"].style, { italic: true });
const allCells = [input, summary].flatMap((cells) => Object.values(cells));
assert(allCells.length >= 7, "seeded cells");
assert(allCells.some((cell) => typeof cell.formula === "string" && cell.formula.startsWith("=")), "seeded formula");
assert(allCells.some((cell) => cell.style && Object.keys(cell.style).length > 0), "seeded style");
assert(Array.isArray(book.comments) && book.comments.length >= 1, "seeded comments");
assert.strictEqual(book.comments[0].cell, "A1");
assert.strictEqual(book.comments[0].text, "seed comment");
for (const comment of book.comments) {
  const worksheet = book.worksheets[comment.worksheet];
  assert(worksheet, `comment worksheet ${comment.worksheet}`);
  assert.strictEqual(worksheet.name, comment.worksheet_name);
  assert(worksheet.data[`${comment.row},${comment.col}`], "comment anchors on a seeded cell");
  assert(comment.id && comment.text && comment.cell);
  assert.strictEqual(comment.resolved, false);
}
assert.deepStrictEqual(book.import_identity, { bucket: "fixture", path: "five-editors.xlsx", bytes: 2048 });
const expectedHash = crypto.createHash("sha256").update(canonical(book)).digest("hex");
assert.strictEqual(golden.workbook_hash, expectedHash, "workbook hash is canonical and deterministic");

/* ---- Controlled conflict / offline / resync / latency plan ---- */
const latency = golden.scenario_plan.latency;
assert.strictEqual(latency.profile, "local");
assert.strictEqual(latency.unit, "ms");
assert.strictEqual(latency.bounded, true);
assert.strictEqual(latency.max_latency_ms, 5000);
for (const key of ["write_ack_ms", "broadcast_ms", "save_ms", "reconnect_ms"]) {
  assert(Number.isInteger(latency[key]) && latency[key] >= 0 && latency[key] <= latency.max_latency_ms);
}
const scenarios = golden.scenario_plan.scenarios;
assert.strictEqual(new Set(scenarios.map((item) => item.id)).size, scenarios.length, "scenario ids unique");
const kinds = new Set(scenarios.map((item) => item.kind));
for (const required of ["presence", "conflict", "offline", "resync", "read_only", "latency"]) {
  assert(kinds.has(required), `scenario kind ${required}`);
}
const identityKeys = new Set(golden.identities.map((person) => person.key));
for (const scenario of scenarios) {
  assert(scenario.actors.every((actor) => identityKeys.has(actor)), `${scenario.id} actors exist`);
  assert(scenario.expected && Object.keys(scenario.expected).length > 0);
  assert(scenario.steps.length > 0);
}
const conflicts = scenarios.filter((item) => item.kind === "conflict");
assert.strictEqual(conflicts.length, 2);
assert(conflicts.every((item) => item.expected.stale === true));
const choices = conflicts.flatMap((item) => item.steps.map((step) => step.choice).filter(Boolean));
assert(choices.includes("take_theirs") && choices.includes("keep_mine"));
const offline = scenarios.find((item) => item.kind === "offline");
assert.strictEqual(offline.expected.offline_replay_frames, 1);
assert.strictEqual(offline.expected.queue_after, 0);
assert.strictEqual(offline.expected.converged, "offline-intent");
assert(offline.steps.some((step) => step.action === "disconnect"));
assert(offline.steps.some((step) => step.action === "reconnect"));
const resync = scenarios.find((item) => item.kind === "resync");
assert.strictEqual(resync.expected.reconcile_before_flush, true);
const reconcile = resync.steps.find((step) => step.action === "reconcile_ops");
assert.strictEqual(reconcile.path, "/api/sheet/wb-3705-five-editors/ops?since={cursor}");
const readOnly = scenarios.find((item) => item.kind === "read_only");
assert.deepStrictEqual(readOnly.actors, ["observer"]);
assert.strictEqual(readOnly.expected.read_only, true);
assert.strictEqual(readOnly.expected.write_allowed, false);
assert.strictEqual(readOnly.expected.http_status, 403);
const latencyScenario = scenarios.find((item) => item.kind === "latency");
assert.strictEqual(latencyScenario.expected.save_waits_for_pending, true);
assert.strictEqual(latencyScenario.expected.durable, true);
assert.strictEqual(latencyScenario.expected.converged_clients, 6);

/* ---- Provisioning plan is bounded, relative and observer-verified ---- */
const steps = golden.provisioning.plan;
assert(steps.length <= golden.provisioning.max_requests);
assert.strictEqual(steps.length, 16);
for (const step of steps) {
  assert(identityKeys.has(step.actor), `step actor ${step.actor}`);
  assert(/^\/api\//.test(step.path), `step path ${step.path}`);
  assert.strictEqual(typeof step.step, "string");
  assert(Array.isArray(step.expect.status));
}
assert.strictEqual(steps[0].step, "create_workbook");
assert.strictEqual(steps[0].actor, "alice");
const shares = steps.filter((step) => step.path === "/api/sheet/share");
assert.strictEqual(shares.length, 5);
assert.strictEqual(shares.find((step) => step.body.email.startsWith("observer-")).body.permission, "view");
for (const key of ["bob", "carol", "dave", "erin"]) {
  assert.strictEqual(shares.find((step) => step.body.email.startsWith(key + "-")).body.permission, "edit");
}
const probe = steps.find((step) => step.step === "observer_write_probe");
assert.deepStrictEqual(probe.expect.status, [403]);
assert(probe.expect.error_any.some((term) => /denied|forbidden|acl/i.test(term)));
const observerLoad = steps.find((step) => step.step === "observer_load");
assert.deepStrictEqual(observerLoad.expect.status, [200]);

/* ---- No secrets in manifest, config, or helper plan output ---- */
assert.deepStrictEqual(findSecretLeaks(golden), [], "manifest has no secret-like keys or values");
assert.deepStrictEqual(findSecretLeaks(config), [], "config has no secret-like keys or values");
assert.deepStrictEqual(findSecretLeaks(JSON.parse(first.stdout)), []);
assert(!/-----BEGIN [A-Z ]+PRIVATE KEY-----/.test(goldenText));
assert(!/\bBearer\s+[A-Za-z0-9._~+/-]{8,}/.test(first.stdout));
assert(!/"applied":\s*true/.test(first.stdout));

/* ---- Latency profiles are controlled and bounded ---- */
const zero = run(["--plan", "--config", CONFIG, "--latency-profile", "zero"]);
assert.strictEqual(zero.status, 0, zero.stderr);
const zeroManifest = JSON.parse(zero.stdout);
assert.strictEqual(zeroManifest.scenario_plan.latency.profile, "zero");
for (const key of ["write_ack_ms", "broadcast_ms", "save_ms", "reconnect_ms"]) {
  assert.strictEqual(zeroManifest.scenario_plan.latency[key], 0);
}
assert.deepStrictEqual(zeroManifest.identities, golden.identities);
assert.deepStrictEqual(zeroManifest.workbook, golden.workbook);
const slow = run(["--plan", "--config", CONFIG, "--latency-profile", "slow"]);
assert.strictEqual(slow.status, 0, slow.stderr);
const slowLatency = JSON.parse(slow.stdout).scenario_plan.latency;
assert(slowLatency.reconnect_ms <= slowLatency.max_latency_ms);
assert(slowLatency.save_ms > latency.save_ms);

/* ---- Unsafe configs and provision guardrails are rejected offline ---- */
const tmpRoot = path.join(os.homedir(), ".cache", "vibe", "tmp");
fs.mkdirSync(tmpRoot, { recursive: true });
const tmp = fs.mkdtempSync(path.join(tmpRoot, "gb-3705-node-"));
try {
  const cases = [
    ["secret-key.json", '{"api_token":"not-in-repo"}'],
    ["secret-value.json", '{"latency_profile":"local","note":"Bearer abcdefghijkl"}'],
    ["bad-profile.json", '{"latency_profile":"turbo"}'],
    ["bad-budget.json", '{"max_requests":999}'],
    ["bad-timeout.json", '{"timeout_s":99}'],
    ["bad-base.json", '{"api_base":"http://example.com:3080"}'],
    ["bad-json.json", "not json"],
  ];
  for (const [name, body] of cases) {
    const file = path.join(tmp, name);
    fs.writeFileSync(file, body, "utf8");
    const result = run(["--plan", "--config", file]);
    assert.notStrictEqual(result.status, 0, `${name} must be rejected`);
    assert(/^uat_office_collab_fixture: /.test(result.stderr), `${name} emits a safe diagnostic`);
    assert(!result.stderr.includes("not-in-repo"), "diagnostic never echoes secret config values");
    assert(!result.stderr.includes("Bearer"), "diagnostic never echoes secret-like values");
  }
  const output = path.join(tmp, "manifest.json");
  const written = run(["--plan", "--config", CONFIG, "--output", output]);
  assert.strictEqual(written.status, 0, written.stderr);
  assert.strictEqual(written.stdout, "");
  assert.strictEqual(read(output), goldenText);
  for (const args of [
    ["--provision"],
    ["--provision", "--dry-run"],
    ["--plan", "--cookie-dir", tmp],
    ["--provision", "--api-base", "http://example.com:3080", "--cookie-dir", tmp],
  ]) {
    const result = run(args);
    assert.notStrictEqual(result.status, 0, `${args.join(" ")} must be rejected`);
    assert(/^uat_office_collab_fixture: /.test(result.stderr));
    assert.strictEqual(result.stdout, "", "rejected invocation emits no manifest");
  }
} finally {
  fs.rmSync(tmp, { recursive: true, force: true });
}

console.log("PASS: #3705 five-editor offline fixture helper schema, scopes, scenarios and secret guards");
