"use strict";
/* #4228 — Shared Cloud drawer remains usable and non-blocking on mobile.
 * Run: node botui/ui/cloud/tests/issue_4228_shell_offline.js */
var h = require("../../suite/tests/shared_ui_harness");
var fs = require("fs");
var path = require("path");
var test = h.test, assert = h.assert;
var css = fs.readFileSync(path.resolve(__dirname, "../css/cloud-shell/04_responsive.css"), "utf8");
var nav = fs.readFileSync(path.resolve(__dirname, "../js/cloud-shell-nav.js"), "utf8");

test("closed mobile navigation cannot intercept page input", function () {
  assert(/\.cloud-shell \.mgmt-sidebar\.cloud-rail\s*\{[^}]*pointer-events:\s*none/.test(css),
    "the closed drawer ignores pointer input");
  assert(/\.cloud-shell\.is-drawer-open \.mgmt-sidebar\.cloud-rail\s*\{[^}]*pointer-events:\s*auto/.test(css),
    "the open drawer accepts pointer input");
});

test("drawer overlay controls remain above the navigation layer", function () {
  assert(/\.cloud-shell\.is-drawer-open \.cloud-menu-button\s*\{[^}]*z-index:\s*61/.test(css),
    "the menu control stays above the drawer");
  assert(/setupDrawer\(\)/.test(nav) && /api\.closeDrawer\(true\)/.test(nav),
    "drawer close controls retain their close behavior");
});

h.finish();
