#!/usr/bin/env node
"use strict";
/* #4753 — a pending pin update locks other writes to the same memory. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(
  path.join(__dirname, "../memory/memory-review.js"),
  "utf8"
);
const start = source.indexOf("function memSetDetailBusy(mode) {");
const end = source.indexOf("\n\nfunction memSelect(", start);
assert.ok(start >= 0 && end > start, "detail busy helper remains available");
assert.match(source, /memSetDetailBusy\("pinning"\)/, "pin requests lock the detail controls");

const selectors = [
  "[data-mem-save]", "[data-mem-cancel]", "[data-mem-forget]",
  "[data-mem-forget-confirm]", "[data-mem-forget-cancel]", "[data-mem-pin]"
];
const controls = Object.fromEntries(selectors.map(selector => [selector, {
  disabled: false,
  setAttribute() {}
}]));
const detail = {
  dataset: {},
  querySelector(selector) { return controls[selector] || null; }
};
const context = {
  MemState: { selectedId: "memory-1", saveRequests: {}, forgetRequests: {}, pinRequests: { "memory-1": "pending" } },
  memEnsureMaps() {},
  memSelectedItem() { return { id: "memory-1" }; },
  document: { getElementById() { return detail; } }
};
vm.runInNewContext(source.slice(start, end) + "\nthis.setBusy = memSetDetailBusy;", context);
context.setBusy("pinning");
for (const selector of selectors) {
  assert.equal(controls[selector].disabled, true, `${selector} is disabled during pin update`);
}

console.log("issue 4753 Memory pin busy state: PASS");
