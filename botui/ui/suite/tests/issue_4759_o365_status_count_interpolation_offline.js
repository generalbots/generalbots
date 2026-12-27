#!/usr/bin/env node
"use strict";
/* #4759 — O365 item counts must resolve both Fluent and fallback placeholders. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/o365/o365-status.js", "utf8");
const tStart = source.indexOf("    function t(key, fallback, params) {");
const escStart = source.indexOf("\n    function esc(", tStart);
const itemsStart = source.indexOf("    function itemsText(service) {");
const hintStart = source.indexOf("\n    function hintKey(", itemsStart);
assert.ok(tStart >= 0 && escStart > tStart && itemsStart > escStart && hintStart > itemsStart,
  "status translation and item-count helpers remain isolated");

function itemsText(gbT) {
  const context = { window: { gbT } };
  const helpers = source.slice(tStart, escStart) + "\n" + source.slice(itemsStart, hintStart);
  vm.runInNewContext(helpers + "\nthis.itemsText = itemsText;", context);
  return context.itemsText({ items: 7 });
}

assert.equal(itemsText(() => "{ $count } items"), "7 items", "translated Fluent placeholder is resolved");
assert.equal(itemsText(null), "7 items", "fallback placeholder is resolved without a translator");
assert.equal(itemsText(() => "{count} files / { $count } items"), "7 files / 7 items", "both placeholder styles are resolved");
console.log("issue 4759 O365 status count interpolation offline: PASS");
