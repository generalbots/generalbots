#!/usr/bin/env node
"use strict";
/* #4841 — report schedule preview honors the selected local wall-clock time. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const window = {
  SheetReportingCore: {
    t: (_key, fallback) => fallback,
    parseRange: (value) => value === "A1:B3" ? { start: 1, end: 3 } : null,
    mutate() {}
  }
};
vm.runInNewContext(fs.readFileSync(path.join(__dirname,
  "../sheet/js/modules-sheet-advanced/57_reporting_schedule.js"), "utf8"), { window, Date, Math });

const schedule = window.SheetReportingSchedule;
const early = schedule.nextRun({ frequency: "daily", timeOfDay: "09:00" }, new Date(2026, 5, 27, 8, 30));
assert.strictEqual(early.getHours(), 9);
assert.strictEqual(early.getDate(), 27);
const after = schedule.nextRun({ frequency: "daily", timeOfDay: "09:00" }, new Date(2026, 5, 27, 9, 1));
assert.strictEqual(after.getHours(), 9);
assert.strictEqual(after.getDate(), 28);
assert.strictEqual(schedule.nextRun({ frequency: "daily", timeOfDay: "25:00" }, new Date(2026, 5, 27)), null);
assert.strictEqual(schedule.validatePolicy({
  name: "Daily report", sourceRange: "A1:B3", format: "PDF", frequency: "daily",
  timeOfDay: "25:00", recipientList: "team@example.com"
}).ok, false);

const rules = require(path.join(__dirname, "../sheet/js/sheet-report-rules.js"));
const named = rules.previewOccurrence({
  frequency: "daily", timeOfDay: "09:00", timezone: "America/Sao_Paulo"
}, Date.UTC(2026, 5, 27, 8, 30));
assert.strictEqual(named.ok, true);
assert.strictEqual(named.next_ms, 1782561600000);
assert.strictEqual(named.next_local, "2026-06-27T09:00:00");
const gapSkip = rules.previewOccurrence({
  frequency: "daily", timeOfDay: "02:30", timezone: "America/New_York", skippedPolicy: "skip"
}, Date.UTC(2026, 2, 8, 6, 0));
assert.strictEqual(gapSkip.next_local, "2026-03-09T02:30:00");
const gapNext = rules.previewOccurrence({
  frequency: "daily", timeOfDay: "02:30", timezone: "America/New_York", skippedPolicy: "next"
}, Date.UTC(2026, 2, 8, 6, 0));
assert.strictEqual(gapNext.skipped, true);
assert.strictEqual(gapNext.next_local, "2026-03-08T03:00:00");
const repeatedFirst = rules.previewOccurrence({
  frequency: "daily", timeOfDay: "01:30", timezone: "America/New_York", repeatedPolicy: "first"
}, Date.UTC(2026, 10, 1, 4, 0));
const repeatedSecond = rules.previewOccurrence({
  frequency: "daily", timeOfDay: "01:30", timezone: "America/New_York", repeatedPolicy: "second"
}, Date.UTC(2026, 10, 1, 4, 0));
assert.strictEqual(repeatedFirst.repeated, true);
assert.strictEqual(repeatedFirst.next_ms, 1793511000000);
assert.strictEqual(repeatedSecond.next_ms, 1793514600000);
assert.strictEqual(rules.previewOccurrence({
  frequency: "daily", timeOfDay: "09:00", timezone: "Mars/Base"
}, Date.now()).error, "invalid-timezone");

const clientApi = require(path.join(__dirname, "../sheet/js/sheet-report-client.js"));
const fallbackClient = clientApi.createClient({ disabled: true });
const fallback = fallbackClient.preview({ frequency: "daily", timeOfDay: "09:00", timezone: "UTC" },
  Date.UTC(2026, 5, 27), 1);
assert.strictEqual(fallback.done, true);
assert.strictEqual(fallback.source, "fallback");
assert.strictEqual(fallback.executed, false);
assert.strictEqual(fallback.outcome.ok, true);

// Late responses from an older revision are discarded instead of overwriting
// a newer preview (worker/client late-response safety).
let listeners = {};
const fakeWorker = {
  addEventListener(type, fn) { listeners[type] = fn; },
  postMessage() {}
};
const workerClient = clientApi.createClient({ worker: fakeWorker, revision: 1 });
const done = [];
const pending = workerClient.preview({ frequency: "daily", timeOfDay: "09:00", timezone: "UTC" },
  Date.UTC(2026, 5, 27), 1, function (record) { done.push(record); });
workerClient.reset(2);
assert.strictEqual(pending.stale, true);
const late = workerClient.receive({
  type: "gb-sheet-report-response", requestId: "ssr-1", revision: 1,
  mode: "wasm", executed: false,
  outcome: { ok: true, next_ms: 1, next_local: "stale", timezone: "UTC",
    skipped: false, repeated: false, skipped_policy: "skip", repeated_policy: "first" }
});
assert.strictEqual(late, null);
assert.strictEqual(done.length, 0);
console.log("issue 4841 local report time preview: PASS");
