#!/usr/bin/env node
"use strict";
/* #4728 — malformed persisted tab collections cannot break the Browser panel. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/browser/browser-inline.js"), "utf8");
const start = source.indexOf("    function normalizeCollections(value) {");
const end = source.indexOf("\n\n    function collectionItems()", start);
assert.ok(start >= 0 && end > start, "tab collection normalization remains isolated");
const context = {};
vm.runInNewContext(source.slice(start, end) + "\nthis.normalizeCollections = normalizeCollections;", context);

const normalized = context.normalizeCollections([
  null,
  { title: "Missing entries" },
  { title: "No valid tabs", entries: [null, { url: 42 }, { url: "   " }] },
  { title: "Team", note: "review", entries: [{ title: "Docs", url: " /suite/docs ", note: 9 }, { url: "https://example.test" }] },
]);
assert.deepEqual(JSON.parse(JSON.stringify(normalized)), [
  { id: "", title: "Team", note: "review", entries: [
    { title: "Docs", url: "/suite/docs", note: "" },
    { title: "", url: "https://example.test", note: "" },
  ] },
]);
assert.deepEqual(JSON.parse(JSON.stringify(context.normalizeCollections(null))), []);
console.log("issue 4728 browser malformed tab collections: PASS");
