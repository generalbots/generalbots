#!/usr/bin/env node
"use strict";
/*
 * #3716 — offline contract guard for the two-replica/rolling-restart
 * collaboration UAT harness plan (scripts/uat_collab_two_replica.py).
 *
 * This test runs only the local Python plan/dry-run generator and never uses
 * a network, server, browser, cargo, credentials or production endpoints.
 *
 * Run: node scripts/tests/issue_3716_two_replica_harness_offline.js
 */
const assert = require("assert");
const { execFileSync } = require("child_process");
const crypto = require("crypto");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../..");
const SCRIPT = path.join(ROOT, "scripts/uat_collab_two_replica.py");
const METRICS = [
  "recovery_time_ms",
  "replay_depth",
  "lost_count",
  "duplicate_count",
  "convergence_time_ms",
];
const APPS = ["sheet", "docs", "slides"];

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

assert(fs.existsSync(SCRIPT), "two-replica harness script exists");
const source = fs.readFileSync(SCRIPT, "utf8");
assert(!/^\s*(?:import|from)\s+(?:socket|urllib|http|requests|websocket|websockets|ssl|aiohttp)\b/m.test(source),
  "harness source has no network-client imports");

const planText = run(["--plan"]);
assert.strictEqual(run(["--plan"]), planText, "plan JSON is deterministic");
const plan = JSON.parse(planText);

assert.strictEqual(plan.schema, "gb.uat.collab-two-replica.plan.v1");
assert.strictEqual(plan.issue, 3716);
assert.strictEqual(plan.kind, "two-replica-rolling-restart-uat-plan");
assert.strictEqual(plan.offline_only, true);
assert.strictEqual(plan.live_uat_claimed, false);
assert.strictEqual(plan.network_used, false);
assert.strictEqual(plan.deterministic, true);
assert.deepStrictEqual(plan.apps, APPS);
inspectSecrets(planText);

/* Replica A/B topology and per-resource single-writer routing table. */
assert.deepStrictEqual(Object.keys(plan.replicas).sort(), ["A", "B"]);
const replicaIds = new Set();
for (const key of ["A", "B"]) {
  const replica = plan.replicas[key];
  assert(replicaIds.add(replica.replica_id).size === replicaIds.size, "distinct replica ids");
  assert(replica.roles.includes("gateway") && replica.roles.includes("realtime"),
    `replica ${key} serves gateway+realtime`);
  assert(replica.symbolic_host.endsWith(".invalid"), `replica ${key} uses symbolic host`);
  assert.strictEqual(replica.liveness_probe, "/health");
  assert.strictEqual(replica.readiness_probe, "/ready");
}
const routing = plan.routing;
assert.strictEqual(routing.mode, "single_writer_routing");
assert.strictEqual(routing.pin_key, "resource_id");
assert.deepStrictEqual(routing.summary, {
  replicas: 2, editors: 5, readers: 1, sessions: 6, routes: 18,
});
assert.deepStrictEqual(Object.keys(routing.documents).sort(), APPS.slice().sort());
const expectedOwners = { sheet: ["A", "B"], docs: ["B", "A"], slides: ["A", "B"] };
for (const app of APPS) {
  const doc = routing.documents[app];
  assert.strictEqual(doc.fixture, `GB-COLLAB-${app.toUpperCase()}-001`);
  assert.deepStrictEqual([doc.owner_replica, doc.failover_replica], expectedOwners[app]);
  assert.notStrictEqual(doc.owner_replica, doc.failover_replica);
}
assert.strictEqual(routing.participants.length, 6, "5 editors + 6th reader");
const editors = routing.participants.filter((p) => p.role === "editor");
const readers = routing.participants.filter((p) => p.role === "reader");
assert.strictEqual(editors.length, 5);
assert.strictEqual(readers.length, 1);
assert.strictEqual(readers[0].id, "reader-6");
assert.strictEqual(readers[0].can_write, false);
assert(editors.every((p) => p.can_write === true), "editors are writable");
assert.deepStrictEqual(editors.map((p) => p.id),
  ["editor-1", "editor-2", "editor-3", "editor-4", "editor-5"]);
