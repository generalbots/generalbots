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
console.log("issue 4841 local report time preview: PASS");
