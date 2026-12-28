#!/usr/bin/env node
"use strict";
/* #4741 — the latest selected changed file owns the rendered git diff. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../..");
const workspace = fs.readFileSync(path.join(root, "botui/ui/suite/editor/modules/07_editor_workspace.js"), "utf8");
const tools = fs.readFileSync(path.join(root, "botui/ui/suite/editor/modules/07b_editor_workspace_tools.js"), "utf8");

assert.match(workspace, /gitSelected:\s*"",\s*gitDiffSeq:\s*0/,
  "editor workspace tracks git diff generations");
assert.match(tools, /var diffSeq = \+\+state\.gitDiffSeq;/,
  "each diff selection records a generation");
assert.equal((tools.match(/diffSeq !== state\.gitDiffSeq/g) || []).length, 3,
  "response, JSON-body, and error continuations reject stale diffs");
assert.match(tools, /state\.gitSelected = file;/,
  "the selected file remains visible while its diff loads");
console.log("issue 4741 Editor git diff ordering: PASS");
