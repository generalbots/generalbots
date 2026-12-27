#!/usr/bin/env node
"use strict";
/* #4773 — the Settings version panel retry must actually issue another request. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const source = fs.readFileSync(path.join(__dirname, "../settings/settings-preferences.js"), "utf8");
const start = source.indexOf("    var versionsLoaded = false;");
const end = source.indexOf("\n\n    var origShowSection", start);
assert.ok(start >= 0 && end > start, "version panel loader remains present");
const attrs = {};
const container = { innerHTML: "", setAttribute(name, value) { attrs[name] = value; } };
let calls = 0;
const context = {
  window: {},
  document: { getElementById(id) { return id === "versionsTableContainer" ? container : null; } },
  escapeHtml: value => String(value),
  fetch() {
    calls++;
    if (calls === 1) return Promise.reject(new Error("offline"));
    return Promise.resolve({ ok: true, json: () => Promise.resolve({ botserver: "7.2.3" }) });
  },
  Promise,
};
vm.runInNewContext(source.slice(start, end), context);

(async () => {
  context.window.loadVersions();
  await new Promise(resolve => setImmediate(resolve));
  assert.strictEqual(calls, 1, "the first attempt is made");
  assert.match(container.innerHTML, /window\.loadVersions\(\)/, "the failure shows a retry action");
  assert.strictEqual(attrs["aria-busy"], "false", "failure clears the busy state");

  context.window.loadVersions();
  await new Promise(resolve => setImmediate(resolve));
  assert.strictEqual(calls, 2, "retry performs a second request");
  assert.match(container.innerHTML, /7\.2\.3/, "the retry renders recovered version data");
  assert.strictEqual(attrs["aria-busy"], "false", "success clears the busy state");
  console.log("issue 4773 settings versions retry: PASS");
})().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
