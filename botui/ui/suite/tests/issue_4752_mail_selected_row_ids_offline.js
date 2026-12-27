#!/usr/bin/env node
"use strict";
/* #4752 — selected mail IDs are data, not CSS selector fragments. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const source = fs.readFileSync(require.resolve("../mail/modules/10_mail_folders.js"), "utf8");
const ids = ["thread-1", 'thread"] [data-message-id="x'];
const attrs = [
  { "data-thread-id": ids[0], "data-account-id": "account-a" },
  { "data-message-id": ids[1], "data-account-id": "account-b" },
];
const rows = attrs.map((values) => ({ getAttribute(name) { return values[name] || null; } }));
const window = {
  navigator: { onLine: true },
  GBMailTriage: { selectedIds() { return ids; }, announce() {}, t(key, fallback) { return fallback; } },
};
const document = {
  addEventListener() {},
  querySelectorAll() { return rows; },
};
vm.runInNewContext(source, { window, document, Promise, JSON, Array, String, Object });
window.GBMailFolders.moveIds(ids, "Archive").then((result) => {
  assert.equal(result, false, "multi-account selection is refused safely");
  console.log("issue 4752 Mail selected row IDs: PASS");
}).catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
