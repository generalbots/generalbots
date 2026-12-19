"use strict";

/*
 * #4268 offline browser-scheduler regression. Runs the shipped
 * project-schedule.js against the Microsoft Project reference plan fixture:
 * Friday A ends mid-shift at 14:00, the zero-duration Approval Gate inherits
 * that instant, Monday is a holiday and B starts Tuesday 08:00-12:00.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const scheduleApi = require(path.join(__dirname, "..", "project", "project-schedule.js"));

const fixturePath = path.join(
  __dirname,
  "..",
  "..",
  "..",
  "..",
  "scripts",
  "botcheck",
  "tests",
  "fixtures",
  "issue_4268",
  "ms_project_reference_expected.json"
);
const fixture = JSON.parse(fs.readFileSync(fixturePath, "utf8"));
const result = scheduleApi.schedule(fixture.tasks, {
  working_days: fixture.calendar.working_days,
  holidays: fixture.calendar.holidays,
  hours_per_day: fixture.calendar.hours_per_day,
  project_start: fixture.project_start,
});

for (const task of fixture.tasks) {
  const expected = fixture.expected.by_name[task.name];
  const actual = result.tasks[task.id];
  assert(actual, "missing scheduled task " + task.name);
  assert.strictEqual(actual.earlyStartDate, expected.early_start, task.name + " early start date");
  assert.strictEqual(actual.earlyFinishDate, expected.early_finish, task.name + " early finish date");
  assert.strictEqual(actual.earlyStartDateTime, expected.start_datetime, task.name + " exact start");
  assert.strictEqual(actual.earlyFinishDateTime, expected.finish_datetime, task.name + " exact finish");
  assert.strictEqual(actual.durationDays, expected.duration_days, task.name + " duration days");
  assert.strictEqual(actual.isCritical, expected.is_critical, task.name + " critical indicator");
}

const gate = result.tasks[fixture.tasks.find((task) => task.name === "Approval Gate").id];
assert.strictEqual(gate.durationDays, 0, "zero-duration gate adds no working day");
assert.strictEqual(gate.earlyStartMinute, 14 * 60, "gate inherits predecessor finish minute");
assert.strictEqual(gate.earlyFinishMinute, 14 * 60, "gate finish equals gate start");
assert.strictEqual(gate.totalFloatDays, 0, "gate stays on the critical path");
const successor = result.tasks[fixture.tasks.find((task) => task.name === "B").id];
assert.strictEqual(successor.earlyStartMinute, 8 * 60, "successor snaps to first working minute");
assert.strictEqual(successor.earlyFinishMinute, 12 * 60, "successor keeps exact working minutes");
assert.strictEqual(result.workingDays, 2, "Friday and Tuesday are the only two working days");
assert.strictEqual(scheduleApi.dateFromDay(result.projectEnd), fixture.expected.project_finish);

const criticalNames = result.order
  .filter((id) => result.tasks[id].isCritical)
  .map((id) => fixture.tasks.find((task) => task.id === id).name);
assert.deepStrictEqual(criticalNames, fixture.expected.critical_path_names, "critical path names");

console.log("issue_4268 zero-duration milestone offline checks passed");
