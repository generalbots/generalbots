#!/usr/bin/env node
"use strict";
/* #4740 — a failed trash request must not be shown as an empty trash. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/drive/modules/05_files.js", "utf8");
const start = source.indexOf("async function loadTrashFiles() {");
const end = source.indexOf("\nasync function searchFiles(", start);
assert.ok(start >= 0 && end > start, "trash loading function remains isolated");

const content = { innerHTML: "" };
const context = {
  URLSearchParams,
  document: { getElementById: () => content },
  currentScope: "user",
  apiRequest: async () => { throw new Error("HTTP 503: backend unavailable"); },
  escapeHtml: value => String(value).replaceAll("<", "&lt;").replaceAll(">", "&gt;"),
  driveT: (key, fallback) => key,
  humanizeError: value => String(value),
};
vm.runInNewContext(source.slice(start, end) + "\nthis.loadTrashFiles = loadTrashFiles;", context);

(async () => {
  await context.loadTrashFiles();
  assert.match(content.innerHTML, /role="alert"/, "load failure is announced as an error");
  assert.match(content.innerHTML, /drive-state-could-not-load-files/, "error heading uses a localized key");
  assert.match(content.innerHTML, /HTTP 503: backend unavailable/, "backend error detail is preserved");
  assert.doesNotMatch(content.innerHTML, /drive-state-trash-is-empty/, "failure is never presented as empty trash");
  console.log("issue 4740 drive trash load error state offline: PASS");
})().catch(error => {
  process.stderr.write(String(error.stack || error) + "\n");
  process.exitCode = 1;
});
