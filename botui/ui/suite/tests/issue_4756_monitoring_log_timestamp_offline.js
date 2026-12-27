"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/monitoring/logs.js", "utf8");
const start = source.indexOf("function formatLogTimestamp(timestamp) {");
const end = source.indexOf("\n\nfunction escapeLogHtml", start);
assert.ok(start >= 0 && end > start, "log timestamp formatter remains isolated");

const context = { Date, Number };
vm.runInNewContext(source.slice(start, end) + "\nthis.formatLogTimestamp = formatLogTimestamp;", context);
assert.equal(context.formatLogTimestamp(null), "--");
assert.equal(context.formatLogTimestamp("not-a-timestamp"), "--");
assert.equal(context.formatLogTimestamp("2026-12-27T12:00:00.123Z"), "2026-12-27 12:00:00.123");

console.log("issue 4756 Monitoring invalid log timestamp: PASS");
