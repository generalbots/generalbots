#!/usr/bin/env node
"use strict";

/* #4757 — Migration MVP offline contract:
 * export bundle dry run/apply/report/audit, resumable ZIP job pause/resume
 * review controls, deterministic scoped fixture and 10-locale parity.
 * Run: node botui/ui/suite/migration/tests/issue_4757_migration_offline.js */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var ROOT = path.resolve(__dirname, "../../../../..");
function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }

// Backend contract: fixture route + direct import + worker review routes.
var handlers = read("botserver/src/main_module/migration/handlers.rs");
[
  '"/api/migration/import"',
  '"/api/migration/import/:import_id/apply"',
  '"/api/migration/import/:import_id/report"',
  '"/api/migration/import/:import_id/audit"',
  '"/api/migration/fixture"',
  '"/api/migrations/:job_id/pause"',
  '"/api/migrations/:job_id/events"',
  '"/api/migrations/:job_id/resume"',
  '"/api/migrations/:job_id/resume-preview"',
  '"/api/migrations/:job_id/retry"'
].forEach(function (needle) {
  assert.ok(handlers.indexOf(needle) !== -1, "migration route missing: " + needle);
});
var events = read("botserver/src/main_module/migration/events.rs");
[
  "engine_routes::scope(&state, &headers, &user, &query)",
  "MigrationStore::get_job(",
  '"kind": "snapshot"',
  "JobState::Done | JobState::Failed | JobState::RolledBack",
  "KeepAlive::default()"
].forEach(function (needle) {
  assert.ok(events.indexOf(needle) !== -1, "migration event stream missing: " + needle);
});
var engineRoutes = read("botserver/src/main_module/migration/engine_routes.rs");
[
  "let db_admin = crate::security::user_role::resolve_user_role(&state.conn, user.user_id)",
  "let is_admin = user.is_admin() || user.is_super_admin() || db_admin;",
  "if resolved.user_id != user.user_id"
].forEach(function (needle) {
  assert.ok(engineRoutes.indexOf(needle) !== -1, "migration admin scope missing: " + needle);
});
assert.ok(engineRoutes.indexOf("user.organization_id != Some(resolved.org_id)") === -1,
  "migration admin scope must not reject an admin for an optional login organization");

var fixture = read("botserver/src/main_module/migration/fixture.rs");
[
  "pub(super) fn fixture_import_id",
  'format!("migration-fixture:{org_id}:{branch_id}:{bot_id}:{mode}")',
  "pub(super) fn sample_bundle_bytes",
  "zip::CompressionMethod::Stored",
  ".last_modified_time(fixed)",
  "apply::record_dry_run",
  "bundle_worker::register",
  "bundle_worker::is_registered",
  "stored_verification",
  "resolve_scope"
].forEach(function (needle) {
  assert.ok(fixture.indexOf(needle) !== -1, "fixture contract missing: " + needle);
});
["unwrap(", "expect(", "panic!", "todo!", "unimplemented!", "#[allow"].forEach(function (forbidden) {
  assert.ok(fixture.indexOf(forbidden) === -1, "fixture must not contain " + forbidden);
});
assert.ok(fixture.indexOf("if verification.is_none() && existing_plan.is_none()") !== -1,
  "fixture writes only when no stored import exists");
assert.ok(fixture.indexOf("if resumable && verification.is_none()") !== -1,
  "fixture does not register a job over an applied import");

var plan = read("botserver/src/main_module/migration/plan.rs");
assert.ok(plan.indexOf("pub struct DryRunPlan") !== -1);
assert.ok(plan.indexOf("#[derive(Debug, Clone, Serialize, Deserialize)]\npub struct DryRunPlan") !== -1,
  "DryRunPlan can be read back from the stored dry-run report");
var audit = read("botserver/src/main_module/migration/audit.rs");
assert.ok(audit.indexOf("keys.sort();") !== -1, "audit events are returned oldest first");

