"use strict";

/* Migration cutover — preview fixture (RIG / REVIEW ONLY).
 *
 * Selected only when window.GB_MIGRATION_PREVIEW === true, exactly like
 * 00_preview.js and 07_exec_preview.js: the suite shell never sets the flag.
 * The migration engine (#3124) has not landed, so `/api/migrations/<id>/cutover`
 * answers 404 today; this fixture lets the cutover view be reviewed and
 * screenshotted meanwhile, with the preview banner visible.
 *
 * Placeholder data only. Nothing here is a real job, tenant or signature.
 */

(function (namespace) {
  var M = namespace;

  function clone(value) {
    return JSON.parse(JSON.stringify(value));
  }

  var document = {
    id: "job-preview",
    state: "cutover",
    gates: [
      { id: "inventory", state: "ready", evidence: "Snapshot snap-0007 captured 2026-12-08 09:12." },
      { id: "identity", state: "ready", evidence: "Every source user is mapped or skipped with a reason." },
      { id: "dryrun", state: "ready", evidence: "Dry run reported Go with 4 accepted warnings." },
      { id: "seed", state: "ready", evidence: "Seed finished; 2 dead letters, threshold 10." },
      { id: "verification", state: "blocked", evidence: "Verification sample not run after the last delta." },
      { id: "drill", state: "ready", evidence: "Rehearsal 2026-12-06 restored routing in 41 minutes." },
      { id: "approvers", state: "ready", evidence: "Two SuperAdmins recorded their decision." }
    ],
    approvals_required: 2,
    approvals: [
      { approver: "operator@example.com", role: "SuperAdmin", decision: "approved", at: "2026-12-08T10:02:00Z" },
      { approver: "deputy@example.com", role: "SuperAdmin", decision: "approved", at: "2026-12-08T10:14:00Z" }
    ],
    freeze: {
      state: "scheduled",
      cutoff_at: new Date(Date.now() + 4 * 3600 * 1000).toISOString(),
      source_writable: false,
      notified: [{ recipient: "ops@example.com", status: "sent" }]
    },
    delta: {
      passes: [{ pass: 1, at: "2026-12-08T18:04:00Z", created: 12, updated: 31, deleted: 2 }],
      unprocessed: 0,
      changes: [
        { item: "mail/msg-00418", surface: "mail", action: "created" },
        { item: "files/drive-02/report.xlsx", surface: "files", action: "updated" }
      ]
    },
    switch: {
      state: "running",
      surfaces: [
        { surface: "mail", state: "done", checks: [{ id: "inbound-a" }, { id: "outbound-a" }] },
        { surface: "identity", state: "done", checks: [{ id: "sso" }] },
        { surface: "files", state: "running", checks: [] }
      ]
    },
    verification: {
      state: "running",
      counts: [
        { surface: "mail", source: 48210, target: 48210 },
        { surface: "files", source: 25480, target: 25479 },
        { surface: "identity", source: 214, target: 214 }
      ],
      checksums: { sampled: 500, matched: 498, mismatched: 2 },
      opens: [{ id: "mail" }, { id: "attachment" }, { id: "event" }, { id: "file" }],
      permissions: { second_user: true, guest: false },
      exceptions: [{ code: "item_too_large", owner: "ops@example.com", expires_at: "2026-12-30" }],
      report: {}
    },
    rollback_impact: {
      cutover_at: "2026-12-08T18:00:00Z",
      assessed_at: new Date().toISOString(),
      cutover_revision: "fixture-1",
      ledger_revision: "fixture-ledger-1",
      observation_id: "00000000-0000-4000-8000-000000000117",
      coverage: "complete",
      surfaces: ["mail", "files"],
      counts: { destination_only: 2, source_only: 0, conflicts: 3, unchanged: 4 },
      review: {
        owner: "ops@example.com",
        state: "open",
        groups: {
          destination_only: { owner: "files-owner@example.com", state: "in_progress" },
          conflicts: { owner: "data-steward@example.com", state: "open" },
          unknown: { owner: "ops@example.com", state: "open" }
        }
      }
    },
    rollback: {
      window_hours: 72,
      armed: true,
      deadline: "2026-12-11T18:00:00Z",
      drill: { state: "passed", at: "2026-12-06T15:00:00Z", rto_minutes: 41 },
      last: null
    },
    decommission: { available: false, retention_days: 30 },
    coexistence: { mode: "scheduled", last_import_at: "2026-12-08T21:00:00Z", last_import_files: 148 }
  };

  function apply(section, patch) {
    Object.keys(patch || {}).forEach(function (key) {
      document[section][key] = patch[key];
    });
    return clone(document);
  }

  window.GBMigrationCutoverPreview = {
    load: function () { return Promise.resolve(clone(document)); },
    freeze: function (body) {
      document.freeze.state = "scheduled";
      document.freeze.cutoff_at = (body && body.cutoff_at) || document.freeze.cutoff_at;
      return Promise.resolve(clone(document));
    },
    "final-delta": function () { return Promise.resolve(clone(document)); },
    approve: function (body) {
      document.approvals.push({
        approver: "preview@example.com",
        role: "SuperAdmin",
        decision: (body && body.decision) || "approved",
        at: "2026-12-08T12:30:00Z"
      });
      return Promise.resolve(clone(document));
    },
    switch: function () {
      return Promise.resolve(apply("switch", { state: "running" }));
    },
    verify: function () {
      return Promise.resolve(apply("verification", { state: "running" }));
    },
    rollback: function () {
      document.rollback.armed = false;
      document.rollback.last = { at: "2026-12-08T19:00:00Z", actor: "preview@example.com" };
      return Promise.resolve(clone(document));
    },
    decommission: function () {
      return Promise.resolve(apply("decommission", { available: true }));
    },
    report: function (kind) {
      return Promise.resolve({ url: "#preview-report-" + kind });
    }
  };

  M.cutoverPreview = window.GBMigrationCutoverPreview;
})(window.GBMigration = window.GBMigration || {});
