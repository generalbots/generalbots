"use strict";

/* #4545 — Move/restore from the Drive Archive UI must send the effective
   branch bucket when a context-menu row does not carry a data-bucket value. */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const ROOT = path.join(__dirname, "..", "..", "..", "..", "..");
const source = fs.readFileSync(
  path.join(ROOT, "botui/ui/suite/drive/modules/16_gbarchive.js"), "utf8");

const calls = [];
const context = {
  window: { __INITIAL_BOT_NAME__: "pragmatismo" },
  currentScope: "bot",
  currentPath: "pragmatismo.gbai/users.gbdrive/rodriguez/UAT",
  currentBucket: "",
  currentGborgBucket: "pragmatismo.gborg",
  currentGborgBranch: "pragmatismo",
  getEffectiveBucket() { return "pragmatismo.gborg"; },
  apiRequest: async (url, options) => {
    calls.push({ url, body: JSON.parse(options.body), method: options.method });
    return { success: true };
  },
  showNotification() {},
  loadFiles() {},
  escapeHtml(value) { return String(value); },
  escapeJs(value) { return String(value); },
  formatFileSize(value) { return String(value); },
  document: { getElementById() { return null; } },
  setTimeout() { return 0; },
  URLSearchParams,
  console,
};
context.window.window = context.window;
vm.runInNewContext(source, context);
assert.ok(context.window.DriveArchiveBucket, "DriveArchiveBucket must be exposed");

(async () => {
  const filePath = "pragmatismo.gbai/users.gbdrive/rodriguez/UAT/archive-me.txt";
  await context.window.DriveArchiveBucket.move(filePath, "");
  assert.strictEqual(calls.length, 1, "move must issue one request");
  assert.strictEqual(calls[0].url, "/archive/move");
  assert.strictEqual(calls[0].body.path, filePath);
  assert.strictEqual(calls[0].body.bucket, "pragmatismo.gborg",
    "move without row bucket must fall back to effective branch bucket");
  assert.strictEqual(calls[0].body.scope, "bot");

  const restoreCalls = [];
  const restoreContext = Object.assign({}, context, {
    apiRequest: async (url, options) => {
      restoreCalls.push({ url, body: JSON.parse(options.body) });
      return { success: true };
    },
  });
  restoreContext.window = { __INITIAL_BOT_NAME__: "pragmatismo" };
  restoreContext.window.window = restoreContext.window;
  vm.runInNewContext(source, restoreContext);
  await restoreContext.window.DriveArchiveBucket.restore(filePath);
  assert.strictEqual(restoreCalls[0].url, "/archive/restore");
  assert.strictEqual(restoreCalls[0].body.bucket, "pragmatismo.gborg");
  assert.strictEqual(restoreCalls[0].body.scope, "bot");

  console.log("issue 4545 archive UI bucket fallback: PASS");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exitCode = 1;
});
