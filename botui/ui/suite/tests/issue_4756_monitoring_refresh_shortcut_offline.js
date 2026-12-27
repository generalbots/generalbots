#!/usr/bin/env node
"use strict";
/* #4756 — R and the refresh button must reach the monitoring GET trigger. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/monitoring/monitoring.js", "utf8");
const start = source.indexOf("  function handleKeyboardShortcuts(e) {");
const end = source.indexOf("\n  var keyboardBound", start);
assert.ok(start >= 0 && end > start, "monitoring shortcut handler remains isolated");

const calls = [];
const context = {
  htmx: { trigger: (target, event) => calls.push([target, event]) },
  document: { getElementById: () => null },
  isEditableTarget: () => false,
  monitoringWindowActive: () => true,
};
vm.runInNewContext(source.slice(start, end) + "\nthis.handleKeyboardShortcuts = handleKeyboardShortcuts;", context);
context.handleKeyboardShortcuts({ key: "r", defaultPrevented: false, target: {}, ctrlKey: false, metaKey: false, altKey: false });
assert.deepEqual(calls, [["#monitoring-content", "refresh"]]);

const html = fs.readFileSync("botui/ui/suite/monitoring/index.html", "utf8");
assert.match(html, /id="monitoring-content"[^>]*hx-trigger="load, refresh"/, "content accepts the refresh event");
console.log("issue 4756 monitoring refresh shortcut offline: PASS");
