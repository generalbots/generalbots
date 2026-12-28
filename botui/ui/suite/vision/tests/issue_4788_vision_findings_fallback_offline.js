#!/usr/bin/env node
"use strict";

/* #4788 — malformed or empty primary findings fields must not hide valid
 * results/detections returned by the same Vision record. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync(require.resolve("../modules/21_vision_evidence.js"), "utf8");
const window = {};
vm.runInNewContext(source, { window });
const evidence = window.GBVisionEvidence;

const valid = [{ label: "receipt", confidence: 0.8 }];
assert.deepEqual(evidence.findingsFor({ findings: { broken: true }, results: valid }), valid,
  "a malformed primary field falls back to results");
assert.deepEqual(evidence.findingsFor({ findings: [], detections: valid }), valid,
  "an empty primary field falls back to detections");
assert.match(evidence.renderAnalysis({
  status: "completed",
  findings: { broken: true },
  results: valid
}), /<strong>receipt<\/strong> · 80\.0%/,
"fallback findings remain visible in the rendered evidence");

console.log("issue 4788 Vision findings fallback: PASS");
