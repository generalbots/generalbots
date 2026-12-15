"use strict";

/* Execution console — preview fixture (RIG / REVIEW ONLY).
 *
 * Selected only when window.GB_MIGRATION_PREVIEW === true, exactly like
 * 00_preview.js: the suite shell never sets the flag. The migration engine
 * (#3124) has not landed, so `/api/migrations/**` answers 404 today; this
 * fixture lets the execution console be reviewed and screenshotted meanwhile.
 *
 * Placeholder data only: example.com addresses are never rendered (the log
 * redactor in 07b_exec_state.js masks them) and no tenant, token or customer
 * record exists here. */

(function (namespace) {
  var M = namespace;

  var SURFACES = [
    { surface: "identity", total: 214, bytes_total: 6.2e6, rate: 12 },
    { surface: "mail", total: 48210, bytes_total: 3.1e10, rate: 96 },
    { surface: "calendar", total: 9120, bytes_total: 4.4e8, rate: 24 },
    { surface: "contacts", total: 3380, bytes_total: 1.1e7, rate: 18 },
    { surface: "files", total: 25480, bytes_total: 6.8e10, rate: 34 },
    { surface: "knowledge", total: 640, bytes_total: 8.9e8, rate: 6 },
    { surface: "bots", total: 12, bytes_total: 2.4e6, rate: 1 },
    { surface: "settings", total: 9, bytes_total: 9e4, rate: 1 }
  ];

  var seed = 424242;
  function random() {
    seed = (seed * 1103515245 + 12345) % 2147483648;
    return seed / 2147483648;
  }

  function clone(value) {
    return JSON.parse(JSON.stringify(value));
  }

  var fixture = {
    id: "job-preview",
    state: "seeding",
    operator: "operator@example.com",
    source_kind: "m365",
    target_org: "example-org",
    started_at: "2026-12-08T11:40:00Z",
    heartbeat_at: "2026-12-08T12:04:00Z",
    finished_at: null,
    surfaces: [],
    throttle: {
      items_per_second: 40,
      mb_per_second: 8,
      min_items: 5,
      max_items: 200,
      applied_at: "2026-12-08T11:58:00Z"
    },
    priority: ["identity", "mail", "files", "calendar", "contacts", "knowledge", "bots", "settings"],
    errors: [
      { surface: "mail", code: "item_too_large", provider: "m365", item: "msg-88213",
        message: "Item exceeded the 150 MB per-item limit.", retries: 0,
        first_seen: "2026-12-08T11:52:00Z", last_seen: "2026-12-08T11:52:00Z",
        action: "skip_or_split" },
      { surface: "mail", code: "item_too_large", provider: "m365", item: "msg-91044",
        message: "Item exceeded the 150 MB per-item limit.", retries: 0,
        first_seen: "2026-12-08T11:56:00Z", last_seen: "2026-12-08T11:56:00Z",
        action: "skip_or_split" },
      { surface: "files", code: "permission_unmapped", provider: "m365",
        item: "drive-04/legal/contract-2019.docx", retries: 2,
        message: "Source principal has no target role mapping.",
        first_seen: "2026-12-08T11:57:00Z", last_seen: "2026-12-08T12:01:00Z",
        action: "map_principal" },
      { surface: "files", code: "rate_limited", provider: "m365", item: "drive-07/bulk",
        message: "Source answered 429; the worker backed off.", retries: 3,
        first_seen: "2026-12-08T11:59:00Z", last_seen: "2026-12-08T12:02:00Z",
        action: "none" }
    ],
    dead_letters: [
      { item_id: "msg-88213", surface: "mail", code: "item_too_large", retries: 3,
        at: "2026-12-08T11:59:00Z", reason: "" },
      { item_id: "drive-04/legal/contract-2019.docx", surface: "files",
        code: "permission_unmapped", retries: 3, at: "2026-12-08T12:02:00Z", reason: "" }
    ],
    timeline: [
      { kind: "start", at: "2026-12-08T11:40:00Z", note: "" },
      { kind: "throttle", at: "2026-12-08T11:58:00Z", note: "items/s 25 → 40" },
      { kind: "pause", at: "2026-12-08T12:00:00Z", note: "Source quota" },
      { kind: "resume", at: "2026-12-08T12:01:00Z", note: "" }
    ],
    log: [
      { at: "2026-12-08T11:40:02Z", level: "info", surface: "", text: "Run started by the operator." },
      { at: "2026-12-08T11:52:11Z", level: "error", surface: "mail",
        text: "item_too_large on msg-88213: 168 MB exceeds the 150 MB limit." },
      { at: "2026-12-08T11:59:40Z", level: "warn", surface: "files",
        text: "Adapter note kept for review: user42@example.com used ghp_abcdefghijklmnop0123." },
      { at: "2026-12-08T12:01:05Z", level: "info", surface: "mail", text: "Resumed from checkpoint page 41." }
    ],
    notifications: [
      { recipient: "ops@example.com", status: "queued", sent_at: null },
      { recipient: "it-lead@example.com", status: "queued", sent_at: null }
    ],
    report: {
      execution_hash: "preview-execution-hash-not-real",
      delta_hash: "preview-delta-hash-not-real",
      signed_at: "2026-12-08T12:03:00Z",
      generated_at: "2026-12-08T12:03:00Z"
    }
  };

  /* Build the per-surface counters once: identity and settings are already
   * finished at preview time, mail and files are in flight. */
  var progress = {};
  SURFACES.forEach(function (entry) {
    var done = Math.round(entry.total * (0.42 + random() * 0.52));
    if (entry.surface === "identity" || entry.surface === "settings") done = entry.total;
    progress[entry.surface] = {
      done: done,
      skipped: entry.surface === "mail" ? 6 : 0,
      failed: entry.surface === "mail" ? 2 : entry.surface === "files" ? 1 : 0,
      bytes_done: Math.round(entry.bytes_total * (done / entry.total))
    };
  });

  function surfaceRows() {
    return SURFACES.map(function (entry) {
      var row = progress[entry.surface];
      var finished = row.done >= entry.total;
      return {
        surface: entry.surface,
        total: entry.total,
        done: row.done,
        skipped: row.skipped,
        failed: row.failed,
        bytes_total: entry.bytes_total,
        bytes_done: row.bytes_done,
        rate: finished || fixture.state === "paused" ? 0 : entry.rate,
        state: finished ? "done" : fixture.state === "paused" ? "paused" : "running"
      };
    });
  }

  function logLine(level, surface, text) {
    fixture.log.push({ at: stamp(), level: level, surface: surface, text: text });
    if (fixture.log.length > 200) fixture.log = fixture.log.slice(fixture.log.length - 200);
  }

  function snapshot() {
    return clone({
      id: fixture.id,
      state: fixture.state,
      operator: fixture.operator,
      source_kind: fixture.source_kind,
      target_org: fixture.target_org,
      started_at: fixture.started_at,
      heartbeat_at: fixture.heartbeat_at,
      finished_at: fixture.finished_at,
      surfaces: surfaceRows(),
      throttle: fixture.throttle,
      priority: fixture.priority,
      errors: fixture.errors,
      dead_letters: fixture.dead_letters,
      timeline: fixture.timeline,
      log: fixture.log,
      notifications: fixture.notifications,
      report: fixture.report
    });
  }

  function stamp() {
    return "2026-12-08T12:" + String(4 + Math.round(random() * 50)).padStart(2, "0") + ":00Z";
  }

  function note(kind, text) {
    fixture.timeline.push({ kind: kind, at: stamp(), note: text || "" });
  }

  /* Advance one tick of simulated work. Called by the stream module's preview
   * timer only, so nothing runs while the console is closed. */
  function tick() {
    if (fixture.state !== "seeding" && fixture.state !== "delta") return snapshot();
    SURFACES.forEach(function (entry) {
      var row = progress[entry.surface];
      if (row.done >= entry.total) return;
      var increment = Math.max(1, Math.round(entry.rate * 0.4));
      row.done = Math.min(entry.total, row.done + increment);
      row.bytes_done = Math.round(entry.bytes_total * (row.done / entry.total));
    });
    var moving = surfaceRows().filter(function (row) { return row.state === "running"; })[0];
    if (moving) {
      logLine("info", moving.surface, "Page committed: " + M.fmtInt(moving.done) + "/" + M.fmtInt(moving.total) + ".");
    }
    if (surfaceRows().every(function (row) { return row.state === "done"; })) {
      fixture.state = "done";
      fixture.finished_at = stamp();
      note("verify", "");
    }
    return snapshot();
  }

  var pauseRevision = 0;
  var pausePlan = "";
  var pauseAt = null;

  function planRevision() {
    return JSON.stringify([M.state.inventory.snapshotId, M.state.mapping.version, M.state.mapping.dirty]);
  }

  function resumePreview() {
    var changed = pauseRevision > 0 && pausePlan !== planRevision();
    return {
      job_id: fixture.id,
      revision: String(pauseRevision),
      plan_revision: pausePlan,
      plan_changed: changed,
      can_continue: fixture.state === "paused" && !changed && !M.state.mapping.dirty,
      newly_discovered: changed ? null : 0,
      surfaces: surfaceRows().map(function (row) {
        var unresolved = Math.min(row.failed, row.total - row.done);
        var skipped = Math.min(row.skipped, row.total - row.done - unresolved);
        return { surface: row.surface, checkpoint_at: pauseAt, confirmed: row.done,
          unresolved: unresolved, skipped: skipped, untouched: row.total - row.done - unresolved - skipped,
          unknown: 0 };
      })
    };
  }

  function action(code, body) {
    if (code === "resume") {
      var review = resumePreview();
      if (!review.can_continue || !body || body.checkpoint_revision !== review.revision ||
          body.plan_revision !== review.plan_revision) {
        return Promise.reject(new Error("stale resume review"));
      }
    }
    logLine("info", "", "Control " + code + " accepted by the preview engine.");
    if (code === "start") {
      fixture.state = "seeding";
      note("start", "");
    } else if (code === "pause") {
      fixture.state = "paused";
      note("pause", (body && body.reason) || "");
      pauseRevision += 1;
      pauseAt = fixture.timeline[fixture.timeline.length - 1].at;
      pausePlan = planRevision();
    } else if (code === "resume") {
      fixture.state = "seeding";
      note("resume", "");
    } else if (code === "cancel") {
      fixture.state = "cancelled";
      note("cancel", (body && body.reason) || "");
    } else if (code === "throttle") {
      var before = fixture.throttle.items_per_second;
      if (body && body.items_per_second) fixture.throttle.items_per_second = body.items_per_second;
      if (body && body.mb_per_second) fixture.throttle.mb_per_second = body.mb_per_second;
      fixture.throttle.applied_at = stamp();
      note("throttle", "items/s " + before + " → " + fixture.throttle.items_per_second);
      logLine("info", "", "Rate limit changed to " + fixture.throttle.items_per_second + " items/s (was " + before + ").");
    } else if (code === "priority") {
      fixture.priority = (body && body.order) || fixture.priority;
      note("priority", fixture.priority.slice(0, 2).join(", "));
    } else if (code === "retry") {
      fixture.errors = fixture.errors.filter(function (error) {
        return error.code === "item_too_large";
      });
      note("retry", (body && body.surfaces ? body.surfaces.join(", ") : ""));
    } else if (code === "skip") {
      var ids = (body && body.item_ids) || [];
      fixture.dead_letters = fixture.dead_letters.map(function (letter) {
        if (ids.indexOf(letter.item_id) === -1) return letter;
        return Object.assign({}, letter, { reason: (body && body.reason) || "" });
      });
      note("skip", String(ids.length));
    }
    return Promise.resolve({ job: snapshot(), ok: true });
  }

  window.GBMigrationExecPreview = {
    snapshot: snapshot,
    resumePreview: resumePreview,
    tick: tick,
    start: function (body) { return action("start", body); },
    pause: function (body) { return action("pause", body); },
    resume: function (body) { return action("resume", body); },
    cancel: function (body) { return action("cancel", body); },
    throttle: function (body) { return action("throttle", body); },
    priority: function (body) { return action("priority", body); },
    retry: function (body) { return action("retry", body); },
    skip: function (body) { return action("skip", body); },
    report: function (kind) {
      var rows = surfaceRows();
      return Promise.resolve({
        kind: kind,
        job_id: fixture.id,
        operator: fixture.operator,
        generated_at: fixture.report.generated_at,
        started_at: fixture.started_at,
        finished_at: fixture.finished_at,
        hash: fixture.report.execution_hash,
        signed_at: fixture.report.signed_at,
        surfaces: rows,
        skips: 6,
        errors: fixture.errors.length,
        retries: fixture.errors.reduce(function (sum, error) { return sum + (error.retries || 0); }, 0),
        deltas: kind === "delta"
          ? [{ pass: 1, at: "2026-12-08T12:00:00Z", created: 214, updated: 18, deleted: 3 }]
          : [],
        notifications: fixture.notifications
      });
    }
  };

  M.execPreview = window.GBMigrationExecPreview;
})(window.GBMigration = window.GBMigration || {});
