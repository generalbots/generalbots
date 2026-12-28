#!/usr/bin/env node
"use strict";
/* #4740 — the browser must retain a downloaded blob URL after the click. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/drive/modules/02_api.js"), "utf8");
const start = source.indexOf("async function downloadFile(");
const end = source.indexOf("\nvar PREVIEWABLE_EXT", start);
assert.ok(start >= 0 && end > start, "downloadFile is present");

const timers = [];
const revoked = [];
const notices = [];
let clicked = false;
const link = {
  click() { clicked = true; },
  remove() {},
};
const context = {
  window: {},
  document: {
    body: { appendChild() {}, removeChild() {} },
    createElement(tag) { assert.strictEqual(tag, "a"); return link; },
    cookie: "",
  },
  fetch: async () => ({ ok: true, blob: async () => ({}) }),
  URL: {
    createObjectURL: () => "blob:test-download",
    revokeObjectURL: (url) => revoked.push(url),
  },
  setTimeout: (callback, delay) => timers.push({ callback, delay }),
  API_BASE: "/api/files",
  currentScope: "user",
  getEffectiveBucket: () => "user-files",
  driveAuthHeaders: () => ({}),
  driveT: (key, fallback, params) => {
    let value = fallback;
    Object.entries(params || {}).forEach(([name, replacement]) => {
      value = value.replace("{" + name + "}", String(replacement));
    });
    return value;
  },
  showNotification: (...args) => notices.push(args),
};
vm.runInNewContext(source.slice(start, end) + "\nthis.downloadFile = downloadFile;", context);

(async () => {
  await context.downloadFile("folder/report.pdf", "user-files");
  assert.strictEqual(clicked, true);
  assert.deepStrictEqual(revoked, []);
  assert.strictEqual(timers.length, 1);
  assert.strictEqual(timers[0].delay, 5000);
  timers[0].callback();
  assert.deepStrictEqual(revoked, ["blob:test-download"]);
  assert.strictEqual(notices[0][0], "Downloaded report.pdf");
  process.stdout.write("Drive download URL lifetime checks passed\n");
})().catch((error) => {
  process.stderr.write(String(error.stack || error) + "\n");
  process.exitCode = 1;
});
