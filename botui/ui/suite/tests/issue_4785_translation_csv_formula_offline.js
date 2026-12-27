"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(
  path.join(__dirname, "../translation/modules/06_run.js"),
  "utf8"
);
const start = source.indexOf("  function csvCell(value) {");
const end = source.indexOf("\n\n  function visibleTargets()", start);
assert.ok(start >= 0 && end > start, "CSV cell formatter remains available");

const context = {};
vm.runInNewContext(source.slice(start, end) + "\nthis.csvCell = csvCell;", context);
assert.equal(context.csvCell("=1+1"), '"\'=1+1"');
assert.equal(context.csvCell("  @SUM(A1:A2)"), '"\'  @SUM(A1:A2)"');
assert.equal(context.csvCell("plain \"quoted\" text"), '"plain ""quoted"" text"');
assert.equal(context.csvCell("42"), '"42"');

console.log("issue 4785 Translation CSV formula protection: PASS");
