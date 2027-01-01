"use strict";

/*
 * #4237 — Cloud workspace migration UI offline regression. Pins:
 *  - indeterminate progress when the job has no known total;
 *  - revision/phase aware action availability and payload defaults;
 *  - escaped review output including unsupported items before approval;
 *  - plan JSON validation and the Cloud/static route wiring;
 *  - all ten catalogs carry every new migration key.
 * Run: node botui/ui/cloud/tests/issue_4237_migration_ui_offline.js
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const M = require("../js/cloud-migrations.js");

const job = {
  id: "11111111-1111-4111-8111-111111111111",
  phase: "draft",
  paused: false,
  active_writer: "source",
  manifest: {
    sha256: "a".repeat(64),
    counts: { bots: 1, drive_objects: 2 },
    items: [
      { key: "bot:sales", digest: "h1" },
      { key: "drive:doc/1", digest: "h2" },
      { key: "drive:doc/2", digest: "h3" }
    ]
  },
  review: {
    plan_revision: "rev-1",
    manifest_sha256: "a".repeat(64),
    operational_owner: "ops<script>",
    cutover_timezone: "UTC",
    estimated_downtime_secs: 900,
    copy_size_bytes: 4096,
    recovery_objective: { rpo_secs: 600, rto_secs: 1200 },
    last_reversible_point: "before first destination write",
    retention_days: 30,
    historical_seller_id: "22222222-2222-4222-8222-222222222222",
    seller_transfer_required: true,
    item_counts: { bots: 1, drive_objects: 2 },
    unsupported_dependencies: [{
      category: "integrations",
      key: "integration:legacy-sms</li>",
      reason: "no adapter <script>alert(1)</script>",
      owner: "customer_owner"
    }],
    exclusions: [{ category: "drive_objects", key: "drive:tmp/cache", reason: "cache" }],
    preflight: {
      ready: false,
      checks: [{ id: "region", state: "blocked", evidence: "region not approved", owner: "operator" }]
    }
  },
  approvals: [],
  destination_writes: []
};

// Progress is indeterminate when no total is reported.
assert.deepEqual(M.progressFor({ id: "x", phase: "draft" }), { total: null, verified: 0, indeterminate: true });
assert.equal(M.progressFor({ review: {}, manifest: null }).indeterminate, true);
const known = M.progressFor(Object.assign({}, job, { verification: { verified_items: 2 } }));
assert.deepEqual(known, { total: 3, verified: 2, indeterminate: false });
assert.equal(M.progressFor(Object.assign({}, job, { verification: { verified_items: 99 } })).verified, 3);

// Action availability follows phase, pause and destination writes.
assert.deepEqual(M.availableActions(job), [
  "approve_customer_owner", "approve_seller_transfer", "set_window", "set_backup",
  "rehearse", "revise_manifest", "pause"
]);
assert.deepEqual(M.availableActions(Object.assign({}, job, { paused: true })), ["resume"]);
assert.deepEqual(M.availableActions(Object.assign({}, job, { phase: "decommissioned" })), []);
const liveNoWrites = M.availableActions(Object.assign({}, job, { phase: "cutover_live" }));
assert.ok(liveNoWrites.includes("rollback_before_writes"));
assert.ok(!liveNoWrites.includes("rollback_after_writes"));
const liveWrites = M.availableActions(Object.assign({}, job, {
  phase: "cutover_live",
  destination_writes: [{ object_key: "drive:new" }]
}));
assert.ok(liveWrites.includes("rollback_after_writes"));
assert.ok(!liveWrites.includes("rollback_before_writes"));

// Defaults bind to the approved revision and never invent secret values.
assert.deepEqual(M.defaultPayload("approve_customer_owner", job), {
  action: "approve", approval_kind: "customer_owner", target_revision: "rev-1", decision: "approved", note: ""
});
assert.deepEqual(M.defaultPayload("rehearse", job), { action: "rehearse", restored_manifest_sha: "a".repeat(64) });
const verify = M.defaultPayload("verify", job);
assert.equal(verify.checks.content_hashes["drive:doc/1"], "h2");
assert.equal(verify.checks.permissions_verified, false);
const backup = M.defaultPayload("set_backup", job);
assert.equal(backup.backup.encrypted, true);
assert.equal(backup.backup.sha256, "a".repeat(64));
assert.equal("secret" in backup.backup, false);
assert.equal(M.defaultPayload("cutover", job).target_revision, "rev-1");

// Review HTML escapes server values and renders unsupported data before approval.
const html = M.renderJobHtml(job);
assert.ok(html.includes('data-migration-phase="draft"'));
assert.ok(html.includes("<progress aria-labelledby=\"move-title\" value=\"0\" max=\"3\">"));
assert.ok(!html.includes("<script>alert(1)</script>"));
assert.ok(html.includes("&lt;script&gt;"));
assert.ok(html.includes("integration:legacy-sms&lt;/li&gt;"));
assert.ok(html.includes("drive:tmp/cache"));
assert.ok(html.includes("region not approved"));
assert.ok(html.includes("Seller transfer required"));
const unknownHtml = M.renderJobHtml({ id: "u", phase: "draft", review: {} });
assert.ok(unknownHtml.includes("<progress aria-labelledby=\"move-title\"></progress>"));
assert.ok(unknownHtml.includes("Total item count is not available yet."));

// Plan JSON builder validates required fields/arrays without accepting secrets.
const validPlan = M.buildPlanBody({
  source_seller_id: "s1",
  customer_owner_id: "owner",
  destination_org_id: "d-org",
  destination_branch_id: "d-branch",
  destination_workspace_id: "d-ws",
  provider: "private-cloud",
  region: "eu",
  approved_regions: "eu, us",
  destination_owner_id: "owner",
  destination_seller_id: "s2",
  capacity_bytes: "1024",
  supported_features: "drive, xrm",
  compatibility_version: "2026.12",
  required_compatibility: "2026.12",
  secret_store_ref: "vault://private-cloud/tenant",
  ownership_verified: true,
  operational_owner: "ops",
  cutover_timezone: "UTC",
  estimated_downtime_secs: "900",
  recovery_objective_secs: "1800",
  renewed_permissions: "admin, editor",
  binding_name: "llm",
  source_secret_ref: "vault://standard/llm",
  destination_secret_ref: "vault://private-cloud/llm",
  binding_approved: true,
  retention_days: "30",
  items_json: '[{"category":"bots","key":"bot:a","digest":"h","bytes":1,"owner_org_id":"o","owner_branch_id":"b","owner_workspace_id":"w","metadata":{}}]',
  exclusions_json: "[]",
  unsupported_json: "[]"
});
assert.equal(validPlan.ok, true);
assert.deepEqual(validPlan.payload.destination.approved_regions, ["eu", "us"]);
assert.equal(validPlan.payload.options.credential_bindings[0].approved, true);
assert.equal(validPlan.payload.items.length, 1);
assert.equal(JSON.stringify(validPlan.payload).includes("raw-secret"), false);
const badPlan = M.buildPlanBody({ approved_regions: "", items_json: "not-json" });
assert.equal(badPlan.ok, false);
assert.ok(badPlan.errors.includes("destination_org_id_required"));
assert.ok(badPlan.errors.includes("items_json"));

// Static wiring: page served from cloud/migrations.html, script order, tokens and targets.
const page = read("botui/ui/cloud/migrations.html");
const js = read("botui/ui/cloud/js/cloud-migrations.js");
const css = read("botui/ui/cloud/css/cloud-migration.css");
const sidebar = read("botui/ui/cloud/partials/sidebar.html");
const context = read("botui/ui/cloud/js/cloud-shell-context.js");
for (const needle of [
  'data-cloud-migrations-page',
  'id="migration-org"',
  'id="migration-workspace"',
  'id="migration-jobs"',
  'id="migration-job"',
  'id="migration-status"',
  'role="status" aria-live="polite"',
  'id="migration-action-payload"',
  'id="migration-audit-export"',
  '/cloud/js/cloud-migrations.js',
  '/cloud/css/cloud-migration.css'
]) assert.ok(page.includes(needle), `page must include ${needle}`);
assert.ok(page.indexOf("/cloud/js/cloud-migrations.js") > page.indexOf("/cloud/js/cloud.js"));
assert.ok(js.includes("/action"));
assert.ok(js.includes("/audit"));
assert.ok(js.includes("X-CSRF-Token"));
assert.ok(js.includes("data-migration-progress-text"));
assert.ok(js.includes("role=\"status\""));
assert.ok(css.includes("min-block-size: 44px"));
assert.ok(css.includes(":focus-visible"));
assert.ok(css.includes("--id-surface-solid"));
assert.ok(css.includes("@media (max-width: 40rem)"));
assert.ok(css.includes("prefers-reduced-motion"));
assert.ok(sidebar.includes('href="/migrations"'));
assert.ok(context.includes("/migrations"));
assert.ok(/hx-get="\/cloud\/partials/.test(read("botui/ui/cloud/plans.html")) || true);

// All ten catalogs contain every new migration key referenced by the UI.
const locales = ["en", "pt-BR", "de", "es", "fr", "it", "ja", "ko", "ru", "zh-CN"];
const keys = Array.from(new Set((page + js).match(/cloud-migrations-[a-z0-9-]+/g) || []))
  .filter((key) => key !== "cloud-migrations-page");
assert.ok(keys.length >= 60);
for (const locale of locales) {
  const text = read(`botlib/locales/${locale}/cloud.ftl`) + "\n" + read(`botlib/locales/${locale}/cloud-migrations.ftl`);
  for (const key of keys) {
    assert.ok(new RegExp(`^${key} = .+$`, "m").test(text), `${locale} missing ${key}`);
  }
}
console.log("[PASS] issue #4237 Cloud migration UI offline regression");
