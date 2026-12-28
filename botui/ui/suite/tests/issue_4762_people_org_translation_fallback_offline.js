#!/usr/bin/env node
"use strict";
/* #4762 — organization messages interpolate parameters when catalogs are unavailable. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/people/modules/people-org.js", "utf8");
const start = source.indexOf("    function t(key, fallback, params) {");
const end = source.indexOf("\n\n    function orgState()", start);
assert.ok(start >= 0 && end > start, "People organization translation helper remains isolated");

const context = { window: {}, String, Object, RegExp };
vm.runInNewContext(source.slice(start, end) + "\nthis.peopleOrgT = t;", context);

assert.equal(
  context.peopleOrgT("people-org-reports-to-label", "Reports to {name}", { name: "Ada" }),
  "Reports to Ada",
  "fallback interpolation handles braced parameters",
);
assert.equal(
  context.peopleOrgT("people-org-error", "Could not update {$reason}", { reason: "HTTP 403" }),
  "Could not update HTTP 403",
  "fallback interpolation handles Fluent-style dollar parameters",
);
console.log("issue 4762 People organization translation fallback: PASS");
