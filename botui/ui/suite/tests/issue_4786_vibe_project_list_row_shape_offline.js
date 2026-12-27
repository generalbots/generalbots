#!/usr/bin/env node
"use strict";
/* #4786 — malformed project rows must enter the recoverable list error state. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const repo = path.resolve(__dirname, "../../../..");
const source = fs.readFileSync(path.join(repo,
  "botui/ui/suite/vibe/agents/01_api_helpers.js"), "utf8");
const start = source.indexOf("function vibeProjectsResult(data) {");
const end = source.indexOf("\n}\n", start) + 2;
assert.ok(start >= 0 && end > start, "project-list normalizer is present");
const context = {};
vm.runInNewContext(source.slice(start, end) +
  "\nthis.vibeProjectsResult = vibeProjectsResult;", context);
const normalize = context.vibeProjectsResult;

assert.strictEqual(normalize({ success: true, projects: [null] }).state, "error",
  "null rows do not reach the project renderer");
assert.strictEqual(normalize({ success: true, projects: [{ name: "Missing ID" }] }).state, "error",
  "rows without a stable identifier are malformed");
assert.strictEqual(normalize({ success: true, projects: [{ id: "  " }] }).state, "error",
  "blank identifiers are malformed");
assert.strictEqual(normalize({ success: true, projects: [{ id: "valid", name: "Project" }] }).state, "ok",
  "valid project rows remain available");
assert.strictEqual(normalize({ success: true, projects: [] }).state, "empty",
  "a confirmed empty list still offers the first-project state");
console.log("issue 4786 Vibe project-list row validation: PASS");
