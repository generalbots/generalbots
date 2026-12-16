"use strict";
/* #3684 — narrow Notepad windows put the secondary commands in one More menu.
 * Run: node botui/ui/suite/tests/issue_3684_notepad_more_offline.js */
var h = require("./shared_ui_harness");
var fs = require("fs");
var path = require("path");
var test = h.test, assert = h.assert;

var js = fs.readFileSync(path.resolve(__dirname, "../notepad/modules/35_more.js"), "utf8");
var css = fs.readFileSync(path.resolve(__dirname, "../notepad/notepad.css"), "utf8");
var html = fs.readFileSync(path.resolve(__dirname, "../notepad/notepad.html"), "utf8");

test("the compact menu owns rewrite, rename, duplicate, recovery and delete", function () {
  assert(js.indexOf("gb-notepad-rewrite") !== -1 && js.indexOf("gb-notepad-del") !== -1, "the secondary actions are listed");
  assert(js.indexOf('setAttribute("role", "menu")') !== -1 && js.indexOf('setAttribute("role", "menuitem")') !== -1, "the menu is labelled for assistive tech");
  assert(js.indexOf("source.click()") !== -1, "menu items invoke the authoritative handlers");
  assert(js.indexOf("ArrowDown") !== -1 && js.indexOf("Escape") !== -1, "the menu is keyboard operable");
});

test("the narrow rule hides the inline secondary buttons and shows More", function () {
  assert(/@media\s*\(max-width:\s*900px\)[\s\S]*#gb-notepad-del\s*\{\s*display:\s*none/.test(css), "secondary inline buttons hide");
  assert(/@media\s*\(max-width:\s*900px\)[\s\S]*\.gb-notepad-more\s*\{\s*display:\s*inline-flex/.test(css), "More becomes visible");
  assert(html.indexOf("modules/35_more.js") !== -1, "the menu module is loaded");
});

h.finish();
