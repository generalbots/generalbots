"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/timeclock/timeclock.js", "utf8");
const start = source.indexOf("    function employeeEntries(data) {");
const end = source.indexOf("\n    async function fillEmployeeSelect", start);
assert.ok(start >= 0 && end > start, "employee response normalization remains isolated");

const context = {};
vm.runInNewContext(source.slice(start, end) + "\nthis.employeeEntries = employeeEntries;", context);
const valid = [{ id: "employee-1" }];
const plain = (value) => JSON.parse(JSON.stringify(value));
assert.deepEqual(plain(context.employeeEntries(valid)), valid);
assert.deepEqual(plain(context.employeeEntries({ items: valid })), valid);
assert.deepEqual(plain(context.employeeEntries({ items: {}, employees: valid })), valid);
assert.deepEqual(plain(context.employeeEntries({ items: null, employees: "invalid" })), []);

console.log("issue 4782 Timeclock employee response shape: PASS");
