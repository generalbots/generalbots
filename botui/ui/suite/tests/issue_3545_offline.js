"use strict";
/*
 * #3545 — Migration plan review and the dry-run/execution distinction.
 * Run: node botui/ui/suite/tests/issue_3545_offline.js
 *
 * Offline only: the mapping module runs in the shared tiny-DOM sandbox and the
 * remaining checks read the production sources. No server, browser or cargo.
 */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var src = h.src;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var ROOT = path.resolve(__dirname, "..", "..", "..", "..");
var MIG = "migration/modules/";

function repo(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function mappingSandbox() {
  var doc = makeDocument();
  doc.querySelector = function () { return null; };
  var sandbox = makeSandbox(doc);
  sandbox.context.window.GB_MIGRATION_PREVIEW = false;
  load(MIG + "01_state.js", sandbox);
  var M = sandbox.context.GBMigration;
  M.inventory = { virtualList: function () {} };
  var invalidations = [];
  M.dryRun = { status: "none", result: null, invalidate: function (reason) { invalidations.push(reason); } };
  load(MIG + "04_mapping.js", sandbox);
  load(MIG + "04c_mapping_review.js", sandbox);
  return { sandbox: sandbox, M: M, invalidations: invalidations };
}

function payload() {
  return {
    job: {
      id: "job-3545",
      target_org: "target.example",
      source: "microsoft-365",
      map: {
        version: 4,
        rows: [
          { id: "u1", address: "a@example.com", target: "a@target.example" },
          { id: "u2", address: "b@example.com", target: "b@target.example" },
          { id: "u3", address: "c@example.com", target: "" },
          { id: "u4", address: "d@example.com", target: "d@target.example" }
        ]
      }
    }
  };
}

test("a job envelope and its map are ingested together", function () {
  var run = mappingSandbox();
  run.M.mapping.ingest(payload());
  assert(run.M.mapping.rows().length === 4, "rows were not unwrapped from the job envelope");
  assert(run.M.state.mapping.version === 4, "map version");
  assert(run.M.mapping.scope().target === "target.example", "scope target");
  assert(run.M.mapping.scope().source === "microsoft-365", "scope source");
});

test("the change summary separates new, changed, cleared, skipped and unresolved", function () {
  var run = mappingSandbox();
  run.M.mapping.ingest(payload());
  var rows = run.M.mapping.rows();
  rows[0].target = "a2@target.example";
  rows[0].action = "map";
  rows[1].target = "";
  rows[1].action = "map";
  rows[2].target = "c@target.example";
  rows[2].action = "map";
  rows[3].target = "";
  rows[3].action = "skip";
  rows[3].reason = "former staff";
  var summary = run.M.mapping.changes();
  assert(summary.added.length === 1, "new mapping not counted");
  assert(summary.changed.length === 1, "changed mapping not counted");
  assert(summary.cleared.length === 2, "cleared mappings not counted");
  assert(summary.skipped.length === 1, "skip not counted");
  assert(summary.unresolved.length === 1, "unresolved row not counted");
  assert(summary.total === 4, "total is unique changed rows: " + summary.total);
  assert(run.M.mapping.isDirty(rows[3]), "action/reason change must read as dirty");
  assert(run.M.mapping.isUnmatched(rows[3]) === false, "a skip is complete");
});

test("markDirty invalidates the prior dry run exactly once per edit", function () {
  var run = mappingSandbox();
  run.M.mapping.ingest(payload());
  run.M.mapping.markDirty("map");
  assert(run.M.state.mapping.dirty === true, "dirty flag");
  assert(run.invalidations.length === 1 && run.invalidations[0] === "map",
    "dry run was not invalidated by the edit: " + run.invalidations.join(","));
});

test("the plan review renders the source, revision, scope and validation state", function () {
  var run = mappingSandbox();
  run.M.mapping.ingest(payload());
  run.M.state.inventory.snapshotId = "snap-7";
  run.M.state.inventory.totals = { items: 12 };
  run.M.state.inventory.surfaces = [{ key: "mail" }, { key: "files" }];
  run.M.state.dryRun.status = "stale";
  assert(run.M.mappingReview.sourceText().indexOf("snap-7") !== -1, "source snapshot");
  assert(repo("botui/ui/suite/migration/migration.html").indexOf("data-plan-revision") !== -1,
    "plan revision node");
  assert(run.M.mappingReview.scopeText().indexOf("target.example") !== -1, "scope text");
  assert(run.M.mappingReview.validation().key === "stale", "stale dry run validation");
});

test("contextual chat carries the step and category only", function () {
  var run = mappingSandbox();
  run.M.state.mapping.rows = [];
  var captured = null;
  run.sandbox.context.GBEntityChat = {
    mount: function (config) { captured = config; return {}; }
  };
  run.M.mappingReview.openExplain("dryrun", "blocking");
  assert(captured, "chat handoff was not opened");
  assert(captured.context.indexOf("Dry run") !== -1, "step label");
  assert(captured.context.indexOf("Blocking") !== -1, "validation category");
  assert(captured.context.indexOf("a@example.com") === -1, "no record may travel in context");
  assert(captured.context.indexOf("/mail") === -1, "no path may travel in context");
  assert(typeof captured.recheck === "function", "access must be rechecked at handoff");
  assert(captured.question.indexOf("Explain this mapping warning") !== -1, "editable question seed");
});

// ----- production sources --------------------------------------------------

test("the mapping panel joins source inventory and destination mapping", function () {
  var html = repo("botui/ui/suite/migration/migration.html");
  assert(html.indexOf("data-plan-review") !== -1, "plan review card");
  assert(html.indexOf("data-plan-source") !== -1, "source inventory node");
  assert(html.indexOf("data-plan-mapping") !== -1, "destination mapping node");
  assert(html.indexOf("data-plan-changes") !== -1, "change summary node");
  assert(html.indexOf("data-plan-validation") !== -1, "validation state node");
  assert(html.indexOf("data-action=\"review-changes\"") !== -1, "review command");
  assert(html.indexOf("data-action=\"plan-explain\"") !== -1, "mapping warning explain command");
  assert(html.indexOf("aria-keyshortcuts=\"R\"") !== -1, "keyboard equivalent");
  assert(html.indexOf("04c_mapping_review.js") !== -1, "review module loaded");
});

test("dry run and execution are labelled as different modes", function () {
  var html = repo("botui/ui/suite/migration/migration.html");
  assert(html.indexOf("data-dryrun-mode") !== -1, "dry-run mode chip");
  var exec = src(MIG + "07d_exec_render.js");
  assert(exec.indexOf("migration-exec-mode-verified") !== -1, "verified execution label");
  assert(exec.indexOf("migration-exec-mode-dry-run") !== -1, "dry-run execution label");
  assert(exec.indexOf("migration-exec-mode-preview") !== -1, "preview is not a real run");
  var state = src(MIG + "07b_exec_state.js");
  assert(state.indexOf("classifyRun") !== -1, "one run-mode classifier");
  var stream = src(MIG + "07c_exec_stream.js");
  assert(stream.indexOf("execApi.start") === -1, "reconnect must never resubmit the job");
  assert(stream.indexOf("Last-Event-ID") !== -1, "reconnect resumes the same stream");
});

test("preview labels every view and blocks server writes", function () {
  var events = src(MIG + "06_events.js");
  assert(events.indexOf("applyPreviewState") !== -1, "preview state applier");
  assert(events.indexOf("data-preview-blocked") !== -1, "write controls are blocked");
  assert(events.indexOf("save-map") !== -1 && events.indexOf("import-map") !== -1,
    "write command names");
  assert(events.indexOf("migration-preview-panel") !== -1, "every panel gets a label");
  var review = src(MIG + "04c_mapping_review.js");
  assert(review.indexOf("GBEntityChat") !== -1, "shared chat handoff");
  assert(review.indexOf("recheck") !== -1, "access is rechecked");
  var dryrun = src(MIG + "05_dryrun.js");
  assert(dryrun.indexOf("explainButton") !== -1, "warning explains through chat");
});

test("the locale catalogs carry every new key", function () {
  var keys = [
    "migration-plan-review-title", "migration-plan-source", "migration-plan-changes",
    "migration-plan-validation-stale", "migration-review-changes",
    "migration-preview-panel", "migration-preview-write-blocked",
    "migration-chat-explain", "migration-chat-context", "migration-dryrun-mode",
    "migration-exec-mode-verified", "migration-exec-mode-dry-run"
  ];
  ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"].forEach(function (locale) {
    var text = repo("botlib/locales/" + locale + "/migration.ftl");
    keys.forEach(function (key) {
      assert(new RegExp("(^|\\n)" + key + " = ").test(text), locale + " missing " + key);
    });
  });
});

h.finish();
