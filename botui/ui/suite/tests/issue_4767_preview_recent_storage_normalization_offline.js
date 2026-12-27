#!/usr/bin/env node
"use strict";
/* #4767 — malformed persisted recent-preview metadata is normalized safely. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const source = fs.readFileSync(require.resolve("../js/preview-window/04_recent.js"), "utf8");
const stored = [
  { origin: "drive", fileId: "drive::folder/report.pdf", path: " folder/report.pdf ", conversation: "",
    timestamp: "bad", zoom: "bad", scrollTop: -3, files: ["folder/report.pdf", null, 7] },
  { origin: "drive", fileId: "drive::", path: "   ", conversation: "" },
];
const window = {
  __GB_SESSION__: { user_id: "test-user", workspace_id: "test-workspace" },
  localStorage: { getItem() { return JSON.stringify(stored); }, setItem() {} },
};
const document = {
  readyState: "loading",
  __gb_mod_preview_window: { state: {}, byId() { return null; } },
  addEventListener() {},
};
vm.runInNewContext(source, { window, document, Date, JSON, Number, Object, String, Array, Math });
const entries = window.GBPreviewRecents.entries();
assert.equal(entries.length, 1, "blank paths are discarded");
assert.equal(entries[0].name, "report.pdf", "missing names derive from the file path");
assert.equal(entries[0].location, "folder", "missing locations derive from the file path");
assert.equal(entries[0].timestamp, 0, "invalid timestamps use a safe fallback");
assert.equal(entries[0].zoom, 1, "invalid zoom uses the default");
assert.equal(entries[0].scrollTop, 0, "negative scroll position uses the default");
assert.deepEqual(Array.from(entries[0].files), ["folder/report.pdf"], "invalid file entries are removed");
console.log("issue 4767 Preview recent storage normalization: PASS");
