#!/usr/bin/env node
"use strict";
/* #4744 — reject malformed mixed thousands/decimal separators in key results. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(
  path.join(root, "botui/ui/suite/goals/modules/01b_key_result_scoring.js"),
  "utf8"
);
const window = { __gbGoals: {}, gbT: (_key, fallback) => fallback };
vm.runInNewContext(source, { window, Number, String, Object, RegExp });
const parse = window.__gbGoals.parseDecimalInput;

assert.strictEqual(parse("1,234.56"), 1234.56);
assert.strictEqual(parse("1.234,56"), 1234.56);
assert.strictEqual(parse("12,345,678.9"), 12345678.9);
assert.strictEqual(parse("12.345.678,9"), 12345678.9);
assert.strictEqual(parse("1,23.45"), null);
assert.strictEqual(parse("1.23,45"), null);
assert.strictEqual(parse("1234,567.89"), null);
assert.strictEqual(parse("1234.567,89"), null);

process.stdout.write("Goals decimal grouping checks passed\n");
