#!/usr/bin/env node
"use strict";
/* #4788 — only finite confidence values in the supported range are evidence. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const window = {};
vm.runInNewContext(read("botui/ui/suite/vision/modules/21_vision_evidence.js"), { window });
const render = window.GBVisionEvidence.renderAnalysis;
const html = render({
  status: "completed",
  findings: [
    { label: "normalized", confidence: 0.75 },
    { label: "percent", confidence: 65 },
    { label: "zero", confidence: 0 },
    { label: "negative", confidence: -0.2 },
    { label: "too-high", confidence: 100.1 },
    { label: "infinite", confidence: Infinity },
    { label: "not-a-number", confidence: "not-a-number" },
  ],
});
assert.match(html, /normalized<\/strong> · 75\.0%/, "0–1 scores normalize to percent");
assert.match(html, /percent<\/strong> · 65\.0%/, "0–100 scores remain in percent");
assert.match(html, /zero<\/strong> · 0\.0%/, "zero is a valid measured score");
for (const label of ["negative", "too-high", "infinite", "not-a-number"]) {
  const item = html.match(new RegExp(`<li><strong>${label}<\\/strong>([\\s\\S]*?)<\\/li>`));
  assert.ok(item, `${label} finding remains visible`);
  assert.doesNotMatch(item[1], /%/, `${label} confidence is omitted`);
}
assert.match(read("botbook/src/07-user-interface/apps/vision.md"),
  /out-of-range values are omitted/);
console.log("issue 4788 Vision confidence range: PASS");
