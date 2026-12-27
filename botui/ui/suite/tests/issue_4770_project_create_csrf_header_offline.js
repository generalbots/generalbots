#!/usr/bin/env node
"use strict";
/* #4770 — project creation forwards the browser CSRF cookie to its mutation. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/project/project-import.js"), "utf8");
assert.match(source, /fetch\('\/api\/projects',\s*\{[\s\S]*?headers:\s*projectCsrfHeaders\(\{ 'Content-Type': 'application\/json' \}\)/);

const start = source.indexOf("function projectCsrfHeaders(");
const end = source.indexOf("\nfunction projectAlert", start);
assert.ok(start >= 0 && end > start, "CSRF helper remains isolated");
const context = { document: { cookie: "theme=dark; csrf_token=csrf%2Ftoken%20value" } };
vm.runInNewContext(source.slice(start, end) + "\nthis.projectCsrfHeaders = projectCsrfHeaders;", context);
assert.deepStrictEqual(
  { ...context.projectCsrfHeaders({ "Content-Type": "application/json" }) },
  { "Content-Type": "application/json", "X-CSRF-Token": "csrf/token value" }
);

context.document.cookie = "theme=dark";
assert.deepStrictEqual(
  { ...context.projectCsrfHeaders({ "Content-Type": "application/json" }) },
  { "Content-Type": "application/json" }
);

process.stdout.write("Project create CSRF checks passed\n");
