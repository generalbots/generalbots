#!/usr/bin/env node
"use strict";
/* #4779 — a denied AutoTask list is an error, not an empty list. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/tasks/tasks-autotask-api.js", "utf8");
const start = source.indexOf("(function () {");
const end = source.indexOf("  function editItemSource(", start);
assert.ok(start >= 0 && end > start, "AutoTask list path remains isolated");

const list = { isConnected: true, innerHTML: "" };
let response;
const context = {
  window: {},
  document: { getElementById(id) { return id === "autotask-items-list" ? list : null; } },
  fetch() { return Promise.resolve(response); },
  encodeURIComponent,
  setTimeout,
  clearTimeout,
  Date,
  gbFormatDateTime() { return ""; }
};
vm.runInNewContext(source.slice(start, end) + "\nwindow.testLoadItems = loadItems;\n})();", context);

(async () => {
  response = { ok: false, status: 403, json: async () => [] };
  await context.window.testLoadItems();
  assert.match(list.innerHTML, /Could not load AutoTask items\./, "HTTP failure renders the unavailable state");
  assert.doesNotMatch(list.innerHTML, /No AutoTask items yet/, "HTTP failure is not reported as empty");

  response = { ok: true, status: 200, json: async () => [] };
  await context.window.testLoadItems();
  assert.match(list.innerHTML, /No AutoTask items yet/, "successful empty result keeps the empty state");
  console.log("issue 4779 Tasks AutoTask HTTP error: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