// UI contract: direct import + fixture controls + worker review controls.
var html = read("botui/ui/suite/migration/migration.html");
[
  "/suite/migration/modules/07i_bundle_import.js",
  "/suite/migration/modules/07i2_bundle_render.js",
  "/suite/migration/modules/07h_exec_mount.js"
].forEach(function (asset) {
  assert.ok(html.indexOf(asset) !== -1, "migration.html loads " + asset);
});
var template = read("botui/ui/suite/migration/modules/07g2_exec_template.js");
[
  "data-exec-bundle-direct",
  'data-exec-fixture="export"',
  'data-exec-fixture="zip-job"',
  'data-exec-import-action="apply"',
  'data-exec-import-action="report"',
  'data-exec-import-action="audit"',
  "data-exec-import-summary"
].forEach(function (needle) {
  assert.ok(template.indexOf(needle) !== -1, "run template missing " + needle);
});
assert.ok(template.indexOf("migration-bundle-dryrun") !== -1);
assert.ok(template.indexOf("migration-bundle-apply") !== -1);
assert.ok(template.indexOf("migration-bundle-audit") !== -1);
var mount = read("botui/ui/suite/migration/modules/07h_exec_mount.js");
assert.ok(mount.indexOf("M.bundleImport.wire(root)") !== -1);
assert.ok(mount.indexOf("M.bundleImport.render()") !== -1);
var api = read("botui/ui/suite/migration/modules/02_api.js");
assert.ok(api.indexOf('var engineRoute = path === BASE || path.indexOf(BASE + "/") === 0;') !== -1,
  "singular /api/migration routes are not misreported as a missing migration engine");
var review = read("botui/ui/suite/migration/modules/07e2_resume_review.js");
assert.ok(review.indexOf("M.execApi.resumePreview()") !== -1);
assert.ok(review.indexOf("M.execControls.resume(versions)") !== -1);

