#!/usr/bin/env node
"use strict";
/* #4788 — malformed history rows must not break the review list. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const source = fs.readFileSync(require.resolve("../vision/modules/21_vision_evidence.js"), "utf8");
const window = {};
vm.runInNewContext(source, { window, Date, Number, String, Array, Object, JSON });
const html = window.GBVisionEvidence.renderHistory([
  null,
  "invalid",
  [],
  { id: "" },
  { id: "run-1", kind: "ocr", status: "completed" },
]);
assert.equal((html.match(/class="history-item/g) || []).length, 1,
  "only records with a usable id are rendered");
assert.ok(html.includes('data-review-id="run-1"'), "valid history row remains selectable");
console.log("issue 4788 Vision malformed history rows: PASS");