for (const participant of routing.participants) {
  assert.deepStrictEqual(Object.keys(participant.routes).sort(), APPS.slice().sort());
  for (const app of APPS) {
    assert.strictEqual(participant.routes[app].primary, expectedOwners[app][0]);
    assert.strictEqual(participant.routes[app].failover, expectedOwners[app][1]);
  }
}

/* Per-app Sheet/Docs/Slides scenario matrix. */
assert.deepStrictEqual(Object.keys(plan.scenario_matrix).sort(), APPS.slice().sort());
const opsTemplates = {
  sheet: "/api/sheet/{resource_id}/ops?since={cursor}",
  docs: "/api/collab/ops?resource_type=docs&resource_id={resource_id}&since={cursor}",
  slides: "/api/collab/ops?resource_type=slides&resource_id={resource_id}&since={cursor}",
};
const loadTemplates = {
  sheet: "/api/sheet/load?id={resource_id}",
  docs: "/api/docs/load?id={resource_id}",
  slides: "/api/slides/{resource_id}",
};
for (const app of APPS) {
  const row = plan.scenario_matrix[app];
  assert.strictEqual(row.fixture, `GB-COLLAB-${app.toUpperCase()}-001`);
  assert.strictEqual(row.owner_replica, expectedOwners[app][0]);
  assert.strictEqual(row.failover_replica, expectedOwners[app][1]);
  assert.strictEqual(row.burst.editors, 5);
  assert.strictEqual(row.burst.reader_sessions, 1);
  assert.strictEqual(row.burst.reader_writes_allowed, false);
  assert.strictEqual(row.ops_endpoint_template, opsTemplates[app]);
  assert.strictEqual(row.load_endpoint_template, loadTemplates[app]);
  assert.strictEqual(row.sync_endpoint, "/api/collab/ops/sync");
  assert(row.convergence_assertions.length >= 3, `${app} has convergence assertions`);
  assert.deepStrictEqual(row.fault_sequence, [
    "delayed_persistence", "controlled_drain", "restart", "reconnect_resync", "reader_enforcement",
  ]);
  assert.deepStrictEqual(row.metrics_required, METRICS);
}

/* Delayed persistence, controlled drain, restart and rolling handoff steps. */
assert.strictEqual(plan.fault_injection.staging_only, true);
assert.strictEqual(plan.fault_injection.production_allowed, false);
const steps = plan.fault_injection.steps;
const stepIds = steps.map((step) => step.id);
assert.strictEqual(new Set(stepIds).size, stepIds.length, "step ids unique");
for (const app of APPS) {
  const appSteps = steps.filter((step) => step.app === app);
  assert.deepStrictEqual(appSteps.map((step) => step.fault_type), [
    "none", "delayed_persistence", "controlled_drain", "restart",
    "reconnect_resync", "reader_enforcement", "rolling_handoff",
  ]);
  const delay = appSteps.find((step) => step.fault_type === "delayed_persistence");
  assert(delay.params.delay_ms >= 1 && delay.params.idempotent_client_op_id === true);
  const drain = appSteps.find((step) => step.fault_type === "controlled_drain");
  assert(drain.params.drain_timeout_ms >= 1);
  assert.strictEqual(drain.params.new_traffic_to_draining_owner, false);
  assert.deepStrictEqual(drain.params.active_replicas_remaining, [expectedOwners[app][1]]);
  const restart = appSteps.find((step) => step.fault_type === "restart");
  assert(restart.params.ready_timeout_ms >= 1 && restart.params.keep_failover_active === true);
  const reader = appSteps.find((step) => step.fault_type === "reader_enforcement");
  assert.strictEqual(reader.params.reader, "reader-6");
  for (const step of appSteps) {
    assert.strictEqual(step.staging_only, true);
    assert(step.assertions.length > 0 && step.abort_if.length > 0);
    assert.deepStrictEqual(step.metrics_required, METRICS);
  }
}
const rolling = steps.filter((step) => step.app === "all" && step.fault_type === "restart");
assert.strictEqual(rolling.length, 1, "dual-replica rolling restart step present");
assert.deepStrictEqual(rolling[0].params.order, ["A", "B"]);
assert.strictEqual(rolling[0].params.max_concurrent_unavailable_replicas, 1);