// Locale parity and placeholders across all ten catalogs.
var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
function parseFtl(rel) {
  var map = Object.create(null);
  read(rel).split(/\r?\n/).forEach(function (line, index) {
    if (!line || line.charAt(0) === "#") return;
    var match = /^([a-z0-9-]+)\s*=\s*(.*)$/.exec(line);
    if (!match) return;
    assert.ok(!map[match[1]], rel + " duplicate key " + match[1] + " at line " + (index + 1));
    assert.ok(String(match[2]).trim().length > 0, rel + " blank value for " + match[1]);
    assert.ok(!/\{\s*\$/.test(match[2]), rel + " uses non-substituting $ variable in " + match[1]);
    map[match[1]] = match[2];
  });
  return map;
}
function placeholders(text) {
  var out = [];
  var re = /\{\s*([A-Za-z0-9_-]+)\s*\}/g;
  var match;
  while ((match = re.exec(text))) out.push(match[1]);
  return out.sort().join(",");
}
var en = parseFtl("botlib/locales/en/migration.ftl");
var newKeys = [
  "migration-surface-conversation", "migration-surface-memory",
  "migration-surface-skill", "migration-surface-file",
  "migration-bundle-title", "migration-bundle-idle", "migration-bundle-dryrun",
  "migration-bundle-choose", "migration-bundle-reading", "migration-bundle-dryrun-done",
  "migration-bundle-import-title", "migration-bundle-apply", "migration-bundle-report",
  "migration-bundle-audit", "migration-bundle-applying", "migration-bundle-applied",
  "migration-bundle-report-loaded", "migration-bundle-audit-loaded",
  "migration-bundle-state-dryrun", "migration-bundle-state-verified",
  "migration-bundle-summary-dryrun", "migration-bundle-summary-verified",
  "migration-bundle-stat-total", "migration-bundle-stat-new",
  "migration-bundle-stat-duplicate", "migration-bundle-stat-imported",
  "migration-bundle-stat-failed", "migration-bundle-items-title",
  "migration-bundle-items-empty", "migration-bundle-report-title",
  "migration-bundle-report-empty", "migration-bundle-report-spot",
  "migration-bundle-report-isolation", "migration-bundle-report-isolation-clean",
  "migration-bundle-report-isolation-leak", "migration-bundle-audit-title",
  "migration-bundle-audit-empty", "migration-bundle-audit-event",
  "migration-bundle-audit-when", "migration-fixture-export", "migration-fixture-job",
  "migration-fixture-export-ready", "migration-fixture-job-ready"
];
newKeys.forEach(function (key) {
  assert.ok(en[key], "English catalog includes " + key);
});
locales.forEach(function (locale) {
  var catalog = parseFtl("botlib/locales/" + locale + "/migration.ftl");
  assert.deepStrictEqual(Object.keys(catalog).sort(), Object.keys(en).sort(),
    "locale key set matches English: " + locale);
  Object.keys(en).forEach(function (key) {
    assert.strictEqual(placeholders(catalog[key]), placeholders(en[key]),
      locale + " placeholder mismatch for " + key);
  });
});

// Load the new modules into a small VM and exercise the direct import flow.
function element(tag) {
  var node = {
    tagName: String(tag || "div").toUpperCase(),
    className: "",
    textContent: "",
    disabled: false,
    hidden: false,
    children: [],
    attributes: {},
    files: [],
    style: {},
    appendChild: function (child) { this.children.push(child); return child; },
    setAttribute: function (name, value) { this.attributes[name] = String(value); },
    getAttribute: function (name) { return this.attributes[name]; },
    removeAttribute: function (name) { delete this.attributes[name]; },
    addEventListener: function (type, fn) { this["on" + type] = fn; },
    closest: function () { return null; },
    querySelector: function () { return null; }
  };
  return node;
}
var nodes = {};
[
  "[data-exec-import]", "[data-exec-bundle-form]", "[data-exec-import-state]",
  "[data-exec-import-pill]", "[data-exec-import-summary]", "[data-exec-import-stats]",
  "[data-exec-import-items]", "[data-exec-import-report]", "[data-exec-import-audit]",
  '[data-exec-import-action="apply"]', '[data-exec-import-action="report"]',
  '[data-exec-import-action="audit"]', "[data-status]"
].forEach(function (selector) { nodes[selector] = element("div"); });
var rootNode = element("section");
var calls = [];
var statuses = [];
var streamConnects = 0;
var context = {
  console: console,
  Promise: Promise,
  Number: Number,
  Array: Array,
  String: String,
  JSON: JSON,
  Math: Math,
  isFinite: isFinite,
  encodeURIComponent: encodeURIComponent,
  setTimeout: setTimeout,
  clearTimeout: clearTimeout,
  window: null,
  document: {
    querySelector: function (selector) {
      if (selector === "[data-exec-bundle-file]") {
        if (!nodes[selector]) nodes[selector] = element("input");
        return nodes[selector];
      }
      return nodes[selector] || null;
    },
    querySelectorAll: function () { return []; }
  }
};
context.window = context;
context.window.GBMigration = {
  state: { source: "live", jobId: null },
  t: function (key, fallback, params) {
    var text = fallback === undefined ? key : String(fallback);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.replace(new RegExp("\\{\\s*" + name + "\\s*\\}", "g"), String(params[name]));
      });
    }
    return text;
  },
  fmtInt: function (value) { return String(value); },
  surfaceLabel: function (name) { return name; },
  status: function (message, tone) { statuses.push({ message: message, tone: tone }); },
  el: function (tag) { return element(tag); },
  api: {
    request: function (route, options) {
      calls.push({ route: route, options: options });
      if (route === "/api/migration/import") {
        return Promise.resolve({
          import_id: "11111111-1111-1111-1111-111111111111",
          phase: "dry-run",
          dry_run: {
            totals: { total: 2, new: 2, duplicate: 0, rejected: 0, imported: 0, skipped: 0, failed: 0 },
            items: [{ kind: "conversation", source_key: "conversation-a", status: "new", label: "A" }]
          }
        });
      }
      if (route === "/api/migration/fixture") {
        var resumable = options.body && options.body.resumable === true;
        return Promise.resolve({
          fixture: "migration-sample",
          mode: resumable ? "zip-job" : "export",
          import_id: resumable ? "22222222-2222-2222-2222-222222222222" : "11111111-1111-1111-1111-111111111111",
          job_id: resumable ? "22222222-2222-2222-2222-222222222222" : null,
          resumable: resumable,
          phase: "dry-run",
          dry_run: {
            totals: { total: 1, new: 1, duplicate: 0, rejected: 0, imported: 0, skipped: 0, failed: 0 },
            items: [{ kind: "memory", source_key: "memory-a", status: "new", label: "M" }]
          }
        });
      }
      if (route.indexOf("/apply") !== -1) {
        return Promise.resolve({
          import_id: "11111111-1111-1111-1111-111111111111",
          phase: "verification",
          verification: {
            phase: "verification", source: "sample assistant",
            totals: { total: 2, imported: 2, skipped: 0, failed: 0 },
            items: [{ kind: "conversation", source_key: "conversation-a", status: "imported" }],
            spot_checks: [{ matches: true }],
            isolation: { clean: true }
          }
        });
      }
      if (route.indexOf("/report") !== -1) {
        return Promise.resolve({ phase: "verification", source: "sample assistant",
          totals: { total: 2, imported: 2, skipped: 0, failed: 0 }, items: [] });
      }
      if (route.indexOf("/audit") !== -1) {
        return Promise.resolve({ import_id: "11111111-1111-1111-1111-111111111111",
          events: [{ event: "dry-run", recorded_at: "2026-01-01T00:00:00Z", source: "sample assistant", totals: { total: 2 } }] });
      }
      return Promise.resolve({});
    },
    describe: function (error) { return "error:" + (error.status || "unknown"); }
  },
  execStream: { connect: function () { streamConnects += 1; return Promise.resolve(true); } },
  resumeReview: { close: function () {} }
};
vm.createContext(context);
vm.runInContext(read("botui/ui/suite/migration/modules/07i_bundle_import.js"), context);
vm.runInContext(read("botui/ui/suite/migration/modules/07i2_bundle_render.js"), context);
var BI = context.window.GBMigration.bundleImport;
assert.ok(BI && BI.state, "bundle import module loaded");
BI.wire(rootNode);
assert.ok(rootNode.onclick, "bundle import panel is wired for delegated clicks");

