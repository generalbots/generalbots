"use strict";
/* #3690 — Anti-Fraud stacks its queue/detail and stat cards in a narrow window.
 * Run: node botui/ui/suite/tests/issue_3690_fraud_narrow_offline.js */
var h = require("./shared_ui_harness");
var fs = require("fs");
var path = require("path");
var test = h.test, assert = h.assert;
var css = fs.readFileSync(path.resolve(__dirname, "../fraud/fraud.css"), "utf8");

test("the 320px review column collapses before the detail pane is pushed away", function () {
  assert(/@media\s*\(max-width:\s*700px\)[\s\S]*?\.fraud-review\s*\{\s*grid-template-columns:\s*minmax\(0,\s*1fr\)/.test(css),
    "the review grid stacks at compact widths");
  assert(/@media\s*\(max-width:\s*420px\)[\s\S]*?\.stats-grid\s*\{\s*grid-template-columns:\s*minmax\(0,\s*1fr\)/.test(css),
    "the stat cards fall back to one column on a phone");
});

h.finish();
