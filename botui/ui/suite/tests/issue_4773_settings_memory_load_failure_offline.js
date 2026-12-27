#!/usr/bin/env node
"use strict";

/* #4773 — an unavailable memory response must not look like an empty list. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(
  path.join(__dirname, "../settings/settings-memory.js"),
  "utf8"
);
const start = source.indexOf("    function renderList() {");
const end = source.indexOf("    async function refresh() {", start);
assert.ok(start >= 0 && end > start, "renderList remains available");
assert.match(source, /if \(remote\) \{\s*loadFailed = false;/);
assert.match(source, /\} else \{\s*loadFailed = true;/);
assert.match(source, /entries = \[\];\s*loadFailed = false;/);

let loadFailed = true;
let rendered = "";
const list = {};
Object.defineProperty(list, "innerHTML", { set(value) { rendered = value; } });
const context = {
  document: {
    getElementById(id) {
      if (id === "gbMemoryList") return list;
      return null;
    }
  },
  entries: [],
  loadFailed,
  filteredEntries: () => [],
  t(key, fallback) { return fallback; },
  esc(value) { return String(value); },
  currentBotName() { return "default"; }
};
vm.runInNewContext(source.slice(start, end) + "\nthis.renderList = renderList;", context);
context.renderList();
assert.match(rendered, /not an empty list/i);
assert.doesNotMatch(rendered, /Nothing remembered yet/);

context.loadFailed = false;
context.renderList();
assert.match(rendered, /Nothing remembered yet/);
assert.doesNotMatch(rendered, /not an empty list/i);

console.log("issue 4773 Settings memory load failure state: PASS");