/* Metrics schema and pass criteria. */
const schema = plan.metrics_schema;
assert.strictEqual(schema.schema, "gb.uat.collab-two-replica.metrics.v1");
assert.deepStrictEqual(schema.required, METRICS);
for (const field of METRICS) {
  assert.strictEqual(schema.properties[field].type, "integer");
  assert.strictEqual(schema.properties[field].minimum, 0);
  assert(schema.properties[field].description.length > 20, `${field} documented`);
}
assert.deepStrictEqual(schema.pass_criteria.lost_count, { equals: 0 });
assert.deepStrictEqual(schema.pass_criteria.duplicate_count, { equals: 0 });
assert(schema.pass_criteria.recovery_time_ms.maximum > 0);
assert(schema.pass_criteria.convergence_time_ms.maximum > 0);

/* Deployment modes and blockers: no multi-writer claim without shared room
 * backend or single-writer routing. */
assert.strictEqual(plan.multi_writer_policy.cross_replica_multi_writer_claimed, false);
assert(plan.multi_writer_policy.rule.includes("shared room/presence/undo backend"));
assert(plan.multi_writer_policy.rule.includes("single-writer routing"));
const modes = plan.deployment_modes;
assert.strictEqual(modes.shared_room_backend.implemented, false);
assert.strictEqual(modes.shared_room_backend.supported, false);
assert.strictEqual(modes.shared_room_backend.cross_replica_multi_writer_claimed, false);
assert.strictEqual(modes.unrouted_multi_replica.supported, false);
assert.strictEqual(modes.single_writer_routing.cross_replica_multi_writer_claimed, false);
assert.strictEqual(modes.single_process.two_replica, false);
const blockers = new Map(plan.blockers.map((item) => [item.id, item]));
assert(blockers.has("shared-room-backend"), "shared room blocker documented");
assert(blockers.has("sticky-sessions-unsupported"), "sticky-session blocker documented");
assert(blockers.has("live-controls-not-in-offline-lane"), "offline-lane blocker documented");
assert(blockers.get("sticky-sessions-unsupported").blocker.includes("sticky_sessions"));
assert(plan.preconditions.length >= 6, "preconditions documented");

/* Dry-run is safe, non-executing and deterministic. */
const dryText = run(["--dry-run"]);
assert.strictEqual(run(["--dry-run"]), dryText, "dry-run JSON is deterministic");
const dry = JSON.parse(dryText);
assert.strictEqual(dry.schema, "gb.uat.collab-two-replica.dry-run.v1");
assert.strictEqual(dry.mode, "dry_run");
assert.strictEqual(dry.execution, "not_executed");
assert.strictEqual(dry.network_used, false);
assert.strictEqual(dry.live_uat_claimed, false);
assert.strictEqual(dry.plan_valid, true);
assert.deepStrictEqual(dry.validation_errors, []);
assert.strictEqual(dry.plan_sha256,
  crypto.createHash("sha256").update(planText, "utf8").digest("hex"));
assert.deepStrictEqual(dry.selected_apps, APPS);
assert.strictEqual(dry.scenario_count, 3);
assert.strictEqual(dry.step_count, steps.length);
assert.strictEqual(dry.routing_summary.sessions, 6);
assert.strictEqual(dry.cross_replica_multi_writer_claimed, false);
assert.strictEqual(dry.live_execution_status, "not-implemented-in-offline-lane");
inspectSecrets(dryText);

/* Subset filtering remains deterministic and keeps the sixth reader. */
const docsPlan = JSON.parse(run(["--plan", "--apps", "docs"]));
assert.deepStrictEqual(docsPlan.apps, ["docs"]);
assert.deepStrictEqual(Object.keys(docsPlan.scenario_matrix), ["docs"]);
assert.strictEqual(docsPlan.routing.participants.length, 6);
assert.strictEqual(docsPlan.routing.summary.routes, 6);

console.log("PASS: #3716 two-replica collaboration harness offline contract");
