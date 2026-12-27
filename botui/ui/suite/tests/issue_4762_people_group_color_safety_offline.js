#!/usr/bin/env node
"use strict";
/* #4762 — stored team colors must not become arbitrary inline CSS/markup. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/people/modules/people-state/03_directory_boot.js", "utf8");
const start = source.indexOf("        async function loadGroups() {");
const end = source.indexOf("\n        function directoryMatches", start);
assert.ok(start >= 0 && end > start, "groups loader remains isolated");

async function renderColor(color) {
  const host = { innerHTML: "" };
  const context = {
    document: { getElementById: () => host },
    apiGetPeople: async () => [{ name: "Platform", color }],
    escapeHtml: value => String(value).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;"),
    window: {},
  };
  vm.runInNewContext(source.slice(start, end) + "\nthis.loadGroups = loadGroups;", context);
  await context.loadGroups();
  return host.innerHTML;
}

(async () => {
  assert.match(await renderColor("#abc"), /border-left:4px solid #abc/, "valid hex colors remain available");
  const hostile = await renderColor('red" onmouseover="alert(1)');
  assert.match(hostile, /border-left:4px solid var\(--id-accent\)/, "malformed values use the accent token");
  assert.doesNotMatch(hostile, /onmouseover=/, "stored color cannot create event-handler markup");
  console.log("issue 4762 people group color safety offline: PASS");
})().catch(error => {
  process.stderr.write(String(error.stack || error) + "\n");
  process.exitCode = 1;
});
