"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const migrations = require("../js/cloud-migrations.js");
const root = path.resolve(__dirname, "../../../..");

test("plan payload is built from destination/options and never caller inventory", () => {
  const payload = migrations.buildPlanPayload({
    source_seller_id: "11111111-1111-1111-1111-111111111111",
    destination_org_id: "22222222-2222-2222-2222-222222222222",
    destination_branch_id: "33333333-3333-3333-3333-333333333333",
    destination_workspace_id: "44444444-4444-4444-4444-444444444444",
    provider: "hetzner",
    region: "eu-central",
    owner_id: "55555555-5555-5555-5555-555555555555",
    destination_seller_id: "66666666-6666-6666-6666-666666666666",
    secret_store_ref: "vault://private-cloud/tenant",
    approved_regions: "eu-central, us-east",
    supported_features: "workspaces,drive,xrm",
    capacity_bytes: "1000",
    compatibility_version: "2026.12",
    required_compatibility: "2026.12",
    operational_owner: "migration-ops",
    cutover_timezone: "UTC",
    estimated_downtime_secs: "900",
    recovery_objective_secs: "1800",
    retention_days: "30",
    renewed_permissions: "workspace-admin,bot-editor",
    binding_name: "llm",
    binding_source_ref: "vault://standard/llm",
    binding_destination_ref: "vault://private-cloud/llm",
    binding_approved: true,
    ownership_verified: true,
    items: [{ key: "fake" }],
    exclusions: [{ key: "fake" }],
    unsupported: [{ key: "fake" }]
  }, { id: "44444444-4444-4444-4444-444444444444" });

  assert.equal(payload.source_seller_id, "11111111-1111-1111-1111-111111111111");
  assert.equal(payload.destination.provider, "hetzner");
  assert.deepEqual(payload.destination.approved_regions, ["eu-central", "us-east"]);
  assert.equal(payload.destination.capacity_bytes, 1000);
  assert.deepEqual(payload.options.renewed_permissions, ["workspace-admin", "bot-editor"]);
  assert.equal(payload.options.credential_bindings[0].approved, true);
  assert.equal(payload.window, null);
  assert.equal(Object.prototype.hasOwnProperty.call(payload, "items"), false);
  assert.equal(Object.prototype.hasOwnProperty.call(payload, "exclusions"), false);
  assert.equal(Object.prototype.hasOwnProperty.call(payload, "unsupported"), false);
  assert.equal(payload.id, undefined);
});

test("plan preview renders server counts, preflight checks, exclusions and unsupported items", () => {
  const html = migrations.renderPlanPreview("org", "ws", {
    job: { id: "job-1" },
    review: {
      plan_revision: "rev-1",
      manifest_sha256: "abc123",
      copy_size_bytes: 2185,
      estimated_downtime_secs: 900,
      item_counts: { bots: 1, drive_objects: 2 },
      preflight: {
        ready: true,
        checks: [{ id: "tenant_isolation", state: "ready", evidence: "3 item(s)" }]
      },
      exclusions: [{ category: "integrations", key: "integration:a", reason: "secret" }],
      unsupported_dependencies: [{ category: "drive_objects", key: "drive:bad", reason: "symlink" }]
    }
  });
  assert.match(html, /data-plan-job="job-1"/);
  assert.match(html, /drive_objects/);
  assert.match(html, /tenant_isolation/);
  assert.match(html, /integration:a/);
  assert.match(html, /drive:bad/);
  assert.match(html, /hx-get="\/cloud\/partials\/migrations\/status\/org\/ws\/job-1"/);
});

