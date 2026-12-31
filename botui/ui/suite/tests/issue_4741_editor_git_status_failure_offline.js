#!/usr/bin/env node
"use strict";
/* #4741 — failed Git status refreshes must not leave stale commit state active. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../..");
const source = fs.readFileSync(
  path.join(root, "botui/ui/suite/editor/modules/07b_editor_workspace_tools.js"),
  "utf8"
);
const start = source.indexOf("async function loadGit() {");
const end = source.indexOf("\n    function wireGitCommit()", start);
assert.ok(start >= 0 && end > start, "Git status loader is present");
const loadGit = source.slice(start, end);

assert.match(loadGit, /function clearGitState\(\)/,
  "all Git status failures share one reset path");
assert.match(loadGit, /state\.gitFiles = \[\];[\s\S]*state\.gitSelected = "";/,
  "failed status clears stale files and selection");
assert.match(loadGit, /if \(branchEl\) branchEl\.textContent = "";/,
  "failed status clears the stale branch label");
assert.match(loadGit, /if \(commitButton\) commitButton\.disabled = true;/,
  "failed status disables commit");
assert.match(loadGit, /state\.gitDiffSeq \+= 1;/,
  "pending diff responses cannot restore stale content");
assert.equal((loadGit.match(/clearGitState\(\);/g) || []).length, 4,
  "HTTP, missing repository, unsuccessful payload and thrown failures reset state");
console.log("issue 4741 Editor Git status failure state: PASS");
