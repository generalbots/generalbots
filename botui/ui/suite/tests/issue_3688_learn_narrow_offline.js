"use strict";
/* #3688 — Learn keeps its stats, tabs and course outline inside a 360px
 * app window using container queries, not the browser viewport.
 * Run: node botui/ui/suite/tests/issue_3688_learn_narrow_offline.js */
var h = require("./shared_ui_harness");
var fs = require("fs");
var path = require("path");
var test = h.test, assert = h.assert;
var css = fs.readFileSync(path.resolve(__dirname, "../learn/learn-app.css"), "utf8");

test("the compact Learn layout follows the app container", function () {
  assert(/\[data-gb-app="learn"\]\s*\{\s*container:\s*learn-content/.test(css), "the app is a named container");
  assert(/@container learn-content \(max-width: 700px\)/.test(css), "a compact container rule exists");
  assert(/@container learn-content[\s\S]*?\.learn-app-tabs\s*\{[^}]*flex-wrap:\s*wrap/.test(css), "tabs wrap");
  assert(/@container learn-content[\s\S]*?\.learn-app-stats\s*\{[^}]*auto-fit/.test(css) ||
    /\[data-gb-app="learn"\] \.learn-app-stats\s*\{[^}]*auto-fit/.test(css), "stat cards use auto-fit");
});

h.finish();