(async function main() {
  var fixtureInput = { size: 12, name: "sample.zip" };
  // Direct dry run via the fixture button path.
  await BI.seedFixture("export");
  assert.strictEqual(BI.state.importId, "11111111-1111-1111-1111-111111111111");
  assert.strictEqual(BI.state.resumable, false);
  assert.strictEqual(BI.state.dryRun.totals.total, 1);
  assert.strictEqual(nodes['[data-exec-import-action="apply"]'].disabled, false,
    "apply is enabled after a direct dry run");
  assert.strictEqual(nodes['[data-exec-import-action="report"]'].disabled, false);
  assert.strictEqual(nodes['[data-exec-import-action="audit"]'].disabled, false);
  assert.strictEqual(nodes["[data-exec-import]"].hidden, false);

  await BI.apply();
  assert.strictEqual(BI.state.verification.phase, "verification");
  assert.strictEqual(nodes['[data-exec-import-action="apply"]'].disabled, true,
    "apply is disabled after verification");
  assert.strictEqual(BI.state.report.spot_checks.length, 1);
  await BI.loadReport();
  assert.strictEqual(BI.state.report.phase, "verification");
  await BI.loadAudit();
  assert.strictEqual(BI.state.audit.length, 1);
  assert.strictEqual(BI.state.audit[0].event, "dry-run");

  // Resumable ZIP fixture selects the job and connects the stream.
  await BI.seedFixture("zip-job");
  assert.strictEqual(context.window.GBMigration.state.jobId, "22222222-2222-2222-2222-222222222222");
  assert.strictEqual(streamConnects, 1);
  assert.strictEqual(BI.state.resumable, true);
  assert.strictEqual(nodes['[data-exec-import-action="apply"]'].disabled, true,
    "a resumable ZIP job is controlled from the job actions, not direct apply");

  // Direct upload uses resumable:false and stays on the direct flow.
  context.document.querySelector("[data-exec-bundle-file]").files = [fixtureInput];
  context.FileReader = function () {
    var self = this;
    this.readAsDataURL = function () {
      self.result = "data:application/zip;base64,UEsDBA==";
      self.onload();
    };
  };
  await BI.uploadDryRun(fixtureInput);
  var uploadCall = calls.filter(function (call) { return call.route === "/api/migration/import"; }).pop();
  assert.strictEqual(uploadCall.options.body.resumable, false);
  assert.strictEqual(uploadCall.options.body.filename, "sample.zip");
  assert.strictEqual(uploadCall.options.body.bundle_base64, "UEsDBA==");
  assert.strictEqual(BI.state.importId, "11111111-1111-1111-1111-111111111111");
  assert.ok(statuses.some(function (entry) { return entry.tone === "ok"; }));

  // Stale responses are discarded after a reset.
  var slow = BI.loadAudit();
  BI.reset();
  await slow;
  assert.strictEqual(BI.state.importId, null);
  assert.strictEqual(BI.state.audit, null);
  console.log("issue_4757 migration offline checks passed");
})().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
