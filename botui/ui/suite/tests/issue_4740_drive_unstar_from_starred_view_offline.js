#!/usr/bin/env node
"use strict";
/* #4740 — unstar refresh follows the active sidebar view. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/drive/modules/05_files_lists.js"), "utf8");
const start = source.indexOf("function isStarredDriveView() {");
const end = source.indexOf("\nwindow.toggleStar = toggleStar;", start);
assert.ok(start >= 0 && end > start, "starred view and toggle logic remain isolated");
let activeView = "starred";
let refreshes = 0;
const stars = { "folder/item.txt": true };
const context = {
  document: { querySelector: () => ({ dataset: { view: activeView } }) },
  window: {},
  sessionStorage: { getItem: (key) => key === "drive-tab" && activeView === "starred" ? "starred" : null },
  apiRequest: async () => ({}),
  getEffectiveBucket: () => "user-files",
  currentScope: "user",
  starredPathSet: () => stars,
  refreshRowStars() {},
  driveT: (key, fallback) => fallback,
  humanizeError: (value) => String(value),
  showNotification() {},
  loadStarredFiles() { refreshes += 1; },
};
vm.runInNewContext(source.slice(start, end) + "\nthis.toggleStar = toggleStar; this.isStarredDriveView = isStarredDriveView;", context);
assert.equal(context.isStarredDriveView(), true);
(async () => {
  await context.toggleStar("folder/item.txt", "user-files", false);
  assert.equal(refreshes, 1, "unstar removes the item from the active Starred view");
  assert.equal(stars["folder/item.txt"], undefined, "local star state is cleared after success");
  activeView = "my-drive";
  await context.toggleStar("folder/other.txt", "user-files", false);
  assert.equal(refreshes, 1, "unstar outside Starred does not reload that view");
  console.log("issue 4740 drive unstar from starred view: PASS");
})().catch(error => {
  process.stderr.write(String(error.stack || error) + "\n");
  process.exitCode = 1;
});