test("Cloud migration page wires HTMX status, approvals, resume and rollback controls", () => {
  const page = fs.readFileSync(path.join(root, "botui/ui/cloud/migrations.html"), "utf8");
  const js = fs.readFileSync(path.join(root, "botui/ui/cloud/js/cloud-migrations.js"), "utf8");
  const sidebar = fs.readFileSync(path.join(root, "botui/ui/cloud/partials/sidebar.html"), "utf8");
  assert.match(page, /cloud-migrations\.js/);
  assert.match(page, /htmx\.min\.js/);
  assert.match(page, /id="migration-status"/);
  assert.match(page, /data-i18n="cloud-migrations-plan-submit"/);
  assert.match(page, /data-i18n="cloud-migrations-status-section"/);
  assert.match(page, /<meta name="viewport"/);
  assert.match(js, /cloud\/partials\/migrations\/status\//);
  assert.match(js, /cloud\/partials\/migrations\/list\//);
  assert.match(js, /\/migrations/);
  assert.match(sidebar, /href="\/migrations"/);
  assert.match(sidebar, /href="\/private-cloud"/);
});

test("server plan uses the workspace collector and ignores caller inventory", () => {
  const api = fs.readFileSync(path.join(root, "botserver/crates/botcloud/src/workspace_migration/api.rs"), "utf8");
  const collector = fs.readFileSync(path.join(root, "botserver/crates/botcloud/src/workspace_migration/collector.rs"), "utf8");
  const bodyStart = api.indexOf("pub struct PlanMigrationBody");
  const bodyEnd = api.indexOf("}", bodyStart);
  const body = api.slice(bodyStart, bodyEnd);
  assert.doesNotMatch(body, /items\s*:/);
  assert.doesNotMatch(body, /exclusions\s*:/);
  assert.doesNotMatch(body, /unsupported\s*:/);
  assert.match(api, /collect_inventory\(&mut conn, &source, now\)/);
  for (const table of [
    "drive_files", "xrm_contacts", "xrm_accounts", "xrm_deals", "user_organizations",
    "workspace_members", "agent_schedules", "system_automations", "scheduled_emails",
    "scheduled_meetings", "bot_configuration"
  ]) {
    assert.ok(collector.includes(table), `collector missing ${table}`);
  }
  assert.match(collector, /secret_bearing_key/);
  assert.match(collector, /UnsupportedData/);
});

test("migration HTMX fragment carries localized accessible controls", () => {
  const fragment = fs.readFileSync(path.join(root, "botserver/crates/botcloud/src/workspace_migration/fragment.rs"), "utf8");
  const cloud = fs.readFileSync(path.join(root, "botui/src/ui_server/cloud.rs"), "utf8");
  const proxy = fs.readFileSync(path.join(root, "botui/src/ui_server/mod.rs"), "utf8");
  for (const action of [
    "approve", "backup", "rehearse", "copy_snapshot", "copy_delta", "verify",
    "freeze", "cutover", "accept", "rollback_before_writes", "rollback_after_writes",
    "pause", "resume", "decommission", "revise_manifest"
  ]) {
    assert.ok(fragment.includes(`\"${action}\"`), `fragment missing ${action}`);
  }
  assert.match(fragment, /aria-live=\\"polite\\"/);
  assert.match(fragment, /data-i18n=\\"cloud-migrations-status-title\\"/);
  assert.match(fragment, /hx-post=\\"\/cloud\/partials\/migrations\/action\\"/);
  assert.match(cloud, /rest\.starts_with\("migrations\/"\)/);
  assert.match(proxy, /\/cloud\/partials\/migrations\/action/);
});

test("all ten locales define the workspace migration keys", () => {
  const keys = [
    "cloud-migrations-title", "cloud-migrations-plan-title", "cloud-migrations-approve",
    "cloud-migrations-pause", "cloud-migrations-resume", "cloud-migrations-rehearse",
    "cloud-migrations-copy-snapshot", "cloud-migrations-verify", "cloud-migrations-rollback-before",
    "cloud-migrations-rollback-after", "cloud-migrations-decommission",
    "cloud-migrations-phase-rehearsal-failed"
  ];
  for (const locale of ["en", "es", "fr", "de", "it", "pt-BR", "ru", "ja", "ko", "zh-CN"]) {
    const file = path.join(root, "botlib/locales", locale, "cloud-migrations.ftl");
    const text = fs.readFileSync(file, "utf8");
    for (const key of keys) {
      assert.ok(text.includes(key + " = "), `${locale} missing ${key}`);
    }
  }
});
