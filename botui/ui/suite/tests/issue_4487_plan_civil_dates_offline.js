#!/usr/bin/env node
"use strict";

/*
 * #4487 — Plan civil-date invariance offline regression.
 *
 * Executes the shipped Plan state helpers under UTC, negative (New York,
 * Los Angeles, DST boundaries), positive (Tokyo) and extreme-positive
 * (Kiritimati) process timezones. Task dates must round-trip as the same
 * calendar day, metadata edits must preserve untouched epochs, and Gantt
 * labels/weekday calculations must use UTC civil days.
 *
 * Run: node botui/ui/suite/tests/issue_4487_plan_civil_dates_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { spawnSync } = require("child_process");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function loadPlanHelpers() {
  const source = read("botui/ui/suite/plan/modules/01_state_helpers.js");
  const window = {};
  const document = {
    currentScript: null,
    readyState: "complete",
    querySelectorAll() { return []; },
    querySelector() { return null; },
  };
  const context = vm.createContext({
    window,
    document,
    localStorage: { getItem() { return null; } },
    sessionStorage: { getItem() { return null; } },
    console,
    Date,
    Math,
    JSON,
    Number,
    String,
    Array,
    Object,
    RegExp,
    Intl,
    isNaN,
    parseInt,
    parseFloat,
    setTimeout,
    clearTimeout,
  });
  vm.runInContext(source, context);
  const app = window.__gbPlan;
  assert.ok(app && app.parseDateInput && app.dateInputValue, "Plan helper module must export date helpers");
  return app;
}

function probe() {
  const app = loadPlanHelpers();
  const ts = app.parseDateInput("2027-02-20", null);
  assert.strictEqual(new Date(ts).toISOString(), "2027-02-20T12:00:00.000Z", "input anchors at 12:00 UTC");
  assert.strictEqual(app.dateInputValue(ts), "2027-02-20");
  assert.strictEqual(app.civilDate(new Date(ts).getTime()), ts);
  assert.strictEqual(app.startOfDay(ts), ts);
  assert.strictEqual(app.addDays(ts, 7), app.parseDateInput("2027-02-27", null));
  assert.strictEqual(app.daysBetween(ts, app.addDays(ts, 7)), 7);

  // DST changes 23/25-hour local days; UTC civil arithmetic stays exact.
  const beforeDst = app.parseDateInput("2027-03-13", null);
  assert.strictEqual(app.dateInputValue(app.addDays(beforeDst, 1)), "2027-03-14");
  assert.strictEqual(app.dateInputValue(app.addDays(beforeDst, 2)), "2027-03-15");
  assert.strictEqual(app.daysBetween(beforeDst, app.addDays(beforeDst, 2)), 2);

  // Untouched dates preserve the stored epoch byte-for-byte.
  assert.strictEqual(app.parseDateInput("2027-02-20", ts), ts);
  const legacyNyNoon = 1803142800000; // 2027-02-20T17:00Z (old New York noon)
  assert.strictEqual(app.dateInputValue(legacyNyNoon), "2027-02-20");
  assert.strictEqual(app.parseDateInput("2027-02-20", legacyNyNoon), legacyNyNoon);
  assert.strictEqual(app.dateInputValue(1803092400000), "2027-02-20", "old Tokyo noon remains Feb 20");
  assert.strictEqual(app.dateInputValue(1803153600000), "2027-02-20", "old Los Angeles noon remains Feb 20");

  // Explicit date changes create canonical UTC-noon timestamps.
  const changed = app.parseDateInput("2027-02-28", ts);
  assert.strictEqual(new Date(changed).toISOString(), "2027-02-28T12:00:00.000Z");

  // Today is the local civil day encoded at 12:00 UTC.
  const now = new Date();
  const localToday = now.getFullYear() + "-" + String(now.getMonth() + 1).padStart(2, "0") + "-" + String(now.getDate()).padStart(2, "0");
  const today = app.today();
  assert.strictEqual(new Date(today).toISOString().endsWith("T12:00:00.000Z"), true);
  assert.strictEqual(app.dateInputValue(today), localToday);

  // Gantt date formatting reads UTC civil parts and asks Intl for UTC.
  return { ok: true, today, ts, target: app.dateInputValue(changed), label: app.dateInputValue(legacyNyNoon) };
}

if (process.env.GB_PLAN_4487_PROBE === "1") {
  const result = probe();
  process.stdout.write(JSON.stringify(result));
  process.exit(0);
}

const helperSource = read("botui/ui/suite/plan/modules/01_state_helpers.js");
const editorSource = read("botui/ui/suite/plan/modules/03_editor_actions.js");
const selectionSource = read("botui/ui/suite/plan/modules/05_selection_move.js");
const renderSource = read("botui/ui/suite/plan/modules/02_render.js");
const draftSource = read("botui/ui/suite/plan/modules/05a_new_task_draft.js");
const importSource = read("botui/ui/suite/plan/modules/03b_import.js");

assert.match(helperSource, /Date\.UTC\(parts\.year, parts\.month, parts\.day, 12, 0, 0, 0\)/);
assert.match(helperSource, /function civilDate\(timestamp\)/);
assert.match(helperSource, /function dateInputValue\(timestamp\)/);
assert.match(helperSource, /function parseDateInput\(value, current\)/);
assert.match(helperSource, /timeZone: "UTC"/);
assert.match(renderSource, /timeZone: "UTC"/);
assert.match(renderSource, /getUTCDay\(\)/);
assert.match(renderSource, /getUTCDate\(\)/);
assert.ok(!/new Date\(Number\(parts\[0\]\), Number\(parts\[1\]\) - 1, Number\(parts\[2\]\), 12/.test(editorSource + selectionSource + draftSource),
  "Plan inputs no longer anchor civil days at local noon");
assert.match(editorSource, /app\.parseDateInput/);
assert.match(selectionSource, /app\.parseDateInput/);
assert.match(selectionSource, /app\.dateInputValue/);
assert.match(draftSource, /app\.parseDateInput/);
assert.match(importSource, /civilDate\(task\.start\)/);

const timezones = [
  "UTC",
  "America/New_York",
  "America/Los_Angeles",
  "Europe/London",
  "Asia/Tokyo",
  "Pacific/Kiritimati",
];

const results = [];
for (const tz of timezones) {
  const run = spawnSync(process.execPath, [__filename], {
    env: Object.assign({}, process.env, { TZ: tz, GB_PLAN_4487_PROBE: "1" }),
    encoding: "utf8",
  });
  assert.strictEqual(run.status, 0, `${tz} probe failed: ${run.stderr || run.stdout}`);
  const parsed = JSON.parse(run.stdout);
  assert.strictEqual(parsed.target, "2027-02-28", `${tz} changed date`);
  assert.strictEqual(parsed.label, "2027-02-20", `${tz} untouched legacy date`);
  assert.strictEqual(new Date(parsed.today).toISOString().endsWith("T12:00:00.000Z"), true, `${tz} today canonical`);
  results.push({ tz, ...parsed });
}

assert.strictEqual(new Set(results.map((r) => r.ts)).size, 1, "created epoch is identical in every timezone");
assert.strictEqual(new Set(results.map((r) => r.target)).size, 1, "changed date is identical in every timezone");
console.log(`issue 4487 Plan civil-date invariance: PASS (${timezones.length} timezones)`);
