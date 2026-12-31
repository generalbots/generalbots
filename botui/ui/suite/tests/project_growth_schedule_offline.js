#!/usr/bin/env node
"use strict";
const assert = require("assert");
const fs = require("fs");
const vm = require("vm");
const source = fs.readFileSync(__dirname + "/../project/project-growth-schedule.js", "utf8");
const sandbox = { window: {} };
vm.runInNewContext(source, sandbox);
const calculate = sandbox.window.ProjectGrowthSchedule.calculate;
const rows = [
  { key: "a", title: "First", start: "2025-01-03", due: "2025-01-08", hours: 16, available: 8, dependencies: [] },
  { key: "b", title: "Second", start: "2025-01-03", due: "2025-01-10", hours: 8, available: 8, dependencies: ["a"] }
];
const result = calculate(rows, "2025-01-10");
assert.strictEqual(JSON.stringify(result.rows.map(row => [row.calculatedStart, row.finish])), JSON.stringify([
  ["2025-01-03", "2025-01-06"], ["2025-01-07", "2025-01-07"]
]));
assert.strictEqual(result.uncovered, 8);
assert.strictEqual(result.outside.length, 0);
assert.strictEqual(result.rows[0].outside, false);
assert.notStrictEqual(result.rows[0], rows[0]);
assert.strictEqual(rows[0].calculatedStart, undefined);
const late = calculate([{ key: "late", title: "Late", start: "2025-01-06", due: "2025-01-06", hours: 16, available: 16, dependencies: [] }], "2025-01-07");
assert.strictEqual(late.rows[0].outside, true);
assert.strictEqual(late.outside.length, 1);
assert.throws(() => calculate([{ key: "a", title: "A", start: "2025-01-06", due: "2025-01-07", hours: 1, available: 1, dependencies: ["missing"] }], "2025-01-07"), /missing_dependency/);
const cyclic = [
  { key: "a", title: "A", start: "2025-01-06", due: "2025-01-10", hours: 1, available: 1, dependencies: ["b"] },
  { key: "b", title: "B", start: "2025-01-06", due: "2025-01-10", hours: 1, available: 1, dependencies: ["a"] }
];
assert.throws(() => calculate(cyclic, "2025-01-10"), /dependency_cycle/);
assert.throws(() => calculate([], "2025-02-30"), /invalid_target_end/);
console.log("Project growth schedule regression: PASS");
assert.throws(() => calculate([{...rows[0], hours: 1e30}], "2025-01-10"), /date_out_of_range/);
assert.strictEqual(calculate([{...rows[0], hours: 48}], "2025-01-10").rows[0].finish, "2025-01-10");
