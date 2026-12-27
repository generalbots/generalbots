"use strict";

const assert = require("node:assert/strict");
const calendar = require("../project/project-schedule-calendar.js");

assert.equal(calendar.parseClock("09:30"), 570);
assert.equal(calendar.parseClock("24:00"), 1440);
for (const invalid of ["9:30 trailing", "12:60", "25:00", "24:01", "08:00Z"]) {
  assert.equal(Number.isNaN(calendar.parseClock(invalid)), true, `reject invalid time: ${invalid}`);
}

console.log("issue 4770 Project schedule clock validation: PASS");
