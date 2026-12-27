#!/usr/bin/env node
"use strict";
/* #4741 — a repeated selection must supersede intervening pending file reads. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const source = read("botui/ui/suite/editor/modules/04_editor_changes.js");
const start = source.indexOf("function openVibe(path, line)");
const end = source.indexOf("\n        function closeBuffer", start);
assert.ok(start >= 0 && end > start, "Vibe file-open handler is present");
const open = source.slice(start, end);
assert.match(open, /pendingOpens\[key\]\.navigation = \+\+openNavigation/,
  "joining an existing pending read marks the repeated click as newest");
assert.match(open, /var entry = \{ line: line, navigation: \+\+openNavigation \}/,
  "each new read records its navigation generation");
assert.strictEqual((open.match(/entry\.navigation !== openNavigation/g) || []).length, 2,
  "both response and JSON-body continuations reject stale reads");
assert.match(read("botbook/src/12-ecosystem-reference/dev-tools/editor.md"),
  /most recent file selection wins while a file read is pending/);
console.log("issue 4741 Editor pending-open ordering: PASS");
