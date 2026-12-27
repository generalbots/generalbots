#!/usr/bin/env node
"use strict";
/* #4761 — Quicknote must initialize when the shared date helper is absent. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const source = fs.readFileSync(path.join(__dirname, "../paper/quicknote-editor_a.js"), "utf8");
const start = source.indexOf("function paperFormatDate(date, options) {");
const end = source.indexOf("\nlet noteContent;", start);
assert.ok(start >= 0 && end > start, "paperFormatDate remains available");

const context = {
  document: { documentElement: { lang: "en" } },
  window: {}
};
vm.runInNewContext(source.slice(start, end) + "\nthis.paperFormatDate = paperFormatDate;", context);
const value = context.paperFormatDate(new Date("2026-12-27T12:00:00Z"), {
  weekday: "long", year: "numeric", month: "long", day: "numeric", timeZone: "UTC"
});
assert.match(value, /2026/);
assert.ok(value.length > 10);

context.window.gbFormatDate = () => "shared-format";
assert.equal(context.paperFormatDate(new Date("2026-12-27T12:00:00Z")), "shared-format");
console.log("issue 4761 Paper standalone date formatting: PASS");
