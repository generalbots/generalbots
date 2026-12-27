#!/usr/bin/env node
"use strict";
/* #4781 — do not submit blank or whitespace-only ticket assignments. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/tickets/tickets.js"), "utf8");
const start = source.indexOf("window.assignTicket = function");
const end = source.indexOf("\n    window.", start + 1);
assert.ok(start >= 0 && end > start, "assignment action is present");
const action = source.slice(start, end);
assert.match(action, /String\(assignee\s*\|\|\s*""\)\.trim\(\)/,
  "assignment input is normalized before submission");
assert.match(action, /if\s*\(!normalizedAssignee\)\s*return/,
  "empty assignment does not issue an API request");
assert.match(action, /JSON\.stringify\(\{\s*assignee:\s*normalizedAssignee\s*\}\)/,
  "the trimmed value is the one sent to the API");
console.log("issue 4781 Tickets blank assignment: PASS");
