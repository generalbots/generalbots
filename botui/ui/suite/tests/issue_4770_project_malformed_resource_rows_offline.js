#!/usr/bin/env node
"use strict";
/* #4770 — optional malformed resource rows must not abort project loading. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const source = fs.readFileSync(path.join(__dirname, "../project/project-state_a.js"), "utf8");
const start = source.indexOf("resources.forEach((r) => {");
assert.ok(start >= 0, "resource indexing block exists");
const end = source.indexOf("tasks.forEach", start);
assert.ok(end > start, "resource indexing block ends before task indexing");
const block = source.slice(start, end);
assert.match(block, /!r\s*\|\|\s*typeof r !== 'object'/,
  "null and non-object rows are skipped");
assert.match(block, /r\.id == null \|\| r\.id === ''/,
  "rows without a usable id are skipped");
assert.match(block, /resourceById\[r\.id\]\s*=\s*r\.name \|\| r\.email \|\| r\.id/,
  "valid rows retain name/email/id fallback behavior");
console.log("issue 4770 Project malformed resource rows: PASS");
