"use strict";
/* #3694 — the Browser chrome stays inside a 360px app window: nav groups wrap
 * above a full-width address bar and the labels collapse to icons.
 * Run: node botui/ui/suite/tests/issue_3694_browser_narrow_offline.js */
var h = require("./shared_ui_harness");
var fs = require("fs");
var path = require("path");
var test = h.test, assert = h.assert;
var css = fs.readFileSync(path.resolve(__dirname, "../browser/browser-chrome.css"), "utf8");

test("the narrow Browser toolbar wraps instead of pushing Go off screen", function () {
  assert(/@media\s*\(max-width:\s*600px\)/.test(css), "a narrow breakpoint exists");
  assert(/\.browser-toolbar\s*\{[^}]*flex-wrap:\s*wrap/.test(css), "the toolbar wraps");
  assert(/\.browser-url-bar\s*\{[^}]*flex:\s*1 1 100%/.test(css), "the address bar takes the second row");
  assert(/\.browser-url-input\s*\{[^}]*min-width:\s*0/.test(css), "the input can shrink");
  assert(/\.browser-nav-text,\s*\.browser-tool-text\s*\{\s*display:\s*none/.test(css),
    "labels collapse to icons before the address bar needs the width");
});

h.finish();
