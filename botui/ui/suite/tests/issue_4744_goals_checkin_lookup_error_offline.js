#!/usr/bin/env node
"use strict";
/* #4744 — shortcut lookup failures must not masquerade as an empty objective. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/goals/modules/09b_shortcuts.js", "utf8");
const start = source.indexOf("  function checkIn() {");
const end = source.indexOf("\n  function focusFilter()", start);
assert.ok(start >= 0 && end > start, "check-in shortcut remains isolated");

async function runLookup(response) {
  const announcements = [];
  const context = {
    selected: () => ({ id: "objective-1" }),
    announce: message => announcements.push(message),
    t: (key, fallback) => fallback,
    window: { checkIn() { throw new Error("should not open a check-in without a result"); } },
    fetch: async () => response,
    console: { error() {} },
  };
  vm.runInNewContext(source.slice(start, end) + "\nthis.checkIn = checkIn;", context);
  assert.equal(context.checkIn(), true);
  await new Promise(resolve => setImmediate(resolve));
  return announcements;
}

(async () => {
  const failure = await runLookup({ ok: false, status: 503 });
  assert.deepEqual(failure, ["Could not save the check-in"], "HTTP failure is reported as an error");
  const empty = await runLookup({ ok: true, json: async () => [] });
  assert.deepEqual(empty, ["This objective has no key results yet."], "a successful empty response remains distinct");
  console.log("issue 4744 goals check-in lookup error offline: PASS");
})().catch(error => {
  process.stderr.write(String(error.stack || error) + "\n");
  process.exitCode = 1;
});
