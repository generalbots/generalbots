#!/usr/bin/env node
"use strict";
/*
 * #3060 — offline contract guard for the two-user Office realtime UAT
 * plan/harness (scripts/uat_office_realtime_two_user.py).
 *
 * Uses only local subprocess execution of the Python CLI; no network, server,
 * browser, cargo, credentials or browser driver is used.
 *
 * Run: node scripts/tests/uat_office_realtime_two_user_offline.js
 */
const assert = require("assert");
const { execFileSync, spawnSync } = require("child_process");
const crypto = require("crypto");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const SCRIPT = path.join(ROOT, "scripts", "uat_office_realtime_two_user.py");
const MODULES = [
  "scripts/uat_office_realtime_two_user.py",
  "scripts/uat_office_realtime_two_user_catalog.py",
  "scripts/uat_office_realtime_two_user_evidence.py",
];
const FIXTURE = path.join(
  ROOT, "scripts", "tests", "fixtures", "uat_office_realtime_two_user_matrix.json"
);

function run(args) {
  return execFileSync("python3", [SCRIPT, ...args], {
    cwd: ROOT,
    encoding: "utf8",
    timeout: 30000,
    env: { ...process.env, PYTHONDONTWRITEBYTECODE: "1" },
  });
}

function inspectSecrets(text) {
  const forbidden = [
    /(?<![\w.])(?:\d{1,3}\.){3}\d{1,3}(?![\w.])/,
    /(?:password|passwd|token|secret|api[_-]?key|cookie|authorization)\s*[:=]\s*['"]?[A-Za-z0-9_\-./+]{6,}/i,
    /Bearer\s+[A-Za-z0-9._~+/-]{8,}/i,
    /-----BEGIN [A-Z ]*PRIVATE KEY-----/,
    /[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/,
  ];
  for (const pattern of forbidden) {
    assert(!pattern.test(text), `plan contains forbidden pattern ${pattern}`);
  }
  for (const match of text.matchAll(/https?:\/\/([^/\s"']+)/g)) {
    const host = match[1].split(":")[0].toLowerCase();
    assert(host.endsWith(".invalid") || host === "localhost" || host === "127.0.0.1",
      `plan URL host must be symbolic/loopback: ${host}`);
  }
}

function uuidV5(namespace, name) {
  const nsBytes = Buffer.from(namespace.replace(/-/g, ""), "hex");
  const digest = crypto.createHash("sha1")
    .update(nsBytes)
    .update(Buffer.from(name, "utf8"))
    .digest();
  digest[6] = (digest[6] & 0x0f) | 0x50;
  digest[8] = (digest[8] & 0x3f) | 0x80;
  const hex = digest.subarray(0, 16).toString("hex");
  return [
    hex.slice(0, 8), hex.slice(8, 12), hex.slice(12, 16),
    hex.slice(16, 20), hex.slice(20, 32),
  ].join("-");
}

assert(fs.existsSync(SCRIPT), "two-user realtime harness script exists");
assert(fs.existsSync(FIXTURE), "matrix contract fixture exists");
const fixture = JSON.parse(fs.readFileSync(FIXTURE, "utf8"));

for (const rel of MODULES) {
  const source = fs.readFileSync(path.join(ROOT, rel), "utf8");
  assert(!/^\s*(?:import|from)\s+(?:socket|urllib|http|requests|websocket|websockets|ssl|aiohttp)\b/m.test(source),
    `${rel} has no network-client imports`);
  assert(!/\b(?:playwright|puppeteer|selenium)\b/i.test(
    source.replace(/forbidden_automation[^\n]*/g, "").replace(/["']playwright["'],\s*["']puppeteer["'],\s*["']selenium["']/g, "")
  ), `${rel} does not depend on forbidden browser automation`);
}

const planText = run(["--plan"]);
assert.strictEqual(run(["--plan"]), planText, "plan JSON is deterministic");
assert.strictEqual(run(["--dry-run"]) === run(["--dry-run"]), true, "dry-run JSON is deterministic");
const plan = JSON.parse(planText);

assert.strictEqual(plan.schema, "gb.uat.office-realtime-two-user.plan.v1");
assert.strictEqual(plan.issue, 3060);
assert.strictEqual(plan.kind, "office-realtime-two-user-uat-plan");
assert.strictEqual(plan.offline_only, true);
assert.strictEqual(plan.live_uat_claimed, false);
assert.strictEqual(plan.network_used, false);
assert.strictEqual(plan.deterministic, true);
inspectSecrets(planText);
assert(!planText.includes("ws://"), "plan has no raw websocket endpoint");

/* Owner and collaborator profiles are isolated and distinct. */
assert.deepStrictEqual(Object.keys(plan.profiles).sort(), ["collaborator", "owner"]);
assert.strictEqual(plan.profiles.owner.role, "owner");
assert.strictEqual(plan.profiles.collaborator.role, "collaborator");
assert.strictEqual(plan.profiles.owner.local_fixture, fixture.profiles.owner.local_fixture);
assert.strictEqual(plan.profiles.collaborator.local_fixture, fixture.profiles.collaborator.local_fixture);
assert.notStrictEqual(plan.profiles.owner.local_fixture, plan.profiles.collaborator.local_fixture);
assert(plan.profiles.owner.required_checks.length > 0);
assert(plan.profiles.collaborator.required_checks.length > 0);

/* Browser driver contract: desktop routes, CDP, no direct fragments/raw WS. */
const browser = plan.browser_contract;
assert.strictEqual(browser.driver, "python-cdp");
assert.strictEqual(browser.browser, "chromium");
assert.strictEqual(browser.one_action_per_script, true);
assert.strictEqual(browser.direct_fragments_forbidden, true);
assert.strictEqual(browser.raw_application_websocket_forbidden, true);
assert.strictEqual(browser.desktop_route_only, true);
assert.strictEqual(browser.loopback_cdp_only, true);
assert.strictEqual(browser.two_isolated_profiles, true);
assert.deepStrictEqual(browser.forbidden_automation, fixture.forbidden_automation);

/* Deterministic fixture specs and UUIDv5 vectors. */
const vectors = plan.fixture_vectors;
assert.strictEqual(vectors.marker, fixture.fixture_vector_contract.marker);
assert.strictEqual(vectors.branch_id, fixture.fixture_vector_contract.branch_id);
assert.strictEqual(vectors.namespace_oid, fixture.fixture_vector_contract.namespace_oid);
for (const app of ["docs", "sheet", "slides"]) {
  const spec = plan.fixtures[app];
  const expected = fixture.fixtures[app];
  assert.strictEqual(spec.fixture_id, expected.fixture_id);
  assert.strictEqual(spec.resource_type, expected.resource_type);
  assert.strictEqual(spec.route, expected.route);
  assert.strictEqual(spec.vector, expected.vector);
  assert.strictEqual(spec.share_vector, expected.share_vector);
  const prefix = `${vectors.marker}:${vectors.branch_id}:office:`;
  assert.strictEqual(
    uuidV5(vectors.namespace_oid, prefix + expected.fixture_id),
    expected.vector,
    `${app} fixture UUIDv5 vector`
  );
  assert.strictEqual(
    uuidV5(vectors.namespace_oid, prefix + "collab-share-" + expected.fixture_id),
    expected.share_vector,
    `${app} share UUIDv5 vector`
  );
}

/* Full Docs/Sheet/Slides issue matrix for #3012-#3019 and #3050-#3059. */
const matrix = plan.scenario_matrix;
assert.deepStrictEqual(
  matrix.map((row) => row.issue),
  fixture.expected_issue_order
);
assert.deepStrictEqual(plan.runner_plan.issue_order, fixture.expected_issue_order);
assert.strictEqual(matrix.length, fixture.expected_counts.issues);
assert.strictEqual(plan.runner_plan.criterion_count, fixture.expected_counts.criteria);
assert.strictEqual(plan.runner_plan.step_count, fixture.expected_counts.steps);
assert.strictEqual(plan.runner_plan.live_execution_in_offline_lane, false);
assert.deepStrictEqual(plan.runner_plan.verdicts, fixture.verdicts);
const seenCriteria = new Set();
const seenSteps = new Set();
for (const row of matrix) {
  const issue = String(row.issue);
  assert.strictEqual(row.app, fixture.issue_apps[issue], `issue ${issue} app`);
  assert.deepStrictEqual(row.topics, fixture.issue_topics[issue], `issue ${issue} topics`);
  assert.strictEqual(row.fixture_id, fixture.fixtures[row.app].fixture_id);
  assert.strictEqual(row.route, fixture.fixtures[row.app].route);
  assert(["/docs", "/sheet", "/slides"].includes(row.route), `issue ${issue} desktop route`);
  assert(row.uat_refs.length > 0 && row.scenario_id === `OC-${row.issue}`);
  assert(row.criteria.length > 0 && row.steps.length > 0);
  for (const criterion of row.criteria) {
    assert(!seenCriteria.has(criterion.criterion_id), `unique criterion ${criterion.criterion_id}`);
    seenCriteria.add(criterion.criterion_id);
    assert.deepStrictEqual(criterion.observers, ["owner", "collaborator"]);
    for (const actor of ["owner", "collaborator"]) {
      const planned = criterion.evidence_paths[actor];
      assert(planned.startsWith(`~/.cache/vibe/opencode/uat${row.issue}_`), "planned evidence path");
      assert(planned.endsWith(`_${actor}.png`), "planned actor screenshot suffix");
    }
  }
  for (const step of row.steps) {
    assert(!seenSteps.has(step.id), `unique step ${step.id}`);
    seenSteps.add(step.id);
    assert.strictEqual(step.issue, row.issue);
    assert.strictEqual(step.fixture_id, row.fixture_id);
    assert.strictEqual(step.route, row.route);
    assert(["owner", "collaborator", "both"].includes(step.actor));
    assert(["setup", "action", "observe"].includes(step.phase));
    assert(step.abort_if.length > 0 && step.evidence_required.length === 4);
  }
}
assert.strictEqual(seenCriteria.size, fixture.expected_counts.criteria);
assert.strictEqual(seenSteps.size, fixture.expected_counts.steps);
assert.deepStrictEqual(plan.required_topics, fixture.required_topics);
for (const topic of fixture.required_topics) {
  assert(Array.isArray(plan.topic_coverage[topic]) && plan.topic_coverage[topic].length > 0,
    `required topic ${topic} covered by scenario matrix`);
}

/* Evidence schema and PASS/FAIL/GAP contract. */
const schema = plan.evidence_schema;
assert.strictEqual(schema.schema, "gb.uat.office-realtime-two-user.evidence.v1");
assert.deepStrictEqual(schema.verdicts, fixture.verdicts);
assert.deepStrictEqual(schema.evidence_kinds, fixture.evidence_kinds);
assert.deepStrictEqual(schema.evidence_path_prefixes, fixture.evidence_prefixes);
assert.deepStrictEqual(schema.run_constraints.profiles, ["owner", "collaborator"]);
assert.strictEqual(schema.run_constraints.live_uat_claimed, true);
assert(schema.verdict_policy.PASS && schema.verdict_policy.FAIL && schema.verdict_policy.GAP);
assert(schema.verdict_policy.GAP.includes("issue stays open"));

/* Dry-run plan declares NOT_RUN slots, never a live PASS/FAIL/GAP claim. */
const dry = JSON.parse(run(["--dry-run"]));
assert.strictEqual(dry.schema, "gb.uat.office-realtime-two-user.dry-run.v1");
assert.strictEqual(dry.mode, "dry_run");
assert.strictEqual(dry.execution, "not_executed");
assert.strictEqual(dry.offline_only, true);
assert.strictEqual(dry.network_used, false);
assert.strictEqual(dry.live_uat_claimed, false);
assert.strictEqual(dry.plan_valid, true);
assert.deepStrictEqual(dry.validation_errors, []);
assert(/^[0-9a-f]{64}$/.test(dry.plan_sha256), "dry-run carries plan SHA-256");
assert.deepStrictEqual(dry.issue_order, fixture.expected_issue_order);
assert.strictEqual(dry.scenario_count, fixture.expected_counts.issues);
assert.strictEqual(dry.criterion_count, fixture.expected_counts.criteria);
assert.strictEqual(dry.step_count, fixture.expected_counts.steps);
assert.deepStrictEqual(dry.verdict_values, ["PASS", "FAIL", "GAP"]);
assert.deepStrictEqual(dry.verdict_counts, {
  PASS: 0, FAIL: 0, GAP: 0, NOT_RUN: fixture.expected_counts.criteria,
});
assert(dry.note.includes("not live UAT evidence"));
for (const criterion of dry.criteria) {
  assert.strictEqual(criterion.planned_status, "NOT_RUN");
  assert.deepStrictEqual(criterion.allowed_verdicts, ["PASS", "FAIL", "GAP"]);
  assert(!Object.prototype.hasOwnProperty.call(criterion, "verdict"));
}
for (const step of dry.steps) {
  assert.strictEqual(step.planned_status, "NOT_RUN");
  assert(["/docs", "/sheet", "/slides"].includes(step.route));
}
inspectSecrets(JSON.stringify(dry));

/* Unfilled evidence template is not accepted as a live PASS. */
const templateText = run(["--evidence-template"]);
const template = JSON.parse(templateText);
assert.strictEqual(template.schema, "gb.uat.office-realtime-two-user.evidence.v1");
assert.strictEqual(template.scenarios.length, fixture.expected_counts.issues);
assert.strictEqual(
  template.scenarios.reduce((sum, scenario) => sum + scenario.criteria.length, 0),
  fixture.expected_counts.criteria
);
assert(template.scenarios.every((s) => s.criteria.every((c) => c.verdict === null)));
inspectSecrets(templateText);
const rejected = spawnSync(
  "python3",
  [SCRIPT, "--validate-evidence", "/dev/stdin"],
  { cwd: ROOT, input: templateText, encoding: "utf8", timeout: 30000,
    env: { ...process.env, PYTHONDONTWRITEBYTECODE: "1" } }
);
assert.notStrictEqual(rejected.status, 0, "unfilled template must fail validation");

console.log("PASS: #3060 two-user Office realtime offline harness contract");
